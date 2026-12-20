"""Present measured data only. Source photographs remain outside the archive."""
from html import escape
from face_v6_validation_ui import num,table,details,images
from face_v7_validation_ui import header,nasal,summaries
from face_v8_review import upgrade,links,read


def start(title,nav):
    return links(upgrade(header(title,nav)))


def finish(name,label):
    return f'<footer><a href="#top">返回顶部 ↑</a><a href="{name}">{label} ↗</a><a href="CREDITS.md">来源与署名</a></footer></main></body></html>'


def validation_page(root):
    report=read(root/"report.json")
    obj=read(root/"shape.json")
    contact=read(root/"contacts.json")
    lights=read(root/"lights"/"lighting.json")
    rows=[]
    for k,x in obj.items():
        m=x["topology"]
        rows.append([k.upper(),x["original_rows"],x["full_rows"],m["source_faces"],
                     m["source_faces"]+x["extra_faces"],m["edges"],x["new"]["nonmanifold"],
                     num(x["new_bytes"]/1048576.,2)])
    debug=[]
    for key,entry in lights["metrics"].items():
        for v,r in entry.items():
            debug.append((key.upper(),dict(left="左侧光",right="右侧光",grazing="掠射光")[v],
                          *(num(r["regions"][i]["mae"]) for i in ("forehead","socket","cheek","bridge","upper_lip"))))
    body=[start("V8 面部与动作验证",'<nav><a href="#mesh">拓扑</a><a href="#contact">接触</a><a href="#skin">光学层</a><a href="#image">唇线</a><a href="#nose">鼻部</a></nav>'),
          '<section id="mesh"><h2>01　精细网格与闭眼</h2><p>沿原 V7 面部逐边细分，眼睑、唇缘使用更小的边长阈值。另加睫毛及泪线。每个模型保留原有三项动作并新增独立闭眼通道。</p>',
          table("同角色前后对照",("样本","V7 行","V8 行","V7 面","V8 面","细分边","非流形边","V8 MiB"),rows),
          summaries(obj,"眼睑开口以模型坐标中央采样。面数包含附件。"),
          '<p>原皮肤焊接后的边界、欧拉示性数和绕序检查与基线一致。<a href="whole.html#f1/blink">查看闭眼实拍</a></p></section>',
          '<section id="contact"><h2>02　接触与转向</h2>',summaries(contact["cases"],"每种姿态独立检查，显示最大值"),
          *(f"<p>{escape(note)}</p>" for note in contact["notes"]),
          '<p><a href="contacts.json">查看完整逐姿态记录</a></p></section>',
          '<section id="skin"><h2>03　光学层是否参与成像</h2><p>固定 V8 几何、顶点色和镜头，仅切换光学贴图。按固定图窗测 RGB 平均绝对变化。该值衡量响应幅度，缺少目标灯向的实拍真值。</p>',
          table("材质消融 · 像素范围 0 至 255",("成人","光向","额头","眼周","颊部","鼻梁","上唇"),debug),
          '<p><a href="lights.html">拖动查看 V7 和 V8 的三向光照</a></p></section>',
          upgrade(images(read(root/"midface.json"))).replace("01　","04　"),
          upgrade(nasal(report)).replace("02　","05　"),finish("report.json","全部实机记录")]
    return "".join(body)


def calibration_page(root):
    s=read(root/"calibration.json")
    zones=dict(eye="眼周",cheek="面颊",nose="鼻部",mouth="口周",chin="下巴",forehead="额部")
    rows=[]
    for pose,c in s["cases"].items():
        for cam,q in c["test"].items():
            warning=q["camera_status"]!="ok"
            status='<span class="up">标定异常</span>' if warning else "合格"
            rows.append((pose,c["reference"],cam,status,num(q["contour_abs_px"]["median"],2),
                         *(num(q["scan_zncc"][i]["median"]) for i in zones)))
    means=[]
    for i,title in zones.items():
        d=s["summary"][i]
        means.append((title,*(num(d["mae_mm"][x]) for x in ("v7","v8")),
                      *(num(d[g]["projected_gap_px"][x],2) for g in ("all","qualified") for x in ("v7","v8"))))
    per=[]
    for pose,c in s["cases"].items():
        for k,case in c["models"].items():
            per.append((pose,k.upper(),*(" → ".join(num(case["regions"][i]["abs_depth_mm"][stage]["mean"],2)
                                              for stage in ("v7","v8")) for i in zones)))
    return "".join([start("实拍、标定与三维面扫",'<nav><a href="#photo">同次拍摄</a><a href="#transfer">成品偏移</a></nav>'),
        '<section id="photo"><h2>01　两组真实中性表情</h2><p>HSRD-100 的同一采集编号绑定相机、原照和扫描几何。每组固定一个锚点机位，把扫描投向保留相机。两个身份以前均用过，厂商重建时也可能采用全部相机。</p>',
        table("扫描重投影的头部轮廓绝对差中位数及六区灰度相关性",("采集","锚点","保留相机","状态","轮廓 px",*zones.values()),rows),
        '<p>灰度相关性采用零均值归一化互相关，越接近 1 表示两个实拍图窗越相似。081 的 A11 轮廓偏移超过 500 像素。保留它的原值，在下表单列合格机位。</p></section>',
        '<section id="transfer"><h2>02　五个成品与异人扫描</h2><p>这里比较不同人的形状。对 V7 做一次无缩放刚体配准，V8 共用相同姿态。按额部、眼周等六区统计正向深度之差，以及相同射线上两处几何交点的投影距离。该距离不代表照片人工标志点误差。</p>',
        table("平均绝对深度差与几何投影差 · 5 个角色 × 2 个扫描",("区域","V7 mm","V8 mm","全部 V7 px","全部 V8 px","合格 V7 px","合格 V8 px"),means),
        details("展开十个配对的深度差",table("区域平均绝对差 V7 → V8 · 模型毫米",("实扫","头模",*zones.values()),per)),
        '<p>全量有 35 个角色机位配对，合格组有 30 个。两名实拍对象与合成角色的脸型、口型不同。此项不能证明身份还原或材质真实度。</p></section>',
        '<section><h2>材料出处</h2><p>Digital Reality Lab 的 <a href="https://huggingface.co/datasets/digitalrealitylab/HSRD-100">HSRD-100</a>，<a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>。局部坐标变换、重采样与评估由 AGE 工具完成。包内保留数值，原始照片及扫描单独保管。</p></section>',
        finish("calibration.json","标定数据")])
