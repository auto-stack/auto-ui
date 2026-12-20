"""Browser comparison of true model sections and supplementary spatial measurements."""
from pathlib import Path
import json
from math import isfinite

from verify import require


def plot(sample):
    # SVG axes are global +Z to the right and +Y up. A single 2 mm grid is
    # shared by both generations. Each segment is an actual triangle cut.
    require(sample["before"]["section_x_mm"]==sample["after"]["section_x_mm"],"Section mismatch")
    paths=[]
    for stage in ("before","after"):
        segments=sample[stage]["section"]
        require(segments and all(isfinite(y) and abs(y)<90 for s in segments for point in s
                                 for y in point),"Invalid section coordinates")
        curve="".join(f"M{z:.4f},{-y:.4f}L{w:.4f},{-v:.4f}" for ((y,z),(v,w)) in segments)
        paths.append(f'<path class="{stage}" d="{curve}"/>')
    grid="".join(f"M{x} -6V19M-16 {x}H18" for x in range(-16,20,2))
    return f"""<svg role="img" aria-label="穿过画面右侧鼻孔的等比剖面" viewBox="-16 -6 34 25">
    <path d="{grid}" stroke="#dce6e1" stroke-width=".04" fill="none"/>
    <path d="M-16 0H18M0 -6V19" stroke="#b4c7bf" stroke-width=".06"/>
    <g stroke-width=".115" stroke-linecap="round" fill="none">{''.join(paths)}</g>
    <path d="M-14 16v.5h4V16" fill="none" stroke="#21473b" stroke-width=".09"/>
    <g fill="#21473b" font-size=".88"><text x="-13" y="17.8">4 mm</text><text x="11" y="17.8">向前 →</text></g>
    </svg>"""


def sections(root):
    shape=json.loads((Path(root)/"shape.json").read_bytes())
    transfer=json.loads((Path(root)/"transfer.json").read_bytes())
    rows=""
    for key,title in zip(("both","neg","pos","all"),("留出双侧","留出左侧","留出右侧","完整外表面")):
        entry=transfer["summary"][key]
        rows+=f"<tr><td>{title}</td>"+"".join(f'<td>{entry[k]:.3f}</td>' for k in ("low","high","remeshed"))+"</tr>"
    html="""<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE · 鼻翼与孔壁剖面</title>
<style>
*{box-sizing:border-box}body{margin:auto;padding:0 clamp(14px,4vw,62px) 5em;max-width:1450px;border-top:4px solid #183b38;background:#f8f9f6;color:#193536;font:16px/1.65 system-ui,sans-serif}
a{color:#076865;text-underline-offset:4px}nav{display:flex;flex-wrap:wrap;gap:1em;align-items:center;font-size:14px;margin:14px auto 28px}nav b{letter-spacing:.15em;margin-right:auto}
h1,h2{margin:0}h1{font-size:clamp(26px,3.4vw,38px)}h2{font-size:19px}
p{max-width:62em;margin:.5em 0 1.2em;color:#46615d}
main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:18px}
article,section{padding:18px;background:white;border:1px solid #d5e1dc;border-radius:10px}
small{color:#47625f}svg{display:block;width:100%;background:#fbfcfa;margin:10px 0;border-radius:6px}
.before{stroke:#d66b27;stroke-dasharray:.38 .14}.after{stroke:#047e75}table{width:100%;border-collapse:collapse;line-height:1.5;font-size:14px;font-variant-numeric:tabular-nums}
td,th{padding:7px 3px;border-bottom:1px solid #e7eeea;text-align:right}td:first-child,th:first-child{text-align:left}
header{display:flex;gap:14px;flex-wrap:wrap;align-items:center;position:sticky;top:0;z-index:2;background:#f8f9f6f5;padding:12px 0}
label{font-weight:650;cursor:pointer}input{accent-color:currentColor}
label:first-child{color:#ae4d1c}label:nth-child(2){color:#00736b}
body:has(#v4:not(:checked)) .before,body:has(#v5:not(:checked)) .after{display:none}
section p{font-size:15px}section h2{margin-bottom:1em}@media(max-width:860px){main{grid-template-columns:1fr}article,section{padding:12px}}
</style><nav><b>AGE　/　HUMAN　05</b><a href="index.html">成人对照</a><a href="studies.html">典型鼻型</a><a href="validation.html">独立验证</a></nav>
<h1>鼻翼和孔壁的真实网格剖面</h1>
<p>沿 V4 画面右侧孔缘的平均横坐标切开两代模型。曲线来自 GLB 三角面和固定平面的交线，无平滑处理。每格 2 个模型毫米，右方为鼻尖方向。可分别关闭任一版本的曲线。</p>
<header><label><input id="v4" type="checkbox" checked> V4 橙色虚线</label><label><input id="v5" type="checkbox" checked> V5 绿色实线</label><small>每侧增加 8 圈支撑线</small></header><main>"""
    for key,label in zip(("f1","m1","a","b","c"),("成年女性","成年男性","小巧圆鼻尖","宽厚鼻翼","高凸下垂鼻尖")):
        data=shape[key]
        a,b=data["before"],data["after"]
        html+=f"""<article><h2>{key.upper()}　{label}</h2><small>X = {a['section_x_mm']:.2f} mm　·　新增 {b['vertices']-a['vertices']:,} 个顶点</small>
        {plot(data)}<table><tr><th>局部读数</th><th>V4</th><th>V5</th></tr>
        <tr><td>外侧缘平均间距 mm</td><td>{a['mean_edge_mm']:.3f}</td><td>{b['mean_edge_mm']:.3f}</td></tr>
        <tr><td>仰视可见内壁 mm²</td><td>{a['projected']['low']['visible_mm2']:.2f}</td><td>{b['projected']['low']['visible_mm2']:.2f}</td></tr>
        <tr><td>正侧可见内壁 mm²</td><td>{a['projected']['profile']['visible_mm2']:.2f}</td><td>{b['projected']['profile']['visible_mm2']:.2f}</td></tr></table></article>"""
    return html+f"""<section><h2>独立样本上的拓扑复查</h2>
    <p>同一组 4 人 × 2 个底座。固定拟合参数和对齐姿态，增加统一的孔缘与内壁支撑线后再次测量。数值为各组合面积加权 RMS 的平均值，按统一模型尺度计，越低越好。</p>
    <table><tr><th>受测区</th><th>20 轴</th><th>104 轴</th><th>104 轴加新拓扑</th></tr>{rows}</table>
    <p>对照网格来自 AST-Face 的标准化数据，只能检验可见外表面。剖面图中的深部形状仍由设计参数确定。外侧缘间距是两圈控制点的距离，不能代替真实组织厚度。</p>
    <p>内壁投影按 0.1 mm 网格进行深度检测，沿用 V4 标记并插值到新增顶点。接近零的结果容易受角度影响。可见面积越大并不代表越真实。</p>
    <a href="transfer.json">拓扑复查数据</a>　<a href="shape.json">剖面与网格数据</a></section></main></html>"""
