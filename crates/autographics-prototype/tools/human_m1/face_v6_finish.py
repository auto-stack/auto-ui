"""Preserve the signed area of thin triangles at the edge of lip contact."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import AGE,write_json
from face_v6_model import Midface
from face_v6_views import pair,KEYS
from mv_measure import read_json,digest
from verify import require


def area_vector(p,f):
    a,b,c=p[f].transpose(1,0,2)
    return np.cross(b-a,c-a)


def correction(p,f,q,weld):
    """Move the vertex across the longest edge by minimum signed distance."""
    old=area_vector(p,f)
    now=area_vector(q,f)
    turned=np.flatnonzero((old*now).sum(1)<=0.)
    fix=np.zeros_like(p)
    for i in turned:
        tri=f[i]
        lengths=np.linalg.norm(q[tri]-q[np.roll(tri,-1)],axis=1)
        a,b,c=np.roll(tri,-lengths.argmax())
        n=old[i]
        gradient=np.cross(n,q[b]-q[a])
        step=(.60*(n@n)-n@now[i])*gradient/(gradient@gradient)
        require(np.linalg.norm(step)<.03,"Contact repair exceeds 30 microns in model units")
        fix[weld==weld[c]]=step
    require(np.all((area_vector(q+fix,f)*old).sum(1)>0.),"Reversed skin normal")
    return fix


class Finished(Midface):
    def displacement(self,controls):
        delta,jaw,smile=super().displacement(controls)
        fix=correction(self.p,self.local,self.p+delta,self.weld)
        self.repair=dict(rows=int(np.any(fix,axis=1).sum()),peak_mm=float(np.linalg.norm(fix,axis=1).max()))
        return delta+fix,jaw,smile


def finalize(source,root,key,exe):
    from face_v6_fit import Fit
    case=Fit(root,key,exe)
    actor,folder=pair(root,key)
    case.model=Finished(folder/(key+".glb"),actor,case.rig)
    initial=read_json(source/case.control.relative_to(root))
    require(all(initial[k]==v for k,v in case.identity.items()),"Changed initial fit")
    prior=source/"trials"/key/initial["trial"]/(actor+".glb")
    if prior.exists():
        require(digest(prior)==initial["glb_sha256"],"Initial trial changed")
    values=initial["parameters"]
    data=case.model.glb(values)
    rec=dict(**case.identity,parameters=values,trial=initial["trial"],glb_sha256=sha256(data).hexdigest(),
             repair=case.model.repair,finish_sha256=digest(__file__))
    case.control.parent.mkdir(exist_ok=True)
    write_json(case.control,rec)
    print(key,rec["repair"],flush=True)
    case.replay()


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("source",type=Path,help="Directory holding the selected camera-fit recipes")
    cli.add_argument("root",type=Path,help="New V5 baseline folder")
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    args=cli.parse_args()
    for key in args.keys:
        finalize(args.source.resolve(),args.root.resolve(),key,args.exe.resolve())
