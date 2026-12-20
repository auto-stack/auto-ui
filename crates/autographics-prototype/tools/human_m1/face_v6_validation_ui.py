"""Make validation.html for the offline AGE Face V6 review, without editing any inputs."""
from html import escape
import json
from math import isfinite
from pathlib import Path


KEYS = ("f1", "m1", "a", "b", "c")
BANDS = {"midface":"鼻底至上唇", "nose":"鼻尖至鼻底", "philtrum":"人中区",
         "upper_lip":"上唇区", "total":"完整侧影", "lip_line":"正面中央唇线"}
REGIONS = {"all":"五区合计", "alar_base":"鼻翼根部", "fold":"鼻唇沟", "philtrum":"人中",
           "upper_lip":"上唇", "cheek":"面颊"}
EXTERNAL = {"hidden":"双侧留出区", "fold_band":"其中靠鼻唇沟", "cheek_band":"其中靠面颊",
            "observed":"参与拟合区"}


def num(x, places=3):
    if x is None:
        return "—"
    if type(x) not in (int,float) or not isfinite(x):
        raise ValueError("Invalid V6 measurement")
    return f"{x:.{places}f}"


def delta(a,b,places=3):
    d = b-a
    if d==0:
        return '<span class="flat">持平</span>'
    up = d>0
    label = "退步 +" if up else "改善 −"
    value = num(abs(d),places)
    if not float(value):
        value = "&lt;"+num(10.**-places,places)
    return f'<span class="{"up" if up else "down"}">{label}{value}</span>'


def table(title, columns, rows):
    head = "".join(f'<th scope="col">{label}</th>' for label in columns)
    body = []
    for row in rows:
        if len(row)!=len(columns):
            raise ValueError(f"Incomplete table: {title}")
        cells = "".join(f"<td>{v}</td>" for v in row[1:])
        body.append(f'<tr><th scope="row">{row[0]}</th>{cells}</tr>')
    return (f'<div class="scroll" tabindex="0" role="region" aria-label="{escape(title)}">'
            f'<table><caption>{escape(title)}</caption><thead><tr>{head}</tr></thead>'
            f'<tbody>{"".join(body)}</tbody></table></div>')


def details(label, body):
    return f"<details><summary>{label}</summary>{body}</details>"


def link(key,view):
    page = "index" if key in ("f1","m1") else "studies"
    return f'<a href="{page}.html#{key}/{view}">{key.upper()} ↗</a>'


def missing(row):
    sources = {"reference":"原图","before":"V5","after":"V6"}
    reasons = {"no_stable_pair":"鼻孔标尺不稳","ambiguous_pairs":"鼻孔标尺有歧义",
               "lip_line_missing_or_ambiguous":"唇线不全或有歧义","unstable_front":"唇线不稳",
               "incomplete_profile":"侧影不完整","unstable_profile":"侧影不稳"}
    return "、".join(label+reasons.get(row[s]["reason"],"缺少稳定轮廓")
                    for s,label in sources.items() if not row[s]["ok"])


def image_table(data,view,metrics,title):
    rows = []
    for key in KEYS:
        row = data["cases"][key][view]
        for name in metrics:
            label = link(key,view)+("　"+BANDS[name] if len(metrics)>1 else "")
            if not row["ok"]:
                rows.append((label,"—","—","仅目视","—",missing(row)))
                break
            err = row["errors"][name]
            a,b = err["before"],err["after"]
            lo,hi = err["delta_range_pp"]
            sign = "方向不定" if lo<=0<=hi and lo!=hi else "持平" if lo==hi==0 else "方向一致"
            rows.append((label,num(a,2),num(b,2),delta(a,b,2),f"{lo:+.2f} 至 {hi:+.2f}",sign))
    return table(title,("样本","V5","V6","误差变化","扰动后变化范围","判断"),rows)


def curves(data):
    y = data["protocol"]["profile_heights"]
    cards = []
    for key in KEYS:
        row = data["cases"][key]["profile"]
        if not row["ok"]:
            continue
        strokes = []
        for s in ("reference","before","after"):
            x = row[s]["curve"]
            if len(x)!=len(y):
                raise ValueError(f"{key}: malformed profile")
            points = " ".join(f"{num(12+94*u,2)},{num(9+94*v,2)}" for u,v in zip(x,y))
            strokes.append(f'<polyline class="{s}" points="{points}"/>')
        cards.append(f"""<figure><figcaption>{link(key,"profile")}</figcaption>
        <svg viewBox="0 0 202 196" role="img" aria-label="{key.upper()} 鼻尖至上唇侧影">
        <rect x="0" y="103" width="202" height="82.25" fill="#e6f2ee"/>
        <path d="M0 103H202 M0 150H202" stroke="#bbcfc9" stroke-dasharray="3 3"/>
        <text x="8" y="98">1 R</text><text x="8" y="145">1.5 R</text>
        {"".join(strokes)}</svg></figure>""")
    return '<div class="profiles">'+"".join(cards)+'</div>'


def images(data):
    cards = []
    for view,metric in (("profile","midface"),("front","lip_line")):
        group = data["summary"][view]
        e = group["errors"][metric]
        a,b = e["before"],e["after"]
        change = delta(a,b,2) if group["count"] else "仅目视"
        cards.append(f"""<div>{BANDS[metric]} · {group["count"]} / 5 组可测
        <strong>{num(a,2)} → {num(b,2)}</strong>{change}</div>""")
    return f"""<section id="image"><h2>01　实机与原 AI 参考的差距</h2>
    <p>同一组参考图用于调整参数和复测。表中是投影曲线平均绝对误差，单位为各自标尺的百分点。数值越小越接近原图，两种标尺分开计算。</p>
    <div class="cards">{"".join(cards)}</div>
    <h3>侧面轮廓　<span class="legend"><i>原 AI 图</i><i>V5</i><i>V6</i></span></h3>
    <p>以鼻尖为起点，鼻尖至鼻底的垂直距离为 1 R。浅绿色区域从鼻底延伸到 1.875 R，虚线划分固定采样高度。人中和上唇为近似分区，曲线表示可见侧影。</p>
    {curves(data)}
    {image_table(data,"profile",["midface"],"鼻底至上唇 · 1 至 1.875 R")}
    {details("展开鼻尖、人中、上唇及完整侧影",image_table(data,"profile",["nose","philtrum","upper_lip","total"],"分区误差 · 以鼻尖至鼻底垂距归一化"))}
    {image_table(data,"front",["lip_line"],"正面中央唇线 · 以两侧鼻孔暗区中心距归一化")}
    <p>正面只测中央 9 点的唇缝高度，嘴角和人中深度仅供目视。任一版本或参考图缺少稳定曲线，整组不计入该视图均值。</p>
    <p>变化量为 V6 误差减去 V5 误差。对原图与实机各试 3 种测量设置，两版实机始终共用同一设置。范围跨过零时，换一种设置可能改变判断。该范围只反映测量敏感性。</p></section>"""


def statistics(data):
    stats,pop = data["statistical"],data["population"]
    protocol = stats["protocol"]
    train,test = len(protocol["train"]),len(protocol["test"])
    if train!=pop["train_count"] or stats["basis_sha256"]!=pop["sha256"]:
        raise ValueError("Mismatched population and test results")
    tables = []
    for task,title in (("neutral","中性形状"),("expression","嘴角上提时的位移")):
        rows = []
        for name,label in REGIONS.items():
            r = stats["results"][task][name]
            a,b = r["mean_model"],r["linked"]
            worse = sum(x<y for x,y in zip(r["before"],r["after"]))
            rows.append((label,num(a),num(b),delta(a,b),r["improved"],worse))
        tables.append(table(title,("区域","均值模型","联动预测","误差变化","改善人数","退步人数"),rows))
    labels = {"mouth_alar":"嘴宽","philtrum_alar":"鼻底至上唇距离","cupid_alar":"两侧唇峰间距"}
    ratios = table("训练样本比例 · 各项除以鼻翼宽",("指标","第 10 百分位","中位数","第 90 百分位"),
                   [(label,*map(num,pop["ratios"][name])) for name,label in labels.items()])
    moves = table("表情位移 · 各区平均位移幅度的中位数",("区域","名义模型毫米"),
                  [(REGIONS[k],num(v)) for k,v in pop["motion_amplitude"].items()])
    return f"""<section id="stats"><h2>02　未参与训练的人脸能否预测</h2>
    <p>AST-Face 提供去纹理标准化网格。用 {train} 人的中性与嘴角上提表情（AU0 / AU12）训练，另留 {test} 人测试。
    对齐额部后，利用鼻尖、鼻翼、嘴角、眼角和下唇的 {len(protocol["drivers"])} 个已知点预测五个区域，并与直接套用训练均值比较。</p>
    <p>每人先算对应顶点的面积加权均方根误差（RMS），再对受测者取平均。单位为名义模型毫米。表情测试已知驱动点的实际位移，只检验其余部位的联动预测。</p>
    <div class="pair">{"".join(tables)}</div>
    {details("查看训练样本比例和表情幅度",'<div class="pair">'+ratios+moves+'</div>')}</section>"""


def external(data):
    labels = {"thunk3d":"Thunk3D · 手持扫描表面","hutubs":"HUTUBS · 声学头部网格"}
    groups = []
    for name,group in data["groups"].items():
        rows = []
        for region,label in EXTERNAL.items():
            r = group["summary"][region]
            vals = r["mean_area_rms_mm"]
            a,b,c = (vals[k] for k in ("v5","v6_zero","v6_fit"))
            rows.append((label,num(a),num(b),num(c),delta(a,c),r["improved"],r["worse"]))
        pairs = []
        for sample,item in group["cases"].items():
            for key,record in item["recipients"].items():
                a,b,c = (record[k]["hidden"]["area_rms_mm"] for k in ("v5","v6_zero","v6_fit"))
                pairs.append((escape(sample),escape(key.upper()),num(a),num(b),num(c),delta(a,c)))
        title = labels.get(name,name)+f"　{len(group['cases'])} 份网格 × 2 个底座"
        groups.append(table(title,("区域","V5 中性","V6 零参数","V6 拟合","相对 V5","改善组数","退步组数"),rows))
        groups.append(details("逐组核对双侧留出区",table("双侧留出区 · 各网格与底座",
                                ("样本","底座","V5 中性","V6 零参数","V6 拟合","相对 V5"),pairs)))
    return f"""<section id="scan"><h2>03　外部网格的双侧留出检查</h2>
    <p>先遮住两侧鼻唇沟至面颊的区域，只用其余位置确定姿态并调整 V6。三组模型共用姿态，在同一块留出区比较到最近表面的面积加权 RMS，单位为名义模型毫米。</p>
    <p class="notice">V5 使用原始中性形状，未针对这些样本重新拟合。这里检验 V6 根据可见区域推测缺失部位的能力，无法据此对两个版本做公平排名。</p>
    {"".join(groups)}
    <p>两类网格的密度和处理方式不同，分别汇总。每份网格分别与 F1、M1 比较，组数会多于样本数。
    样本与底座身份不同，模型尺度也未经个人实测校准，结果不能代表扫描仪精度或人体测量精度。</p></section>"""


def nasal(report):
    rows = []
    for key in KEYS:
        obj = report["people" if key in ("f1","m1") else "studies"][key]
        old,new = (obj["averages"][v] for v in ("before","after"))
        rows.append((link(key,"base"),str(len(obj["measured_views"])),num(old["curve"]),
                     num(new["curve"]),delta(old["curve"],new["curve"]),
                     num(old["ratio"]),num(new["ratio"])))
    return ('<section><h3>鼻部局部轮廓是否保留</h3>'
            '<p>沿用 V5 鼻部标尺，对照正面、侧面、仰视 30° 和仰视 65°。B、C 的正面无法稳定量测。'
            '每组按可测镜头等权平均。上表衡量鼻底到上唇，这里只看鼻部，两个结果可能方向相反。</p>'+
            table("鼻部局部差值 · 标尺百分点",("样本","角度数","V5 轮廓","V6 轮廓","轮廓变化","V5 比例","V6 比例"),rows)+
            '<p>鼻翼受上唇和面颊牵动，鼻唇凹点的定位也会改变。请点样本编号检查鼻底，左右斜视保留目视对照。</p></section>')


def geometry(shape):
    buckets = {}
    for key in KEYS:
        for row in shape[key]["summary"]:
            label = (row["label"],row.get("unit") or "")
            values = buckets.setdefault(label,{})
            v = row.get("value")
            values[key] = str(v) if type(v) is int else num(v,4)
    rows = [(escape(label),escape(unit) or "—",*(vals.get(k,"—") for k in KEYS))
            for (label,unit),vals in buckets.items()]
    for label,field in (("V6 五姿态最大相交数","crossings"),("V6 法线翻转最大数","normal_turn_gt90")):
        rows.append((label,"对" if field=="crossings" else "面",*(
            str(max(s[field] for s in shape[k]["after"]["samples"].values())) for k in KEYS)))
    return '<section id="geometry"><h2>04　成品网格检查</h2>'+table(
        "基于导出 GLB 的局部几何",("检查项","单位",*(k.upper() for k in KEYS)),rows)+(
        "<p>检查中性、半张口、全张口、半表情与全表情的连接皮肤。不含牙齿和舌头插件、共面接触或全部动画中间帧。"
        "法线翻转统计相对本版中性姿态偏转超过 90° 的三角面。上移取模型正 X 侧驱动区域的加权均值。</p></section>")


def validation_page(root) -> str:
    def load(name):
        return json.loads((root/name).read_bytes())
    report = load("validation.json")
    return "".join((HEAD,images(load("midface.json")),nasal(load("report.json")),statistics(report),external(report["external"]),
                    geometry(load("shape.json")),FOOT))


HEAD = """<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE Human · 面部 V6 独立验证</title>
<style>
:root{--ink:#182f31;--soft:#506668;--line:#d2dcda;--jade:#046859;--rust:#a83519}
*{box-sizing:border-box}body{margin:0;color:var(--ink);background:#f6f7f4;font:14px/1.6 system-ui,"Microsoft YaHei",sans-serif;font-variant-numeric:tabular-nums}
main{max-width:1430px;margin:auto;padding:0 clamp(12px,3vw,48px) 40px}
h1,h2,h3,p{margin:0}h1{font-size:clamp(25px,2vw,36px);margin-bottom:8px}
h2{font-size:clamp(18px,1.6vw,23px);margin:0 0 6px}h3{font-size:16px;margin:16px 0 8px}
p{color:var(--soft);margin:6px 0;max-width:85em}
nav,footer{display:flex;flex-wrap:wrap;gap:6px 18px;align-items:center;font-size:13px}
a{color:var(--jade);text-underline-offset:4px}a:focus-visible,summary:focus-visible,.scroll:focus-visible{outline:3px solid #d98554;outline-offset:2px}
.top{border-top:4px solid var(--ink);padding:10px 0 18px}.top span{margin-right:auto;color:var(--jade);letter-spacing:.2em;font-size:11px;font-weight:670}
section,footer{border-top:1px solid var(--line);margin-top:22px;padding-top:16px;scroll-margin:8px}
.cards,.pair,.profiles{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:12px}
.cards{margin:14px 0}.cards div{background:white;border-left:3px solid #8fb1a6;padding:11px 16px;color:var(--soft)}
.cards strong{display:inline-block;color:var(--ink);font-size:21px;margin:0 16px}
.down{color:var(--jade)}.up{color:var(--rust)}.flat{color:var(--soft)}.down,.up{font-weight:630}
.profiles{grid-template-columns:repeat(5,minmax(0,1fr));margin-top:12px}
figure{margin:0;background:white;border:1px solid var(--line);border-radius:7px;overflow:hidden}
figcaption{padding:5px 10px;font-weight:650}svg{display:block;width:100%;max-height:215px}
text{font-size:11px;fill:var(--soft)}polyline{fill:none;stroke-width:2;stroke-linejoin:round}
.reference{stroke:#233a3b;stroke-dasharray:4 3}.before{stroke:#b06126}.after{stroke:#087c73}
.legend{display:inline-flex;flex-wrap:wrap;gap:16px}.legend i{font:500 13px system-ui}
.legend i:before{content:"";display:inline-block;width:25px;margin:0 5px 4px 0;border-top:2px dashed #233a3b}
.legend i:nth-child(2):before{border-top:2px solid #b06126}.legend i:last-child:before{border-top:2px solid #087c73}
.scroll{overflow-x:auto;max-width:100%;margin:14px 0;border:1px solid var(--line);border-radius:7px;background:white}
table{width:100%;border-collapse:separate;border-spacing:0;text-align:right;white-space:nowrap;font-size:13px}
caption{text-align:left;font-size:14px;font-weight:620;padding:8px 12px;white-space:normal}
th,td{padding:7px 11px;border-top:1px solid var(--line);font-weight:480}
thead th{background:#e9efeb;font-weight:610}th:first-child{text-align:left;position:sticky;left:0;z-index:1}
tbody th{background:#fff}tbody tr:hover :is(th,td){background:#f2f8f4}
details{margin:10px 0}summary{cursor:pointer;color:var(--jade);font-weight:570;padding:4px 0}
.notice{background:#fff0dc;color:#853c13;padding:10px 14px;border-left:3px solid #c4783e}
@media(max-width:1100px){.pair{grid-template-columns:1fr;gap:0}.cards strong{display:block;margin:0}.profiles{gap:7px}}
@media(max-width:740px){.profiles{grid-template-columns:repeat(2,minmax(0,1fr))}.top span{width:100%}
.cards{gap:6px}.cards div{padding:8px;font-size:12px}.cards strong{font-size:16px}
th,td{padding:6px 8px;font-size:12px}nav,footer{gap:6px 12px}}
@media print{nav,footer{display:none}.scroll,figure{break-inside:avoid}.scroll{overflow:visible}th:first-child{position:static}}
</style></head><body><main id="top">
<nav class="top"><span>AGE　/　HUMAN　　FACE　06</span><a href="index.html">逐镜对照</a>
<a href="studies.html">精细鼻型</a><a href="motion.html">面部动作</a></nav>
<h1>鼻唇与面颊验证</h1>
<nav><a href="#image">实机轮廓</a><a href="#stats">统计留出</a><a href="#scan">外部扫描</a><a href="#geometry">网格检查</a></nav>"""

FOOT = """<footer><a href="#top">返回顶部 ↑</a><a href="midface.json" download>轮廓测量 ↓</a>
<a href="validation.json" download>统计与外部验证 ↓</a><a href="shape.json" download>网格数据 ↓</a>
<a href="CREDITS.md">来源与署名</a></footer></main></body></html>"""
