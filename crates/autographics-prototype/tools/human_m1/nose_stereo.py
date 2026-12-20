"""Multi-camera plane sweep on two calibrated photo sets, with a separate scan comparison.

Only a coarse head-centred box (mm, OBJ axes) and the body-derived camera transform
are shared. Never use the inspected mesh depths, rim observations or test cameras
to select disparities. The front surface is 2.5D and cannot represent overhangs.
"""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import map_coordinates, uniform_filter

from nose_calibrated import camera, digest, scan_pair
from nose_scan import project
from verify import require

RIGS={
    "HSR0028-Body-058":(".", [35.,193.,1506.],0.,("A05","A04","A06","A07","AB02")),
    "HSR0081-Body-014":("hsr0081",[-46.,101.,1610.],27.55,("B04","A05","A06","B05","B06"))}
DEPTH=np.linspace(-36.,9.,151)


def domain(origin, yaw):
    t=np.deg2rad(yaw)
    forward=np.array([-np.sin(t),np.cos(t),0.])
    axis=np.array([-np.cos(t),-np.sin(t),0.])
    u,v=np.meshgrid(np.linspace(-22,22,161),np.linspace(-16.5,22,141))
    plane=origin+u[...,None]*axis+v[...,None]*np.array([0.,0.,1.])
    return plane,forward,(abs(u)<=17)&(v>=-13)&(v<=18)


def sampler(cam,path,plane,forward):
    # Crop once for numerical interpolation, without exporting any image.
    corners=plane[::len(plane)-1,::plane.shape[1]-1].reshape(-1,3)
    bounds=cam.project(np.concatenate([corners+d*forward for d in DEPTH[[0,-1]]]))
    x,y=np.floor(bounds.min(0)).astype(int)-8
    a,b=np.ceil(bounds.max(0)).astype(int)+8
    require(x>=0 and y>=0 and a<=cam.size[0] and b<=cam.size[1],"Stereo box outside photograph")
    with Image.open(path) as photo:
        values=np.asarray(photo.crop((x,y,a,b)).convert('L'),float)
    def sample(points):
        uv=cam.project(points)-[x,y]
        return map_coordinates(values,uv.transpose(2,0,1)[::-1],order=1,mode="constant",cval=np.nan)
    return sample


def cost(views):
    """Regularized zero-mean normalized correlation. Discard one outlier view."""
    mean=lambda x:uniform_filter(x,(1,9,9),mode="nearest")
    m=mean(views)
    dev=np.sqrt(np.maximum(mean(views**2)-m*m,0.)+.72)
    corr=(mean(views[:1]*views[1:])-m[:1]*m[1:])/(dev[:1]*dev[1:])
    return (corr.sum(0)-corr.min(0))/(len(corr)-1)


def aggregate(scores):
    # Four independent 1-D dynamic programs. Penalize depth jumps, allow
    # discontinuities at occlusion boundaries. Never wrap disparity endpoints.
    total=scores.copy()
    for transpose in (False,True):
        S=scores.swapaxes(0,1) if transpose else scores
        T=total.swapaxes(0,1) if transpose else total
        for sign in (1,-1):
            prev=None
            for row,line in zip(S[::sign],T[::sign]):
                if prev is None:
                    prev=row
                    continue
                norm=prev-prev.max(-1,keepdims=True)
                msg=np.maximum(norm,-.52)
                for shift,penalty in ((1,.075),(2,.17)):
                    np.maximum(msg[:,shift:],norm[:,:-shift]-penalty,out=msg[:,shift:])
                    np.maximum(msg[:,:-shift],norm[:,shift:]-penalty,out=msg[:,:-shift])
                line+=msg
                prev=row+msg
    return total


def decode(score,depth):
    require(np.isfinite(score).all() and len(depth)==score.shape[-1] and len(depth)>=3 and
            np.allclose(np.diff(depth),depth[1]-depth[0]) and depth[1]>depth[0],"Invalid depth sweep")
    total=aggregate(score)
    y,x=np.indices(total.shape[:2])
    best=total.argmax(-1)
    idx=best.clip(1,len(depth)-2)
    a,b,c=[total[y,x,idx+i] for i in (-1,0,1)]
    shift=np.clip(.5*(c-a)/np.maximum(2*b-a-c,1.e-6),-.5,.5)
    inside=(idx==best)
    z=depth[best]+np.where(inside,shift*(depth[1]-depth[0]),0.)
    return z,inside & (score[y,x,best]>.62)


def reconstruct(folder,origin,yaw,names):
    plane,forward,roi=domain(origin,yaw)
    samplers=[sampler(camera(folder,key),folder/(key+".jpg"),plane,forward) for key in names]
    scores=np.empty((*roi.shape,len(DEPTH)),np.float32)
    for i,d in enumerate(DEPTH):
        pts=plane+forward*d
        scores[:,:,i]=cost(np.stack([sample(pts) for sample in samplers]))
    best,valid=decode(scores,DEPTH)
    return plane+best[...,None]*forward,roi,valid


def stats(errors):
    require(len(errors)>0 and np.isfinite(errors).all(),"No usable stereo samples")
    return dict(n=len(errors),median_mm=float(np.median(errors)),p95_mm=float(np.percentile(errors,95)),
                rms_mm=float(np.mean(errors**2)**.5),within_1mm=float(np.mean(errors<=1.)))


def score(folder,xyz,roi,valid,pose):
    scan,faces,m=scan_pair(folder)
    require(m["pose"]==pose,"Incorrect scan")
    q=(xyz[roi]-m["seed_mm"])[:,[0,2,1]]*[-1.,1.,1.]
    local=(q-m["origin_mm"])@np.array(m["frame"]).T-m["translation_mm"]
    closest,_,_=project(scan,faces,local)
    distance=np.linalg.norm(closest-local,axis=1)
    return dict(all=stats(distance),supported=stats(distance[valid[roi]]),
                coverage=float(np.mean(valid[roi])),scan_sha256=m["first_entry_sha256"])


def patch(xyz,mask):
    """Only retain adjacent supported samples. Leave gaps at depth discontinuities."""
    index=np.arange(mask.size).reshape(mask.shape)
    a,b,c,d=[x.ravel() for x in (index[:-1,:-1],index[:-1,1:],index[1:,:-1],index[1:,1:])]
    f=np.vstack([np.stack([a,b,c],1),np.stack([b,d,c],1)])
    f=f[mask.ravel()[f].all(1)]
    p=xyz.reshape(-1,3)[f]
    f=f[(np.linalg.norm(p-np.roll(p,1,axis=1),axis=2)<1.25).all(1)]
    ids,rev=np.unique(f.ravel(),return_inverse=True)
    return xyz.reshape(-1,3)[ids],rev.reshape(-1,3)


def evaluate(base,pose,save=False):
    sub,origin,yaw,names=RIGS[pose]
    folder=base/sub
    sparse=json.loads((folder/"result.json").read_bytes())
    audit=json.loads((folder/"calibration.json").read_bytes())
    require(audit["source_pose"]==pose and not audit["incompatible_fit_cameras"] and
            all(audit["cameras"][k]["status"]=="ok" for k in names),"Incompatible stereo cameras")
    require(sparse["source_pose"]==pose and set(names)<=set(sparse["fit_cameras"]) and
            not set(names)&set(sparse["test_cameras"]),"Held-out camera leakage")
    for key in names:
        for ext in (".jpg",".xmp"):
            require(digest(folder/(key+ext))==sparse["input_sha256"][key+ext],"Changed source")
    require(digest(folder/"world.json")==sparse["world_sha256"],"Changed transform")
    xyz,roi,valid=reconstruct(folder,origin,yaw,names)
    points,faces=patch(xyz,roi&valid)
    out=folder/"depth.npz"
    arrays=dict(xyz_mm=xyz,roi=roi,valid=valid,p=points,f=faces)
    if save and not out.exists():
        with out.open("xb") as f:
            np.savez_compressed(f,**arrays)
    with np.load(out,allow_pickle=False) as saved:
        require(all(np.array_equal(saved[k],v) for k,v in arrays.items()),"Stereo replay drift")
    record=dict(cameras=list(names),origin_mm=origin,yaw_deg=yaw,range_mm=[-36,9],step_mm=.3,
                grid_mm=.275,correlation_min=.62,vertices=len(points),triangles=len(faces),
                patch_sha256=sha256(points.astype("<f8").tobytes()+faces.astype("<i4").tobytes()).hexdigest(),
                **score(folder,xyz,roi,valid,pose))
    print(pose,record,flush=True)
    return dict(sparse=sparse,dense=record,camera_diagnostics=audit)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--write",action="store_true")
    cli.add_argument("--depth-only",action="store_true",help="Reconstruct before fitting the AGE controls")
    args=cli.parse_args()
    base=args.root.resolve().parent/"nose-calibration"
    report={pose:evaluate(base,pose,args.write) for pose in RIGS}
    if args.depth_only:
        raise SystemExit(0)
    fitted=json.loads((args.root/"photo-fit"/"metrics.json").read_bytes())
    for pose,study in report.items():
        study["photo_to_age"]=fitted[pose]
    record=args.root/"calibration.json"
    if args.write:
        with record.open("x",encoding="utf8") as f:
            json.dump(report,f,indent=2,ensure_ascii=False,allow_nan=False)
            f.write("\n")
    else:
        require(report==json.loads(record.read_bytes()),"Calibration data changed")
