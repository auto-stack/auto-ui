"""Post-fit topology audit. Replay frozen identity and pose parameters with no re-fitting."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from scipy.spatial.transform import Rotation

from bake import write_json
from mv_measure import read_json,digest
from nose_unseen import load_unseen
from nose_v5_basis import load,chart_for
from nose_v5_holdout import exact_distance,FOLDS
from nose_v5_mesh import Patch,DEFAULTS,stitch
from verify import require


def assembled(patch,params):
    # Reconstruct in the same chart, retaining only the original exterior.
    c=patch.c
    delta,added=patch.deform(dict(params,lining=DEFAULTS))
    vertices=np.vstack([c.p+delta,added])
    ix=np.r_[patch.idx,len(c.p)+np.arange(len(added))]
    i,j,k,r,s=[ix[t] for t in patch.streams]
    f=ix[patch.base]
    f=f[(f>=0).all(1)]
    tri=stitch(f,(i,j,k,r,s),vertices)
    weight=np.r_[c.interior,c.interior[patch.local_edge].mean(1)]
    return vertices,tri[(weight[tri]<.50).all(1)]


def run(root):
    report=read_json(root/"holdout-local.json")
    require(report["protocol_sha256"]==digest(root/"holdout-protocol.json"),"Changed split")
    scans=load_unseen(root.parent/"nose-unseen")
    results={}
    for actor,subjects in report["cases"].items():
        c=chart_for(root,actor)
        patch=Patch(c,load(root,actor,c))
        for name,entry in subjects.items():
            raw=scans[name][0]
            for fold,r in entry["folds"].items():
                pose=Rotation.from_rotvec(r["rotation_rad"])
                target=pose.apply(raw[r["score_ids"]])+r["shift_mm"]
                # The fixed lining preset is identical for all held-out identities.
                p,f=assembled(patch,r["high"]["parameters"])
                d=exact_distance(p,f,target)
                rms=float(np.average(d*d,weights=r["weights_mm2"])**.5)
                results.setdefault(fold,[]).append(dict(actor=actor,sample=name,
                    low=r["low"]["metrics"]["area_rms_mm"],
                    high=r["high"]["metrics"]["area_rms_mm"],remeshed=rms))
    summary={fold:{k:float(np.mean([v[k] for v in results[fold]]))
                   for k in ("low","high","remeshed")} for fold in FOLDS}
    return dict(lineage=report["protocol_sha256"],units=report["protocol"]["units"],
                scope="Supplementary exterior check after applying the fixed remeshing controls. No refit.",
                fixed_lining=DEFAULTS,summary=summary,measurements=results)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("output",type=Path)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    result=run(args.root.resolve())
    path=args.output/"transfer.json"
    if args.write:
        write_json(path,result)
    else:
        require(read_json(path)==result,"Transfer replay drift")
    print(result["summary"])
