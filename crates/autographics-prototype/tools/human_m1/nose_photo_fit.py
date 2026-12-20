"""Fit the 20 AGE controls to supported photo surfaces, then score against matching scans."""
from argparse import ArgumentParser
from pathlib import Path
from hashlib import sha256

import numpy as np
from scipy.optimize import lsq_linear
from scipy.spatial.transform import Rotation
from scipy.spatial import cKDTree

from bake import AGE, write_json
from mv_measure import read_json, digest
from nose_anatomy import LIMITS
from nose_calibrated import scan_pair
from nose_scan import project
from nose_stereo import RIGS, stats
from nose_v4_fit import Case
from surface import normals
from verify import require
from verify_nose import inspect_mesh


def frame(yaw):
    angle=np.deg2rad(yaw)
    x,z=np.cos(angle),np.sin(angle)
    # Local right / up / anterior in the exported scan frame.
    return np.array([[-x,-z,0.],[0.,0.,1.],[-z,x,0.]])


def fit(chart,patch,faces):
    # Pose and nose parameters only. No rescaling, scan data or test views.
    front=(chart.exterior>.38)&(chart.interior<.1)&(abs(chart.p[:,0])<16.)&(chart.p[:,1]<16.)
    n=chart.norm[front]
    p=chart.p[front]
    w=chart.areas[front]
    template=np.stack([chart.axes[k][front] for k in LIMITS],axis=-1)
    normal=normals(patch,faces)
    tree=cKDTree(patch)
    rot=Rotation.identity()
    shift=np.zeros(3)
    # Restrict the residual to the visible (anterior) surface in the photo chart.
    for _ in range(15):
        a=rot.apply(p)+shift
        b=rot.apply(n)
        d,i=tree.query(a)
        keep=(d<5.)&((b*normal[i]).sum(-1)>.35)
        require(keep.sum()>=140,"Not enough photo surface")
        A=np.c_[np.cross(a,b),b][keep]
        weight=np.sqrt(w[keep]/(1.+d[keep]**2/3.))
        rhs=((patch[i]-a)*b).sum(1)[keep]
        x=np.linalg.lstsq(np.vstack([A*weight[:,None],np.diag([30.]*3+[3.]*3)]),
                          np.r_[rhs*weight,np.zeros(6)],rcond=None)[0]
        step=Rotation.from_rotvec(x[:3])
        rot=step*rot
        shift=step.apply(shift)+x[3:]
    require(rot.magnitude()<.52 and np.linalg.norm(shift)<7.,"Unexpected photo pose")
    q=rot.inv().apply(patch-shift)
    coef=np.zeros(len(LIMITS))
    lo,hi=np.array(list(LIMITS.values())).T
    pts,dirs,_=project(q,faces,p)
    keep=(np.linalg.norm(pts-p,axis=1)<3.2)&((n*dirs).sum(-1)>.48)
    require(keep.sum()>140,"Insufficient evidence")
    for _ in range(7):
        model=p+template@coef
        pts,dirs,_=project(q,faces,model)
        diff=np.linalg.norm(pts-model,axis=1)
        weight=np.sqrt(w/(1.+diff**2)*np.clip((n*dirs).sum(-1),0.,1.))[keep]
        A=np.einsum("ijk,ij->ik",template,dirs)
        rhs=((pts-p)*dirs).sum(1)
        solution=lsq_linear(np.vstack([A[keep]*weight[:,None],np.diag(2.4/np.maximum(hi,-lo))]),
                            np.r_[rhs[keep]*weight,np.zeros(len(LIMITS))],bounds=(lo,hi))
        require(solution.success,"Photo fit failed")
        coef=solution.x
    return rot,shift,coef,np.flatnonzero(front),keep


def measure(case,base,pose,render):
    sub,origin,yaw,_=RIGS[pose]
    chart=case.chart
    with np.load(base/sub/"depth.npz",allow_pickle=False) as data:
        patch=(data["p"]-origin)@frame(yaw).T
        rot,shift,coef,ids,keep=fit(chart,patch,data["f"])
    # Reject over-limit poses and foldovers before touching the validation scan.
    for factor in (1.,.8,.6,.4,.2):
        coefficients={k:round(v,7) for k,v in zip(LIMITS,(factor*coef).tolist())}
        try:
            chart.stats(coefficients)
            model=chart.glb(coefficients,case.opts)
            break
        except ValueError:
            if factor==.2:
                raise
    out=case.root/"photo-fit"/pose
    if render and not out.exists():
        case.trial(coefficients,out,case.opts)
    file=out/(case.key+".glb")
    require(digest(file)==sha256(model).hexdigest(),"Photo fit changed")
    inspect_mesh(file)
    capture=read_json(out/case.key/"report.json")
    require(capture["passed"] and len(capture["shots"])==4,"Missing AGE photo validation")
    # Same fixed pose, chart vertices and weights on both sides. Score ALL
    # exterior vertices too, so holes in the confidence mask are observable.
    scan,faces,m=scan_pair(base/sub)
    def compare(c):
        points=rot.apply((chart.p+chart.offset(c))[ids])+shift
        obj=points@frame(yaw)+origin
        x=(obj-m["seed_mm"])[:,[0,2,1]]*[-1.,1.,1.]
        local=(x-m["origin_mm"])@np.array(m["frame"]).T-m["translation_mm"]
        closest,_,_=project(scan,faces,local)
        dist=np.linalg.norm(local-closest,axis=1)
        return dict(all=stats(dist),correspondences=stats(dist[keep]),
                    area_rms_mm=float(np.average(dist**2,weights=chart.areas[ids])**.5))
    return dict(recipient=case.key,rotation_rad=rot.as_rotvec().tolist(),shift_mm=shift.tolist(),
                scale_factor=factor,parameters=coefficients,source_sha256=digest(case.original/file.name),
                glb_sha256=digest(file),renderer_sha256=digest(case.exe),
                frames={s["name"]:digest(out/case.key/s["file"]) for s in capture["shots"]},
                before=compare({}),after=compare(coefficients))


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    root=args.root.resolve()
    dest=root/"photo-fit"/"metrics.json"
    evidence={}
    for key,pose in zip(("f1","m1"),RIGS):
        sample=Case(root,key,args.exe.resolve())
        result=measure(sample,root.parent/"nose-calibration",pose,args.write)
        print(pose,result["before"],result["after"],flush=True)
        evidence[pose]=result
    if args.write:
        if dest.exists():
            raise FileExistsError(dest)
        write_json(dest,evidence)
    else:
        require(read_json(dest)==evidence,"Changed photo evaluation")
