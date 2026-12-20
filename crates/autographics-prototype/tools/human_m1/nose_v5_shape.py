"""Read back the actual V5 GLBs, including the newly inserted rings and pose checks."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import json
import numpy as np

from bake import AGE,write_json
from mv_measure import digest,read_json
from nose_shape3 import paths
from nose_v5_base import KEYS
from nose_v5_fit import Fit
from nose_v5_mesh import CUTS,parse,channel
from nose_views import CENTRES
from verify import require
from verify_nose import inspect_mesh


def section(p,f,x):
    """Segment soup in Y/Z at the same local sagittal plane, in model millimetres."""
    t=p[f]
    select=(t[:,:,0].min(1)<x)&(t[:,:,0].max(1)>=x)
    a=t[select]
    b=np.roll(a,-1,axis=1)
    hits=(a[:,:,0]<x)!=(b[:,:,0]<x)
    require((hits.sum(1)==2).all(),"Invalid plane intersection")
    a,b=a[hits],b[hits]
    d=(x-a[:,0])/(b[:,0]-a[:,0])
    return (a+d[:,None]*(b-a))[:,1:].reshape(-1,2,2).round(5).tolist()


def read_geometry(patch,blob,updated):
    c=patch.c
    doc,buf=parse(blob)
    p=channel(doc,buf,patch.attr["POSITION"]).astype(float)
    model=(p-np.array(CENTRES[c.key]))*1000.
    f=channel(doc,buf,c.prim["indices"]).reshape(-1,3)
    # Pull the unchanged part back into the original welded vertex order.
    n=patch.count
    ids=patch.idx
    w=c.interior
    if updated:
        ids=np.r_[ids,len(c.p)+np.arange(len(p)-n)]
        w=np.r_[w,w[patch.local_edge].mean(1)]
    tri=ids[f]
    tri=tri[(tri>=0).all(1)]
    q=np.vstack([model[c.rows[c.unique]],model[n:]])
    require(len(q)==len(w) and np.isfinite(q).all(),"Inconsistent local stream")
    lip=q[c.indices["lip"]]
    outer=q[c.indices["outer"]]
    spacing=np.linalg.norm(outer-lip,axis=2)[:,7:11]
    original=c.p+c.tip
    support=abs(patch.depth+0.25)<.85
    motion=np.linalg.norm(q[:len(c.p)]-original,axis=1)
    views={name:paths(q,tri,w,az,el) for name,az,el in
           (("profile",90,0),("low",0,-30),("base",0,-65))}
    reference_x=float(original[c.indices["lip"][1],0].mean())+.0317
    return dict(vertices=len(p),triangles=len(f),bytes=len(blob),
                mean_edge_mm=float(spacing.mean()),min_edge_mm=float(spacing.min()),
                clearance_mm=float(lip[1,:,0].min()-lip[0,:,0].max()),
                peak_mm=float(motion.max()),rim_rms_mm=float(np.mean(motion[support]**2)**.5),
                projected=views,section_x_mm=reference_x,section=section(q,tri,reference_x))


def verify_streams(patch,blob):
    c=patch.c
    doc,buf=parse(blob)
    require(doc["skins"]==c.doc["skins"] and doc["animations"]==c.doc["animations"] and
            doc["materials"]==c.doc["materials"],"Changed skin, action or material")
    for img in doc["images"]:
        def image_bytes(d,b):
            view=d["bufferViews"][img["bufferView"]]
            start=view["byteOffset"]
            return b[start:start+view["byteLength"]]
        require(image_bytes(doc,buf)==image_bytes(c.doc,c.bin),"Changed V4 texture")
    names={key:patch.attr[key] for key in ["TEXCOORD_0","JOINTS_0","WEIGHTS_0","COLOR_0"]}
    names.update({f"morph_{i}":t["POSITION"] for i,t in enumerate(c.prim["targets"])})
    results={}
    for label,idx in names.items():
        old,new=channel(c.doc,c.bin,idx),channel(doc,buf,idx)
        require(len(new)==len(old)+len(patch.edge) and np.array_equal(new[:len(old)],old),
                "Changed existing vertex attributes")
        midpoint=old[patch.edge].mean(1).astype(new.dtype)
        require(np.array_equal(new[len(old):],midpoint),"Bad transfer "+label)
        results[label]=sha256(old.tobytes()).hexdigest()
    return results


def verify(case):
    record=read_json(case.control)
    require(all(record[k]==v for k,v in case.identity.items()),"Control source mismatch")
    selected=case.trials/record["trial"]/(case.actor+".glb")
    output=case.destination/(case.key+".glb")
    patch=case.chart
    params=record["parameters"]
    blob=patch.glb(params)
    require(digest(selected)==digest(output)==sha256(blob).hexdigest()==record["glb_sha256"],
            "V5 replay failed")
    mesh=inspect_mesh(selected)["local"]
    search=read_json(case.trials/"search.json")
    winner=next(row for row in search["attempts"] if row["trial"]==search["winner"])
    require(winner["parameters"]==params and winner["errors"]==
            case.measure(case.destination,case.key)[0] and search["geometry"]==mesh,
            "Measurements do not survive production export")
    protected=verify_streams(patch,blob)
    before=read_geometry(patch,patch.c.original,False)
    after=read_geometry(patch,blob,True)
    n=after["vertices"]-before["vertices"]
    require(n==len(patch.edge) and after["triangles"]-before["triangles"]==2*n and
            after["min_edge_mm"]>.45 and after["clearance_mm"]>3.5,"Unsafe aperture")
    coeff=np.array(params["residual"])
    bands=[np.linalg.norm(patch.high[:,:,a:b]@coeff[a:b],axis=-1)
           for a,b in [(0,6),(6,60),(60,84)]]
    summary=[dict(label="新增环线 / 侧",value=len(CUTS),unit="圈"),dict(label="新增顶点",value=n,unit="个"),
             dict(label="外侧缘平均间距",value=after["mean_edge_mm"],unit="mm"),
             dict(label="孔缘位移 RMS",value=after["rim_rms_mm"],unit="mm"),
             dict(label="正侧内壁投影",value=after["projected"]["profile"]["visible_mm2"],unit="mm²")]
    return dict(summary=summary,before=before,after=after,protected_sha256=protected,
                ring_vertices=24*patch.stride,search_sha256=digest(case.trials/"search.json"),
                basis_sha256=case.identity["basis_sha256"],trial=record["trial"],mesh=mesh,
                coefficient_peak_mm=[float(x.max()) for x in bands],glb_sha256=record["glb_sha256"])


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--write",action="store_true")
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    cli.add_argument("--combine",action="store_true")
    args=cli.parse_args()
    root=args.root.resolve()
    if not args.combine:
        for key in args.keys:
            result=verify(Fit(root,key,args.exe.resolve()))
            dest=root/"trials"/key/"geometry.json"
            if args.write:
                write_json(dest,result)
            else:
                require(read_json(dest)==json.loads(json.dumps(result)),"Geometry drift")
            print(key,result["summary"],result["coefficient_peak_mm"],flush=True)
    else:
        out={key:read_json(root/"trials"/key/"geometry.json") for key in KEYS}
        if args.write:
            write_json(root/"shape.json",out)
        else:
            require(out==read_json(root/"shape.json"),"Shape drift")
