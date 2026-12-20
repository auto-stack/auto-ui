"""Rebuild selected V4 GLBs, measure both surfaces identically, isolate material vs shape."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

from bake import AGE, write_json
from mv_measure import read_json, digest
from nose_v4_fit import Case, KEYS
from nose_views import VIEWS, CENTRES
from verify import require
from verify_nose import inspect_mesh


def isolated(case, parameters, capture):
    output={}
    for name,values,skin in [("optics_only",{},case.opts),("shape_only",parameters,None)]:
        folder=case.trials/name
        if capture and not folder.exists():
            case.trial(values,folder,skin)
        model=folder/(case.actor+".glb")
        expected=sha256(case.chart.glb(values,skin)).hexdigest()
        require(digest(model)==expected,"Ablation GLB drift")
        images=folder/case.actor
        errors=case.measure(folder,case.actor,strict=False)[0]
        report=read_json(images/"report.json")
        require(report["passed"] and len(report["shots"])==4,"Incomplete ablation")
        output[name]=dict(sha256=expected,errors=errors,
                          images={s["name"]:digest(images/s["file"]) for s in report["shots"]})
    return output


def measure(case, capture=False):
    rec=read_json(case.control)
    trials=read_json(case.trials/"search.json")
    require(all(rec[k]==v for k,v in case.provenance().items()) and
            rec["trial"]==trials["winner"],"Unmatched input or selection")
    opts=rec["parameters"]
    winner=next(i for i in trials["attempts"] if i["trial"]==rec["trial"])
    dst=case.destination/(case.key+".glb")
    require(sha256(case.chart.glb(opts,rec["optics"])).hexdigest()==rec["glb_sha256"]==
            digest(dst)==winner["glb_sha256"] and opts==winner["parameters"],"Changed selected GLB")
    # Study aliases a/b/c retain the underlying f1/m1 root node. Inspect
    # the byte-identical file named for that node, as required by verify_nose.
    candidate=case.trials/rec["trial"]/(case.actor+".glb")
    require(digest(candidate)==digest(dst),"Candidate differs from replay")
    mesh=inspect_mesh(candidate)
    old,new=(case.chart.stats(values,VIEWS[:6]) for values in ({},opts))
    scores=case.measure(case.destination,case.key)[0]
    require(scores==winner["errors"] and case.score(scores,new)==winner["score"],"Replay mismatch")
    summary=[dict(label=label,value=new[key],unit="mm") for key,label in (
        ("mean_edge_mm","外侧缘平均间距"),("min_edge_mm","外侧缘最小间距"),
        ("separation_mm","两孔净距"),("peak_mm","最大位移"))]
    summary.append(dict(label="侧面可见内壁投影",value=new["projected"]["profile"]["visible_mm2"],unit="mm²"))
    return dict(summary=summary,before=old,after=new,trial=rec["trial"],
                candidate_count=len(trials["attempts"]),search_sha256=digest(case.trials/"search.json"),
                local=mesh["local"],source_sha256=rec["source_sha256"],glb_sha256=rec["glb_sha256"],
                isolated=isolated(case,opts,capture) if case.person else {})


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--isolate",action="store_true",help="Render the 16 independent adult ablation frames")
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    root,exe=args.root.resolve(),args.exe.resolve()
    dest=root/"shape.json"
    if args.isolate:
        for key in CENTRES:
            item=measure(Case(root,key,exe),True)
            print(key,item["summary"],flush=True)
    else:
        output={key:measure(Case(root,key,exe)) for key in KEYS}
        if args.write:
            if dest.exists():
                raise FileExistsError(dest)
            write_json(dest,output)
        else:
            require(output==read_json(dest),"Changed measurements")
        print(dest,"validated",len(output))
