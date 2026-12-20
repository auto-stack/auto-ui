"""Static comparison of AGE material, geometry and separately photo-fitted controls."""
from html import escape
import json

VIEWS4={"front":"正面","profile":"正侧","low":"仰视 30°","base":"鼻底"}
PAIRS={"f1":"HSR0028-Body-058","m1":"HSR0081-Body-014"}


def additional():
    for key,pose in PAIRS.items():
        for kind in ("shape_only","optics_only"):
            yield f"trials/{key}/{kind}",key
        yield f"photo-fit/{pose}",key


def evidence_page(root):
    data=json.loads((root/"calibration.json").read_bytes())
    html="""<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE · 鼻部 V4 分项检查</title>
<style>
*{box-sizing:border-box}html{background:#12181e;color:#ebedea;font:16px/1.65 system-ui,sans-serif}
body{margin:0 auto;padding:24px clamp(14px,4vw,80px) 60px;max-width:1860px}
a,small{color:#88e1c8}a{text-underline-offset:4px}nav a{margin-right:1.4em}
h1,h2,h3{line-height:1.24}h1{font-size:clamp(25px,3vw,42px);margin-bottom:12px}
h2{border-top:1px solid #435360;padding-top:24px;margin:36px 0 10px}h3{font-size:17px;margin:28px 0 8px}
p{max-width:62em;color:#b9c8d0;margin:6px 0 12px}b{color:#fff}figure{margin:0;background:#1c242d}
img{width:100%;display:block}figcaption{padding:7px 12px;font-size:14px}
.row{display:grid;grid-template-columns:repeat(4,1fr);gap:10px}
.facts{display:grid;grid-template-columns:repeat(3,1fr);gap:10px;color:#acbdc6}
.facts div{padding:12px 15px;background:#1c272d}.facts b{display:block;font-size:21px;font-weight:500}
@media(max-width:820px){.row{grid-template-columns:repeat(2,1fr)}.facts{display:block}.facts div{margin-top:4px}}
</style>
<nav><a href="index.html">← 成人对照</a><a href="#f1">F1</a><a href="#m1">M1</a><a href="calibration.json">标定与拟合数据</a></nav>
<h1>几何、材质和实拍拟合</h1>
<p>逐列比较同一机位的原始 AGE 截图。单击查看原图。第四列是合成角色的入选方案。每组最后的实拍拟合另用一套参数，只测试能从照片恢复多少外表面形状。</p>"""
    def image(file,label):
        return (f'<figure><a href="{file}"><img alt="{escape(label)}" src="{file}"></a>'
                f'<figcaption>{escape(label)}</figcaption></figure>')
    for key,pose in PAIRS.items():
        study=data[pose]
        dense,fit,diag=(study[k] for k in ("dense","photo_to_age","camera_diagnostics"))
        html+=f'<h2 id="{key}">{key.upper()}　固定机位分项对照</h2>'
        for angle,title in VIEWS4.items():
            html+=f'<h3>{title}</h3><div class="row">'
            for folder,label in (("before","V3 原始"),(f"trials/{key}/shape_only","只换几何"),
                                 (f"trials/{key}/optics_only","只换材质"),("after","V4 两者合用")):
                html+=image(f"{folder}/{key}/{angle}.png",label)
            html+="</div>"
        html+=f'<h2>{pose}　照片拟合到 {key.upper()}</h2>'
        html+='<p>用五台相机估计表面，再用 20 项形状参数拟合。扫描网格只用于本次形状的距离检查。两个身份都出现在上代供体库中，扫描和照片也来自同次拍摄。</p>'
        a,b=[fit[s]["area_rms_mm"] for s in ("before","after")]
        html+=f"""<div class="facts"><div>照片重建 · 全区中位 / P95
        <b>{dense['all']['median_mm']:.2f} / {dense['all']['p95_mm']:.2f} mm</b></div>
        <div>达到匹配条件的网格采样点<b>{dense['coverage']:.1%}</b></div>
        <div>AGE 受测外表面 · 面积加权 RMS<b>{a:.3f} → {b:.3f} mm</b></div></div>"""
        html+=f"<p>六个孔缘点的留出重投影误差中位数为 {diag['all_rim_holdout_median_px']:.2f} 像素。"
        excluded=sorted(set(study["sparse"]["test_cameras"])-set(diag["qualified_holdout_cameras"]))
        if excluded:
            html+=f"其中 {'、'.join(excluded)} 的外轮廓检查异常。仅计合格相机时为 {diag['qualified_rim_holdout_median_px']:.2f} 像素。"
        html+='不可见的孔壁仍由模型先验决定。</p><div class="row">'
        for angle,title in VIEWS4.items():
            html+=image(f"photo-fit/{pose}/{key}/{angle}.png",title+" · 实拍拟合")
        html+="</div>"
    return html+'<p><a href="CREDITS.md">数据来源与授权</a></p></html>'
