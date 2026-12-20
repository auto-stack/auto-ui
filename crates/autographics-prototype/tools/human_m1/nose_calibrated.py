"""Calibrated multi-view nasal landmark triangulation. All world coordinates in mm."""
from argparse import ArgumentParser
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
from xml.etree.ElementTree import parse

import numpy as np
from PIL import Image
from scipy.optimize import least_squares


def xmp(path):
    tree=parse(path)
    ns='{http://www.capturingreality.com/ns/xcr/1.1#}'
    node=tree.find('.//{http://www.w3.org/1999/02/22-rdf-syntax-ns#}Description')
    if node is None:
        raise ValueError("Missing RealityCapture XMP metadata")
    keys={k[len(ns):]:v for k,v in node.attrib.items() if k.startswith(ns)}
    keys.update({v.tag[len(ns):]:v.text for v in node if v.tag.startswith(ns)})
    return keys


def cam(path):
    k=xmp(path)
    if (k['DistortionModel']!='brown3' or float(k["AspectRatio"])!=1.
        or float(k["Skew"])!=0. or k["PosePrior"]!="locked"
        or k['CalibrationPrior']!='exact' or k["Coordinates"]!="absolute"):
        raise ValueError("Expected fixed square-pixel Brown3 calibration")
    def values(name):
        return np.asarray([float(z) for z in k[name].split()])
    r=values('Rotation').reshape(3,3)
    c=values('Position')*1000.
    f=float(k['FocalLength35mm'])/36
    uv=np.array([float(k['PrincipalPoint'+key]) for key in ('U','V')])
    coef=values('DistortionCoeficients')
    if len(coef)<3 or np.any(coef[3:]):
        raise ValueError("Unexpected camera terms")
    return r,c,f,uv,coef[:3]


@dataclass
class Camera:
    C: np.ndarray
    R: np.ndarray
    f: float
    pp: np.ndarray
    k: np.ndarray
    size: tuple

    def __post_init__(self):
        if (not np.isfinite(np.r_[self.C,self.R.ravel(),self.f,self.pp,self.k,*self.size]).all()
            or min(self.size)<=0 or self.f<=0 or np.linalg.det(self.R)<0.
            or not np.allclose(self.R.T@self.R,np.eye(3),atol=2e-6,rtol=0.)):
            raise ValueError("Invalid camera frame")

    def project(self,xyz_mm):
        y=(np.asarray(xyz_mm)-self.C) @ self.R.T
        xy=y[..., :2]/y[...,2:]
        r2=np.sum(xy*xy,axis=-1,keepdims=True)
        a,b,c=self.k
        return self.pp+self.f*xy*(1+r2*(a+r2*(b+r2*c)))

    def rays(self,uv_px):
        xy0=(np.asarray(uv_px)-self.pp)/self.f
        xy=xy0.copy()
        a,b,c=self.k
        for _ in range(16):
            r2=np.sum(xy*xy,axis=-1,keepdims=True)
            xy=xy0/(1+r2*(a+r2*(b+r2*c)))
        world=np.concatenate([xy,np.ones_like(xy[...,0:1])],axis=-1)@self.R
        return world/np.linalg.norm(world,axis=-1,keepdims=True)


def camera(root,key,raw=False):
    root=Path(root)
    R,C,f,pp,k=cam(root/(key+'.xmp'))
    with Image.open(root/(key+'.jpg')) as im:
        size=im.size
    if not raw:
        frame=json.loads((root/'world.json').read_text(encoding='utf8'))
        scale=frame["scale"]
        Q=np.array(frame["rotation"])
        C=scale*Q@C+np.array(frame["translation_mm"])
        R=R@Q.T
    return Camera(C,R,float(f*max(size)),pp*max(size)+np.array(size)*.5,k,size)


SECOND_POSE="HSR0081-Body-014"
SECOND_HASH="e2f97cb36cb1bf09ca7d7c7c54ed56fcc2efb09e8d3cf24bdf68f305bae448bb"


def scan_pair(folder):
    """Camera-compatible local full body LOD0 mesh. Keep 014 out of PCA training."""
    from io import BytesIO
    from nose_donors import _one, unpack_member, PAGE, LICENSE, CREDIT, location
    from nose_scan import orient
    folder=Path(folder)
    if not (folder/(SECOND_POSE+'.first')).is_file():
        return _one(folder.parent/'nose-donors',"HSR0028-Body-058")
    raw=(folder/(SECOND_POSE+'.first')).read_bytes()
    if sha256(raw).hexdigest()!=SECOND_HASH:
        raise ValueError("Incorrect 014 pose mesh")
    seed=np.array([-46.,101.,1610.])
    theta=np.deg2rad(27.55)
    co,si=np.cos(theta),np.sin(theta)
    turn=np.array([[co,0.,-si],[0.,1.,0.],[si,0.,co]])
    obj=unpack_member(raw,SECOND_POSE)
    vertices=(l for l in BytesIO(obj) if l.startswith(b"v "))
    points=np.loadtxt(vertices,usecols=(1,2,3))*1000.
    faces=(l.replace(b"/",b" ") for l in BytesIO(obj) if l.startswith(b"f "))
    tris=np.loadtxt(faces,dtype=np.int32,usecols=(1,3,5))-1
    q=((points-seed)[:,[0,2,1]]*[-1.,1.,1.])@turn.T
    keep=(abs(q[:,0])<62.)&(abs(q[:,1])<55.)&(q[:,2]>-61.)&(q[:,2]<10.)
    ids,ix=np.unique(tris[keep[tris].all(1)],return_inverse=True)
    p,f,a=orient(q[ids],ix.reshape(-1,3))
    m=dict(id="HSR0081",pose=SECOND_POSE,seed_mm=seed.tolist(),
           origin_mm=(np.array(a["origin_mm"])@turn).tolist(),
           frame=(np.array(a["frame"])@turn).tolist(),translation_mm=a["translation_mm"],
           sample_vertices=len(p),sample_faces=len(f),source_vertices=len(points),source_faces=len(tris),
           sex="unknown",metadata_warning="Sex and AltID01 disagree",age=25,expression="Neutral",units="mm",first_entry_sha256=SECOND_HASH,
           source=location(SECOND_POSE),source_page=PAGE,license=LICENSE,credit=CREDIT)
    return p,f,m


def world_transform(folder,donor):
    """Estimate the fixed export transform from body points, excluding the entire head."""
    import zlib,struct,zipfile
    from io import BytesIO
    from scipy.spatial import cKDTree
    from scipy.spatial.transform import Rotation
    from nose_donors import unpack_member,SAMPLES
    from surface import normals
    second=(folder/(SECOND_POSE+'.first')).is_file()
    pose=SECOND_POSE if second else 'HSR0028-Body-058'
    raw=(folder/'model.head').read_bytes()
    name=pose+'/model0.dat_rnd.dat'
    with zipfile.ZipFile(folder/'reality_capture.last') as z:
        item=z.getinfo(name)
        offset=item.header_offset-z.infolist()[0].header_offset
        start=offset+30+len(name)
        b=zlib.decompress(raw[start:start+item.compress_size],-15)
        if zlib.crc32(b)!=item.CRC or b[:4]!=b'DRM\0':raise ValueError("Geometry mismatch")
    count=struct.unpack_from('<I',b,20)[0]
    if count!=(2502631 if second else 2499858):raise ValueError("Wrong capture geometry")
    w=np.frombuffer(b,dtype='<f8',count=count*3,offset=(88 if second else 72)+4*count).reshape(-1,3)*1000.
    source=((folder if second else donor)/(pose+'.first')).read_bytes()
    if sha256(source).hexdigest()!=(SECOND_HASH if second else SAMPLES[pose][-1]):raise ValueError("Incorrect LOD0")
    obj=unpack_member(source,pose)
    p=np.loadtxt((l for l in BytesIO(obj) if l.startswith(b"v ")),usecols=(1,2,3))*1000.
    f=np.loadtxt((l.replace(b"/",b" ")for l in BytesIO(obj)if l.startswith(b"f ")),dtype=np.int32,usecols=(1,3,5))-1
    n=normals(p,f)
    tree=cKDTree(p)
    sample=w[(w[:,2]<1150.)&(w[:,2]>60.)][::37]
    Q=Rotation.from_euler("z",-62.45 if second else -103,degrees=True).as_matrix()
    shift=p.mean(0)-Q@w.mean(0)
    for step in range(40):
        q=sample@Q.T+shift
        dist,idx=tree.query(q)
        mask=dist<max(5.,40.-step*2)
        if mask.sum()<.25*len(sample):raise ValueError("Failed to align export")
        normal=n[idx[mask]]
        rhs=np.sum((p[idx[mask]]-q[mask])*normal,axis=1)
        J=np.c_[np.cross(q[mask],normal),normal]
        wt=(1+(rhs/max(.15,10.-.8*step))**2)**(-.5)
        x=np.linalg.lstsq(J*wt[:,None],rhs*wt,rcond=None)[0]
        rot=Rotation.from_rotvec(x[:3]).as_matrix()
        Q=rot@Q
        shift=shift@rot.T+x[3:]
        if step>18 and np.max(abs(x))<1.e-7:break
    q=sample@Q.T+shift
    ds,idx=tree.query(q)
    delta=np.sum((q-p[idx])*n[idx],axis=1)
    head=w[w[:,2]>1370.][::9]@Q.T+shift
    hd,ids=tree.query(head)
    hdel=np.sum((head-p[ids])*n[ids],axis=1)
    return dict(scale=1.,rotation=Q.tolist(),translation_mm=shift.tolist(),
                registration_region_mm=[60,1150],fit_samples=len(q),
                fit_point_to_plane_mm=np.percentile(abs(delta),[50,95]).tolist(),
                test_point_to_plane_mm=np.percentile(abs(hdel),[50,95]).tolist(),
                fit_nn_mm=np.percentile(ds,[50,95]).tolist(),test_nn_mm=np.percentile(hd,[50,95]).tolist(),
                source_sha256=sha256(source).hexdigest(),rc_member_sha256=sha256(b).hexdigest())


def triangulate(cams,observations):
    """Solve a point only from measured training pixels and known camera geometry."""
    if len(observations)<2:
        raise ValueError("Need observations from two or more cameras")
    A=np.zeros((3,3))
    b=np.zeros(3)
    directions=[]
    for key,uv in observations.items():
        cam=cams[key]
        px=np.asarray(uv,dtype=float)
        if px.shape!=(2,) or not np.isfinite(px).all() or np.any(px<0) or np.any(px>=cam.size):
            raise ValueError("Point outside image")
        ray=cam.rays(px)
        if np.linalg.norm(cam.project(cam.C+1000*ray)-px)>.001:
            raise ValueError("Cannot invert lens")
        directions.append(ray)
        plane=np.eye(3)-np.outer(ray,ray)
        A+=plane
        b+=plane@cam.C
    rays=np.asarray(directions)
    angle=np.degrees(np.arccos(np.min(np.clip(abs(rays@rays.T),0,1))))
    if angle<4.:
        raise ValueError("Insufficient parallax")
    def residual(x):
        return np.concatenate([cams[key].project(x)-uv for key,uv in observations.items()])
    result=least_squares(residual,np.linalg.solve(A,b),loss='soft_l1',f_scale=3.)
    if not result.success or not np.isfinite(result.x).all():
        raise ValueError("No triangulation")
    if any((cams[k].R@(result.x-cams[k].C))[2]<=0 for k in observations):
        raise ValueError("Behind a camera")
    return result.x,float(angle)


def score(cams,fit,test):
    if not test or set(fit)&set(test):
        raise ValueError("Holdout must be present and distinct")
    x,angle=triangulate(cams,fit)
    def errors(obs):
        err={}
        for k,px in obs.items():
            c=cams[k]
            if np.any(np.asarray(px)<0) or np.any(np.asarray(px)>=c.size) or not np.isfinite(px).all():
                raise ValueError("Invalid pixel coordinates")
            err[k]=float(np.linalg.norm(c.project(x)-px))
        return err,float(np.mean(np.square(list(err.values())))**.5)
    train,rms=errors(fit)
    held,hold_rms=errors(test)
    return dict(obj_mm=x.tolist(),views=list(fit),parallax_deg=angle,train_rms_px=rms,
                train_errors_px=train,holdout_px=hold_rms,holdout_errors_px=held)


def digest(path):
    return sha256(Path(path).read_bytes()).hexdigest()


def evaluate(folder):
    from nose_donors import LICENSE,PAGE
    from nose_scan import project
    source=folder/"observations.at"
    obs=json.loads(source.read_text(encoding="utf8"))
    seen={k for item in obs["fit"].values() for k in item}
    held={k for item in obs["test"].values() for k in item}
    if seen&held or set(obs["fit"])!=set(obs["test"]):
        raise ValueError("Holdout camera leakage or missing labels")
    hashes={key+ext:digest(folder/(key+ext)) for key in sorted(seen|held) for ext in (".xmp",".jpg")}
    if hashes!=obs["sha256"]:
        raise ValueError("Source photo or calibration changed")
    cams={key:camera(folder,key) for key in sorted(seen|held)}
    points={name:score(cams,m,obs["test"][name]) for name,m in obs["fit"].items()}
    # The independent 3D measurements are already frozen. The scan is only
    # used for the second coordinate system and surface distance readout.
    p,tri,m=scan_pair(folder)
    if m["pose"]!=obs["source_pose"]:
        raise ValueError("Mismatched projection and scan")
    x=np.array([a["obj_mm"] for a in points.values()])
    q=(x-np.array(m['seed_mm']))[:,[0,2,1]]*[-1.,1.,1.]
    nasal=(q-np.array(m['origin_mm']))@np.array(m['frame']).T-m['translation_mm']
    closest,_,ids=project(p,tri,nasal)
    for i,(name,ref) in enumerate(points.items()):
        ref.update(nasal_mm=nasal[i].tolist(),surface_mm=float(np.linalg.norm(closest[i]-nasal[i])),
                   face=int(ids[i]),is_rim=name.startswith("rim_"))
    rim=[a for a in points.values() if a["is_rim"]]
    stats={key:float(np.median([a[key] for a in rim])) for key in ("train_rms_px","holdout_px","surface_mm")}
    return dict(source_pose=obs["source_pose"],source=PAGE,license=LICENSE,
                credit="HSRD-100 by Digital Reality Lab (www.digitalrealitylab.com), CC BY 4.0. "
                       "Manual photo observations, rigid registration and triangulation for AGE.",
                observation_sha256=digest(source),input_sha256=hashes,
                world_sha256=digest(folder/"world.json"),scan=m,
                fit_cameras=sorted(seen),test_cameras=sorted(held),
                points=points,median_rim=stats)


def camera_check(folder,keys,pose):
    """Independent rig sanity check outside the central facial band.

    Use the provider's original masks as 2D observations. The reference
    points on the model are only used to predict the outer boundaries.
    """
    from nose_donors import unpack_member
    from io import BytesIO
    src=folder if pose==SECOND_POSE else folder.parent/"nose-donors"
    obj=unpack_member((src/(pose+".first")).read_bytes(),pose)
    points=np.loadtxt((l for l in BytesIO(obj)if l.startswith(b"v ")),usecols=(1,2,3))*1000.
    points=points[points[:,2]>850]
    report={}
    for k in sorted(keys):
        a=camera(folder,k)
        mask=folder/(k+".mask.png")
        with Image.open(mask) as im:
            if im.size!=a.size or im.mode!="L":
                raise ValueError("Unexpected segmentation format")
            fg=np.asarray(im)>127
        w,h=a.size
        # Outside the calibrated field a high order radial polynomial can fold
        # unrelated body points back into a camera. Clip the pinhole frustum first.
        local=(points-a.C)@a.R.T
        raw=a.pp+a.f*local[:,:2]/local[:,2:]
        radius=np.array(a.size)*.10
        valid=(local[:,2]>0)&((raw>-radius)&(raw<np.array(a.size)+radius)).all(1)
        uv=a.project(points[valid])
        # 20 px stripes. Only exterior head/hair, neck and shoulders.
        bins=np.floor(uv[:,1]/20).astype(int)
        good=(bins>=0)&(bins<h//20)
        lo,hi=np.full(h//20,np.inf),np.full(h//20,-np.inf)
        np.minimum.at(lo,bins[good],uv[good,0])
        np.maximum.at(hi,bins[good],uv[good,0])
        errors=[]
        for i in range(h//20):
            if .25*h <= 20*i <= .70*h:
                continue
            xs=np.where(np.any(fg[20*i:20*i+20],axis=0))[0]
            if len(xs)<100 or hi[i]-lo[i]<100:
                continue
            for target,pred in ((xs[0],lo[i]),(xs[-1],hi[i])):
                if 12<target<w-12:
                    errors.append(float(pred-target))
        if len(errors)<12:
            report[k]=dict(status="insufficient",samples=len(errors),mask_sha256=digest(mask))
            continue
        mad=float(np.median(abs(np.array(errors))))
        report[k]=dict(status="inconsistent" if mad>100 else "ok",
                       median_abs_px=mad,median_signed_px=float(np.median(errors)),
                       samples=len(errors),mask_sha256=digest(mask))
    return report


def diagnostics(folder,report):
    keys=report["fit_cameras"]+report["test_cameras"]
    cameras=camera_check(folder,keys,report["source_pose"])
    fit_bad=[k for k in report["fit_cameras"] if cameras[k]["status"]!="ok"]
    test_ok=[k for k in report["test_cameras"] if cameras[k]["status"]=="ok"]
    accepted={}
    for k,v in report["points"].items():
        errors=[px for key,px in v["holdout_errors_px"].items() if key in test_ok]
        accepted[k]=float(np.mean(np.square(errors))**.5) if errors and not fit_bad else None
    good_rim=[value for name,value in accepted.items() if value is not None and name.startswith('rim_')]
    hashes={f:digest(folder/f) for f in ('model.head','photos.last','reality_capture.last')}
    return dict(source_pose=report["source_pose"],source_sha256=hashes,
                note="Post hoc inspection of the provider masks. No camera was refit. "
                     "All raw held-out measurements remain in result.json.",
                cameras=cameras,mask_check=dict(stripe_px=20,excluded_height_fraction=[.25,.70],
                                               max_median_abs_edge_px=100),
                incompatible_fit_cameras=fit_bad,qualified_holdout_cameras=test_ok,
                qualified_holdout_rms_px=accepted,
                all_rim_holdout_median_px=report["median_rim"]["holdout_px"],
                qualified_rim_holdout_median_px=float(np.median(good_rim)) if good_rim else None)


def main():
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--prepare",action="store_true",help="Compute and save camera to OBJ transform")
    cli.add_argument("--write",action="store_true",help="Write new measurements")
    cli.add_argument("--check-world",action="store_true",help="Check the rigid alignment against raw data")
    cli.add_argument("--audit",action="store_true",help="Write separate camera sanity checks")
    args=cli.parse_args()
    folder=args.root.resolve()
    donors=folder.parent/'nose-donors'
    def create(name,record):
        with (folder/name).open("x",encoding="utf8") as stream:
            json.dump(record,stream,indent=2,allow_nan=False)
    if args.prepare or args.check_world:
        frame=world_transform(folder,donors)
        if frame["test_point_to_plane_mm"][1]>.5:
            raise ValueError("World registration failed")
        if args.prepare:
            create("world.json",frame)
        elif frame!=json.loads((folder/"world.json").read_text(encoding="utf8")):
            raise ValueError("Changed registration")
    if args.prepare and not args.write:
        return
    result=evaluate(folder)
    if args.write:
        create("result.json",result)
    else:
        old=json.loads((folder/'result.json').read_text(encoding="utf8"))
        if result!=old:
            raise ValueError("Changed observations or frame")
    diagnosis=diagnostics(folder,result)
    if args.audit:
        create("calibration.json",diagnosis)
    elif not args.write or (folder/"calibration.json").is_file():
        old=json.loads((folder/"calibration.json").read_text(encoding="utf8"))
        if diagnosis!=old:
            raise ValueError("Changed camera diagnostic")
    print(result["source_pose"],result["median_rim"],diagnosis["qualified_rim_holdout_median_px"])
    for k,v in result["points"].items():
        print(k,np.round(v["nasal_mm"],2),round(v["surface_mm"],3),
              round(v["train_rms_px"],3),round(v["holdout_px"],3))


if __name__=="__main__":
    main()
