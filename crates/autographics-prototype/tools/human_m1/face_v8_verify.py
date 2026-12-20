"""Audit the new adaptive topology, ocular pivots and independent fourth morph."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np

from bake import write_json
from face_v6_views import KEYS,pair
from face_v8_base import Head
from face_v8_contacts import decode,TARGETS
from face_v8_topology import Grid,edge_audit
from face_v8_model import PRIOR,preset
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require


def row(label,value,unit="mm"):
    return dict(label=label,value=value,unit=unit)


def inspect(root,k,contact):
    actor,source=pair(root,k)
    _,dest=pair(root,k,True)
    before,after=[d/(k+".glb") for d in (source,dest)]
    rec=read_json(root/("controls" if k==actor else "studies")/(k+".at"))
    require(rec["prior_sha256"]==digest(PRIOR) and rec["parameters"]==preset(actor),"Edited recipe")
    require(digest(before)==rec["source_sha256"]==contact["v7"]["sha256"] and
            digest(after)==rec["glb_sha256"]==contact["v8"]["sha256"],"Contact results are stale")
    m=Head(before,actor)
    grid=Grid(m)
    p,moves,f,(times,track)=decode(m,grid,after)
    _,_,_,(old_time,old_track)=decode(m,None,before)
    old_keys=np.searchsorted(times,old_time)
    require(np.array_equal(times[old_keys],old_time) and np.array_equal(track[old_keys,:3],old_track)
            and np.array_equal(track[:,3],np.isclose(times,2.4)),"Changed expression track")
    for column in range(3):
        require(np.allclose(track[:,column],np.interp(times,old_time,old_track[:,column]),atol=1.e-6),
                "Changed original interpolation")
    doc,buf=parse(after.read_bytes())
    n=len(m.p)
    prim=doc["meshes"][0]["primitives"][0]
    attr=prim["attributes"]
    require(m.doc["nodes"]==doc["nodes"] and m.doc["skins"]==doc["skins"] and
            np.array_equal(channel(doc,buf,13),channel(m.doc,m.buffer,13)) and
            np.array_equal(channel(doc,buf,15)[old_keys],channel(m.doc,m.buffer,15)),"Changed skeleton or keys")
    require(all(len(channel(doc,buf,index))==len(p) and np.isfinite(channel(doc,buf,index)).all()
                for index in attr.values()),"Invalid stream length or values")
    weights=channel(doc,buf,attr["WEIGHTS_0"])
    joints=channel(doc,buf,attr["JOINTS_0"])
    require(np.array_equal(weights[:n],m.read(m.attr["WEIGHTS_0"])) and np.all(weights>=0)
            and np.allclose(weights.sum(1),1.,atol=1.e-6) and np.all(joints==[0,1,0,0]),"Weight drift")
    ns=channel(doc,buf,attr["NORMAL"])
    require(np.allclose(np.linalg.norm(ns,axis=1),1.,atol=1.e-5),"Bad surface normal")
    for morph in prim["targets"]:
        dn=channel(doc,buf,morph["NORMAL"])
        require(np.allclose(np.linalg.norm(ns+dn,axis=1),1.,atol=1.e-5),"Bad pose normal")
    # UV duplicates are not cracks. Compare the welded skin independently of
    # the added open strips, which have intentional boundaries.
    base_rows=n+len(grid.edges)
    _,representative,back=np.unique(p[:base_rows],axis=0,return_index=True,return_inverse=True)
    back=back.ravel()
    old=edge_audit(m.weld[m.f])
    new=edge_audit(back[grid.faces])
    require(old==new and not new["nonmanifold"] and not new["inconsistent"],"Topology regression")
    for field in (weights,*moves):
        require(np.allclose(field[:base_rows],field[representative[back]],atol=.0001,rtol=0.),"Split seam drift")
    require(rec["stats"]["topology"]==grid.stats and len(p)==rec["stats"]["vertices"]
            and len(f)==rec["stats"]["triangles"],"Wrong refinement counts")
    ball=(m.moves[2]!=0.).any(1)
    offset=(p[:n]-m.p)[ball]
    offset[:,0]-=m.sign[ball]*rec["parameters"]["orbital"]
    collar=m.y< -82.
    def peak(v):
        return float(np.linalg.norm(v,axis=1).max())
    gaze=peak(moves[2,:n]-m.moves[2])
    drift=peak(offset)
    neck=peak((p[:n]-m.p)[collar])
    require(max(drift,gaze,neck,peak(moves[3,:n][ball]))<.0001,"Nonrigid globe, gaze or torso drift")
    require(np.linalg.matrix_rank(moves.reshape(4,-1))==4,"Dependent controls")
    for name in ("oral","orbital"):
        samples=contact["v8"][name]["poses"]
        require(all(not v["counts"]["skin_skin"] and not v["flips"]["skin"] and
                    (name!="oral" or v["total"]==0) for v in samples),"Contact check failed "+k)
    meta=rec["stats"]["eyes"]
    summary=[row("网格行",len(p),"行"),row("三角面",len(f),"面"),
             row("睁眼中央间隙",meta["pos"]["neutral_mm"]),row("闭眼中央间隙",meta["pos"]["blink_mm"])]
    return dict(summary=summary,glb_sha256=digest(after),topology=grid.stats,old=old,new=new,
                original_rows=n,full_rows=len(p),extra_faces=len(f)-len(m.f),gaze=gaze,
                globe_departure_mm=drift,torso_mm=neck,targets=TARGETS,
                old_bytes=before.stat().st_size,new_bytes=after.stat().st_size)


def summary(root,write):
    c=read_json(root/"contacts.json")
    cal=read_json(root.parent/"face-v8-lab/calibration/report.json")
    result={}
    for k in KEYS:
        result[k]=inspect(root,k,c["cases"][k])
        require(all(entry["models"][k]["v8_sha256"]==result[k]["glb_sha256"] and
                    entry["models"][k]["v7_sha256"]==c["cases"][k]["v7"]["sha256"]
                    for entry in cal["cases"].values()),"Calibration mismatch")
        print(k,result[k]["new"],flush=True)
    for name,values in (("shape.json",result),("validation.json",c),("calibration.json",cal)):
        if write:
            write_json(root/name,values)
        else:
            require(values==read_json(root/name),"V8 evidence drift")


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    summary(args.root.resolve(),args.write)
