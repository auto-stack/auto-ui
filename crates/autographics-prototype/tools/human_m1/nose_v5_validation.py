"""Render validation.html for the V5 offline review, using public aggregate metrics only."""
from html import escape
import json
from math import ceil, isclose, isfinite
from pathlib import Path
from statistics import fmean


FOLDS = {
    "both": ("双鼻翼留出", "同时遮住两侧鼻翼，拟合后只测被遮住的两侧。"),
    "neg": ("左鼻翼留出", "遮住画面左侧鼻翼（−X），只测这一侧。"),
    "pos": ("右鼻翼留出", "遮住画面右侧鼻翼（+X），只测这一侧。"),
    "all": ("全表面拟合", "用整个受测鼻部外表面拟合，再测同一区域。没有遮挡。"),
}


def _scores(summary, metrics):
    if set(metrics) != {"f1", "m1"} or len(metrics["f1"]) != 4 or metrics["f1"].keys() != metrics["m1"].keys():
        raise ValueError("Expected the same four samples on both recipient bases")
    groups = {}
    for fold in FOLDS:
        rows = []
        for name in sorted(metrics["f1"]):
            for base in ("f1", "m1"):
                sample = metrics[base][name][fold]
                low, high = (sample[k]["area_rms_mm"] for k in ("low", "high"))
                if not all(type(x) in (float, int) and isfinite(x) and x >= 0 for x in (low, high)):
                    raise ValueError(f"Invalid RMS for {name}/{base}/{fold}")
                rows.append((name, base, low, high, high-low))
        info = summary[fold]
        means = info["mean_area_rms_mm"]
        if (info["pairs"] != len(rows)
                or info["improved_pairs"] != sum(r[4] < 0 for r in rows)
                or info["worse_pairs"] != sum(r[4] > 0 for r in rows)
                or not all(isclose(fmean(r[i] for r in rows), means[k], abs_tol=1e-12)
                           for i, k in ((2, "low"), (3, "high")))):
            raise ValueError(f"Stale holdout summary for {fold}")
        groups[fold] = rows
    return groups


def _row(sample, base, low, high, change, limit):
    tone, label = ("down", "改善") if change < 0 else ("up", "退步") if change > 0 else ("same", "持平")
    width = 50 * abs(change) / limit
    delta = f"{change:+.3f}" if abs(change) >= .0005 else "<0.001" if change else "0.000"
    return f"""<tr class="{tone}">
<th scope="row">{escape(sample.upper())}</th><td>{base.upper()}</td>
<td>{low:.3f}</td><td>{high:.3f}</td><td class="diff">{label} {escape(delta)}</td>
<td class="bar" aria-hidden="true"><div><i style="width:{width:.4f}%"></i></div></td></tr>"""


def _panel(fold, info, rows, limit):
    title, note = FOLDS[fold]
    means = info["mean_area_rms_mm"]
    better, worse = info["improved_pairs"], info["worse_pairs"]
    same = len(rows)-better-worse
    ties = f" · 持平 {same}" if same else ""
    body = "".join(_row(*r, limit) for r in rows)
    return f"""<section id="{fold}" aria-labelledby="{fold}-title">
<header><h2 id="{fold}-title">{title}</h2><span>改善 {better} · 退步 {worse}{ties}</span></header>
<p>{note}</p>
<div class="mean">平均误差　<b>{means["low"]:.3f} → {means["high"]:.3f}</b> mm</div>
<table aria-label="{title}各组误差，单位为名义模型毫米"><thead>
<tr><th>样本</th><th>底座</th><th>20 轴</th><th>104 轴</th><th>误差变化</th>
<th class="bar">← 降低　0　升高 →</th></tr></thead><tbody>{body}</tbody></table>
</section>"""


def validation_page(root) -> str:
    """Return the complete UTF-8 page for validation.html without creating files."""
    report = json.loads((Path(root)/"holdout.json").read_bytes())
    summary = report["summary"]
    groups = _scores(summary, report["metrics"])
    peak = max(abs(r[4]) for rows in groups.values() for r in rows)
    limit = max(1, ceil(20 * peak)) / 20
    cards = "".join(_panel(f, summary[f], rows, limit) for f, rows in groups.items())
    first = summary["both"]
    return HEAD + f"""
<h1>鼻部形状验证 <small>20 轴与 104 轴</small></h1>
<p class="lead">同时遮住两侧鼻翼后，104 轴在 8 组预测中有 <b>{first["improved_pairs"]} 组改善</b>，
<strong>{first["worse_pairs"]} 组退步</strong>。每组都用相同姿态比较两个模型。</p>
<p>这 4 人的网格均未用于训练。每人的鼻形分别在 F1（女性）和 M1（男性）两个底座上测试。前三项从可见部分预测遮住的区域，左右按正面观察者的视角划分。
第四项衡量已知整个鼻部外表面时的拟合能力。</p>
<p class="key">误差越小越好。变化量为 104 轴减去 20 轴，条形图以零为中心，左右两端分别为 −{limit:.2f} 和 +{limit:.2f} mm。</p>
<div class="grid">{cards}</div>
<footer>
<h2>怎样读这些数值</h2>
<p>一条轴代表一个可调的形状参数。104 轴模型保留原有的 20 个参数，另加 84 个参数来调整整体鼻形、局部起伏和鼻孔边缘。</p>
<p>每个数值表示参考网格上的点到模型最近外表面的距离，按表面积加权计算均方根误差（RMS）。每项平均误差按八组等权计算。先计算变化量，再将数值保留三位小数。</p>
<p>数据来自 AST-Face 公开去纹理标准化网格。本页不含原始扫描或身份图片。单位为名义模型毫米（mm），所有网格统一按 100 倍换算，未经个人实测尺寸校准。</p>
<p>4 人的小样本仅反映本次鼻部外表面测试，无法据此推断其他人群、鼻孔内壁或最终画面质量。</p>
</footer></main></body></html>"""


HEAD = """<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE Human · 鼻部 V5 留出验证</title>
<style>
:root{--ink:#182f31;--soft:#506668;--line:#d2dcda;--jade:#046859;--rust:#a83519}
*{box-sizing:border-box}
body{margin:0;background:#f6f7f4;color:var(--ink);font:14px/1.55 system-ui,"Microsoft YaHei",sans-serif;font-variant-numeric:tabular-nums}
main{max-width:1390px;padding:0 clamp(12px,3vw,46px) 36px;margin:auto}
nav,header{display:flex;align-items:center;flex-wrap:wrap;gap:6px 16px}
nav{border-top:4px solid var(--ink);padding-top:9px;font-size:13px}
nav span{margin-right:auto;letter-spacing:.2em;font-size:11px;color:var(--jade);font-weight:670}
a{color:var(--soft);text-underline-offset:4px}
a:focus-visible{outline:3px solid #d98554;outline-offset:2px}
h1{margin:14px 0 4px;font-size:clamp(24px,2vw,32px)}
h2{font-size:17px;margin:0}small{font-size:16px;color:var(--soft);font-weight:500}
p{color:var(--soft);margin:4px 0;font-size:13px}.lead{font-size:16px;color:var(--ink)}
.key{margin:10px 0}.lead b,.down .diff{color:var(--jade)}strong,.up .diff{color:var(--rust)}
.grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px}
section{background:white;border:1px solid var(--line);border-radius:8px;overflow:hidden;break-inside:avoid}
header{justify-content:space-between;padding:10px 14px 0}section p{padding:0 14px}
header span{font-size:13px;color:var(--soft)}.mean{padding:1px 14px 8px;color:var(--soft)}
.mean b{font-weight:630;font-size:18px;color:var(--ink)}#all{border-top:3px solid #5074a1}
table{border-collapse:collapse;width:100%;font-size:13px;white-space:nowrap;text-align:right}
th,td{font-weight:500;padding:5px 9px}th:first-child{text-align:left;padding-left:14px}
thead{background:#eaeFEB}tbody tr:nth-child(odd){border-top:1px solid var(--line)}
tbody tr:hover{background:#f4f6f4}.up{background:#fff4ec}.diff{font-weight:630}
.bar{width:29%;text-align:center;font-size:12px}
.bar div{position:relative;background:#eef2f0;height:9px;border-radius:2px}
.bar div:after{content:"";position:absolute;left:50%;inset-block:-3px;width:1px;background:#829492}
.bar i{position:absolute;top:0;height:100%;background:var(--jade);right:50%}
.up i{background:var(--rust);left:50%;right:auto}
footer{border-top:1px solid var(--line);margin-top:19px;padding-top:12px}
@media(max-width:1100px){.grid{grid-template-columns:1fr}}
@media(max-width:570px){.bar{display:none}th,td{padding:5px 4px}th:first-child{padding-left:8px}
td:last-of-type,.diff{padding-right:8px}table{font-size:12px}nav span{width:100%}}
@media print{nav{display:none}.grid{grid-template-columns:repeat(2,minmax(0,1fr))}
.bar{display:none}main{padding:0}th,td{padding:3px}section{break-inside:avoid}}
</style></head><body><main>
<nav><span>AGE　/　HUMAN　　NOSE　05</span>
<a href="index.html">逐镜对照</a><a href="studies.html">精细鼻型</a></nav>"""
