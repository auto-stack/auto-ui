"""Offline region checks and synchronized V6/V7 directional lighting review."""
from html import escape
import json

from face_v6_validation_ui import HEAD,FOOT,KEYS,delta,details,images,link,num,table
from face_v7_review import LIGHTS,PEOPLE


def header(title,navigation,styles=""):
    common = HEAD.split("<h1>")[0]
    common = common.replace("面部 V6 独立验证",title).replace("FACE　06","FACE　07")
    common = common.replace("</style>",styles+"</style>")
    target = ('<a href="validation.html">分区验证</a>' if "光" in title
              else '<a href="lights.html">三向光照</a>')
    return common.replace("</nav>",target+"</nav>")+f"<h1>{title}</h1>"+navigation


def nasal(report):
    rows,details_rows = [],[]
    names = dict(front="正视",profile="侧面",low="仰视 30°",base="仰视 65°")
    for key in KEYS:
        obj = report["people" if key in PEOPLE else "studies"][key]
        old,new = (obj["averages"][p] for p in ("before","after"))
        def change(metric):
            a,b = old[metric],new[metric]
            return num(a),num(b),delta(a,b) if a is not None and b is not None else "仅目视"
        rows.append((link(key,"base"),len(obj["measured_views"]),*change("curve"),*change("ratio")))
        for view,label in names.items():
            prefix = (link(key,view),label)
            if view in obj["measured_views"]:
                old,new = (obj["errors"][p][view] for p in ("before","after"))
                details_rows.append((*prefix,*change("curve"),*change("ratio")))
            else:
                details_rows.append((*prefix,"—","—","仅目视","—","—","仅目视"))
    fields = ("V6 轮廓","V7 轮廓","轮廓变化","V6 比例","V7 比例","比例变化")
    return ('<section id="nose"><h2>02　鼻部是否保留</h2>'
            '<p>比较两版相对于原 AI 图的鼻部投影误差。按同一组可测角度等权平均，数值越小越接近原图。'
            '主动调整嘴唇、鼻翼和材质都会影响暗区边界或标尺位置。两侧斜视仅供目视。</p>'+
            table("鼻部局部对照 · 标尺百分点",("样本","角度数",*fields),rows)+
            details("逐角度核对改善与退步",table("各角度 · 标尺百分点",("样本","角度",*fields),details_rows))+
            '<p>点击编号打开对应视图。遇到标尺不稳，保留图片并在逐镜对照页说明原因。</p></section>')


def summaries(cases,title):
    buckets = {}
    for key in KEYS:
        for row in cases[key]["summary"]:
            label = (row["label"],row.get("unit") or "")
            values = buckets.setdefault(label,{})
            if key in values:
                raise ValueError(f"{key}: duplicate V7 summary label {label}")
            value = row.get("value")
            values[key] = str(value) if type(value) is int else num(value,4)
    rows = [(escape(label),escape(unit) or "—",*(vals.get(k,"—") for k in KEYS))
            for (label,unit),vals in buckets.items()]
    return table(title,("测量项","单位",*(k.upper() for k in KEYS)),rows)


def validation_page(root):
    def read(name):
        return json.loads((root/name).read_bytes())
    data = read("validation.json")
    shape = read("shape.json")
    report = read("report.json")
    desc = escape(data.get("description") or "")
    nav = ('<nav><a href="#image">原图与实机</a><a href="#nose">鼻部</a>'
           '<a href="#regions">分区测量</a><a href="#geometry">网格检查</a></nav>')
    # V7 uses the same reference rulers, samples and perturbation protocol.
    profiles = images(read("midface.json")).replace("V6","V7").replace("V5","V6")
    eyes = []
    for key in KEYS:
        row = report["validation"]["people" if key in PEOPLE else "studies"][key]["protected_max"]
        eye,collar = row["gaze"],row["collar"]
        eyes.append((key.upper(),eye["before_rows"],num(eye["position_mm"],6),
                     num(eye["action_mm"],6),num(collar["position_mm"],6),num(collar["action_mm"],6)))
    protected = table("受保护的网格行 · 最大偏移，单位毫米",
                      ("样本","视线驱动行数","眼球位置","眼球动作","领口位置","领口动作"),eyes)
    return "".join((header("V7 面部形变与局部误差",nav),profiles,nasal(report),
        '<section id="regions"><h2>03　分区测量</h2>',
        f"<p>{desc}</p>" if desc else "",
        summaries(data["cases"],"按角色和鼻型列出各区记录"),
        '<p>三种鼻型共用两套底座。A 采用 F1，B 和 C 采用 M1。'
        '扫描和动作数据与上方 AI 图像的二维误差分开读取。模型长度未按真人身份逐一校准。</p></section>',
        '<section id="geometry"><h2>04　成品网格与动作</h2>',
        summaries(shape,"按导出模型的原记录单位列出"),
        '<p>口内检查覆盖 11 个姿态，统计口周皮肤、口腔内壁、牙齿与舌头之间的非共面相交三角对数。'
        '局部面部皮肤另测七个姿态。眼裂取两眼中央的平均高度。</p>',
        protected,
        '<p>眼球保护范围按视线形变目标中有位移的顶点确定。眼睑可随表情形变。'
        '局部抽样不能排除所有动作组合下的接触问题。'
        '<a href="motion.html#both/all">查看双人动作</a>　<a href="lights.html">查看换光</a></p></section>',
        FOOT.replace("统计与外部验证","分区测量")))


LIGHT_STYLE = """
#tools{position:sticky;top:0;z-index:3;display:flex;align-items:center;gap:10px;flex-wrap:wrap;
 padding:12px 0;background:#f6f7f4;border-bottom:1px solid var(--line)}
#tools button{border:1px solid var(--line);border-radius:5px;background:white;color:var(--ink);
 font:inherit;padding:5px 12px;cursor:pointer}
#tools button[aria-pressed=true]{color:white;background:var(--ink)}
#split{flex:1;min-width:125px;accent-color:var(--jade);cursor:ew-resize}
#readout{min-width:4ch;text-align:right}
.lamps{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:12px}
.lamp{scroll-margin-top:85px;margin-top:15px;padding-top:6px;border-top:0}.lamp h2{font-size:17px}
.wipe{position:relative;aspect-ratio:4/3;touch-action:pan-y;cursor:ew-resize;user-select:none}
.wipe img{display:block;width:100%;height:100%;position:absolute;inset:0;pointer-events:none}
.wipe img.old{clip-path:inset(0 calc(100% - var(--split,50%)) 0 0)}
.wipe:after{content:"";position:absolute;top:0;bottom:0;left:var(--split,50%);width:1px;
 background:white;box-shadow:0 0 3px #26333d;visibility:var(--divider,visible)}
.wipe span{position:absolute;bottom:9px;padding:2px 7px;border-radius:3px;font:600 12px system-ui;
 background:#162d35ce;color:white;pointer-events:none}
.wipe span:first-of-type{left:10px;display:var(--old,block)}.wipe span:last-of-type{right:10px;display:var(--new,block)}
.lamps figcaption{display:flex;gap:13px;font-size:13px}.lamps b{margin-right:auto}
@media(max-width:850px){.lamps{grid-template-columns:1fr}#tools{gap:7px}#tools button{padding:5px 10px}
 .lamp{scroll-margin-top:106px}.lamps figcaption{gap:8px}}
"""


LIGHT_SCRIPT = """<script>
const slider=document.querySelector('#split'), out=document.querySelector('#readout'),
      style=document.documentElement.style, buttons=document.querySelectorAll('[data-position]');
function choose(n){
  n=Math.max(0,Math.min(100,Math.round(n)));
  slider.value=n;
  style.setProperty('--split',n+'%');
  style.setProperty('--divider',n===0||n===100?'hidden':'visible');
  style.setProperty('--old',n>=12?'block':'none');
  style.setProperty('--new',n<=88?'block':'none');
  out.value=n+'%';
  slider.setAttribute('aria-valuetext','V6 占 '+n+'%，V7 占 '+(100-n)+'%');
  for(const b of buttons)b.setAttribute('aria-pressed',String(n===Number(b.dataset.position)));
}
for(const button of buttons)button.onclick=()=>choose(Number(button.dataset.position));
slider.addEventListener('input',()=>choose(Number(slider.value)));
for(const frame of document.querySelectorAll('.wipe')){
  function pick(e){
    const rect=frame.getBoundingClientRect();
    choose(100*(e.clientX-rect.left)/rect.width);
  }
  frame.onpointerdown=e=>{if(e.button===0){frame.setPointerCapture(e.pointerId);pick(e)}};
  frame.onpointermove=e=>{if(frame.hasPointerCapture(e.pointerId))pick(e)};
}
choose(50);
</script>"""


def lights_page():
    nav = '<nav>'+''.join(f'<a href="#{name}">{label}</a>' for name,label in LIGHTS.items())+'</nav>'
    body = [header("三向光照下的皮肤细节",nav,LIGHT_STYLE),
            '<p>每组使用同一角色与灯向。拖动任一画面的分隔线，可同步查看六处相同位置的变化。'
            '左侧为 V6，右侧为 V7。可查看原图检查鼻翼、脸颊高光及眼睑和唇缘。</p>',
            '<div id="tools"><button data-position="100">只看 V6</button><button data-position="50">对半</button>'
            '<button data-position="0">只看 V7</button><input aria-label="V6 显示比例" id="split" '
            'type="range" min="0" max="100" value="50"><output for="split" id="readout">50%</output></div>']
    for lamp,label in LIGHTS.items():
        body.append(f'<section class="lamp" id="{lamp}"><h2>{label}</h2><div class="lamps">')
        for key in PEOPLE:
            before,after = [f"lights/{lamp}/{p}_{key}.png" for p in ("before","after")]
            name = key.upper()
            body.append(f"""<figure><figcaption><b>{name}</b><a href="{before}">V6 原图 ↗</a>
            <a href="{after}">V7 原图 ↗</a></figcaption><div class="wipe">
            <img src="{after}" alt="{name} {label} V7"><img class="old" src="{before}" alt="{name} {label} V6">
            <span>V6</span><span>V7</span></div></figure>""")
        body.append('</div></section>')
    body.append('<footer><a href="#top">返回顶部 ↑</a><a href="lights/lighting.json">换光记录</a>'
                '换光共 12 张实机图，按散列独立核对。未提供相同灯向的 AI 对照图。</footer>')
    return "".join(body)+LIGHT_SCRIPT+"</main></body></html>"
