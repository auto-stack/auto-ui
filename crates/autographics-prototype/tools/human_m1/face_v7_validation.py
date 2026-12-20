"""Aggregate release metrics, including all regressions and rejected trials."""
from argparse import ArgumentParser
from pathlib import Path

from bake import write_json
from face_v6_views import KEYS,pair
from face_v7_fit import PRIOR,trial_controls,refinements
from face_v7_shape import row
from mv_measure import digest,read_json
from verify import require


def records(root):
    work=root.parent/"face-v7-lab"
    relay=read_json(work/"dense"/"relay.json")
    scan=read_json(work/"fisher.json")
    shape=read_json(root/"shape.json")
    data={}
    for key in KEYS:
        actor,src=pair(root,key)
        _,out=pair(root,key,True)
        rec=read_json(root/("controls" if actor==key else "studies")/(key+".at"))
        require(digest(src/(key+".glb"))==rec["source_sha256"] and
                digest(out/(key+".glb"))==shape[key]["glb_sha256"]==rec["glb_sha256"] and
                rec["provenance"]["transfer"]["paired"]["basis_sha256"]==relay["basis_sha256"],
                "Changed inputs "+key)
        require(scan["inputs"]["assets"][key]==dict(v6=rec["source_sha256"],v7=rec["glb_sha256"]),
                "Fisher result does not match current characters")
        logged={}
        for name,controls in [("p",list(trial_controls(key))),*refinements(key)]:
            log=read_json(work/"fit"/key/(name+".json"))
            require([i["parameters"] for i in log["attempts"]]==controls,"Candidate set drift")
            for item in log["attempts"]:
                label=item["tag"]
                require(label not in logged,"Duplicate trial")
                logged[label]=dict(rejected=item.get("rejected"),excess=item.get("excess"),
                                   loss=item.get("loss"),sha256=item.get("sha256"))
        require(logged[rec["trial"]]["sha256"]==rec["glb_sha256"] and
                logged[rec["trial"]]["excess"]=={},"Selected candidate is not admissible")
        rejections=sum(q["rejected"] is not None for q in logged.values())
        gates=sum(bool(q["excess"]) for q in logged.values())
        cross=scan["cases"][key]
        hold=relay["cases"][key]["heldout"]
        mesh=shape[key]
        values=[row("参与迁移的中性网格行",mesh["rows"],"行"),
                row("统计迁移峰值",mesh["peaks_mm"]["predicted"]),
                row("面扫起伏峰值",mesh["peaks_mm"]["measured"]),
                row("表情迁移峰值",mesh["peaks_mm"]["motion"]),
                row("独立中性往返 RMS",hold["neutral"]["all"]["transfer_only_rms_mm"]),
                row("独立动作往返 RMS",hold["expression"]["all"]["transfer_only_rms_mm"])]
        for area,name in (("observed","配准区"),("hidden","留出区"),("fold_band","鼻唇沟带"),("cheek_band","邻颊带")):
            for stage in ("v6","v7"):
                values.append(row("Fisher "+name+" · "+stage.upper(),cross[stage][area]["area_rms_mm"]))
        values.extend([row("候选总数",len(logged),"组"),row("接触或量测拒绝",rejections,"组"),
                       row("超过分区容差",gates,"组"),row("通过图像约束",len(logged)-rejections-gates,"组")])
        data[key]=dict(summary=values,trials=logged,selected=rec["trial"])
    return dict(version=7,description="805 个点的往返误差在八名留出对象上计算，仅反映重采样损失。"
                "Fisher 为一份不同身份的扫描。只用 V6 开放区域刚体配准，V7 共用该姿态。"
                "比较两版成品至同一表面的距离，不作身份精度判断。",cases=data,
                bounds=read_json(PRIOR)["gates"],relay=relay,fisher=scan)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    data=records(args.root.resolve())
    path=args.root/"validation.json"
    if args.write:
        write_json(path,data)
    else:
        require(data==read_json(path),"Changed public summary")
    print("V7 summary complete",path)
