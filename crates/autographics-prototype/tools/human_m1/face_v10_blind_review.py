"""Offline review of preregistered scores and fixed-camera AGE captures."""
from argparse import ArgumentParser
import json
from face_v10_blind import verify_lock
from face_v10_blind_data import LAB,protocol
from face_v10_blind_confirm import freeze
from mv_measure import read_json,digest
from verify import require


PAGE="""<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE · V10 新身份与表情</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#f5f7f5;color:#143137;font:15px/1.55 "Segoe UI","Microsoft YaHei",sans-serif;font-variant-numeric:tabular-nums}
main{margin:auto;padding:0 3.2% 35px;max-width:1650px}header,.row,nav,.bar,figcaption,footer{display:flex;align-items:center;flex-wrap:wrap;gap:10px}
header,footer,.row,figcaption{justify-content:space-between}header{padding:13px 0;border-bottom:1px solid #bfcfca}
header strong{letter-spacing:2px}.tag{color:#067061;margin-left:17px;font-size:12px;letter-spacing:2px}h1{font-size:26px;margin:15px 0 10px}h2{font-size:18px;margin:0 0 8px}a{color:#006858;text-decoration:none}a:hover{text-decoration:underline}
button{padding:5px 12px;border:1px solid #bfcecb;border-radius:5px;background:none;cursor:pointer;color:#183b42;font:inherit}
button[aria-pressed=true]{background:#006958;color:#fff;border-color:#006958}button:hover{border-color:#006958}
.bar{background:#e5ede9;border-radius:6px;padding:6px 9px;margin:9px 0 12px;justify-content:space-between}.bar button{border-color:transparent}.bar nav,nav#people{gap:4px}.bar,nav,footer{font-size:14px}
#panels{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}
figure{padding:0;margin:0;background:#26363a;color:white;border-radius:6px;overflow:hidden}figure:last-child{background:#0d5e54}
figcaption{font-size:14px;padding:7px 12px}figcaption a{font-size:13px;color:#f2f4f3}
.frame{overflow:hidden;cursor:zoom-in}img{display:block;width:100%;transform-origin:var(--center,50% 50%)}
.zoom img{transform:scale(2)}.zoom .frame{cursor:zoom-out}
#caption{color:#476167;margin:11px 0 17px;font-size:14px}#summary{padding:15px 0 10px;border-top:1px solid #c8d3cf;display:grid;grid-template-columns:1fr 1fr;gap:26px}
table{width:100%;border-collapse:collapse;text-align:right;font-size:14px}td,th{border-bottom:1px solid #d8e1de;padding:6px 9px}th{background:#e4ece8;font-size:13px}td:first-child,th:first-child{text-align:left}
tr:last-child{font-weight:650}.ok{color:#006958}.bad{color:#a03722}
p,li{font-size:14px;line-height:1.7}p{margin:9px 0}.soft{color:#416268}
footer{border-top:1px solid #c8d3cf;padding-top:13px;color:#526770}details{padding:12px 0}summary{font-weight:600;cursor:pointer}
@media(max-width:900px){#summary{grid-template-columns:1fr}#panels{gap:5px}button{padding:5px 8px;font-size:13px}figcaption{padding:5px;font-size:12px}figcaption a{font-size:12px}}
@media(max-width:620px){#panels{grid-template-columns:1fr}.row{gap:3px}h1{font-size:21px}td,th{font-size:12px;padding:6px 3px}nav,.bar,footer{font-size:13px}#summary{gap:10px}}
</style>
<main>
<header><div><strong>AGE HUMAN</strong><span class="tag">FACE / 10</span></div><nav>
<a href="report.json">首轮数据 ↗</a><a href="explore.json">回看数据 ↗</a><a href="confirm.json">独立复验 ↗</a></nav></header>
<div class="row"><h1>新身份与表情复核</h1><nav id="groups"></nav></div>
<div class="row"><nav id="people"></nav><nav id="mode"></nav></div>
<div class="bar"><nav id="angles"></nav><nav><button id="zoom">联动放大</button></nav></div>
<section id="panels"></section>
<p id="caption"></p>
<div id="summary"><section><h2 id="leftTitle"></h2><table id="individual"></table><p id="sample" class="soft"></p></section>
<section><h2 id="rightTitle"></h2><table id="population"></table><p id="groupText" class="soft"></p></section></div>
<details open><summary>如何解读这轮验证</summary>
<p>使用 AST-Face 公开层的匿名统一拓扑面部网格，所有图像均为 AGE 实机灰模。计量采用名义模型毫米。标准化、缺测和开边会影响眼睑、口腔和面部轮廓。这些网格没有眼球与口腔内壁的真实接触数据。闭眼动作仅评估表面位移。</p>
<p>从 98 个匿名身份中，先前研究使用过 52 个。训练组从旧训练名单中固定 12 人。首轮使用从未参与过开发的另 8 人。中性拟合在每人两个基网上分别进行，剔除 8 毫米空间块约五分之一的深度值。统计 6 区留出射线上的正面深度平均绝对差，每人每个底座等权。未使用受控照片。</p>
<p>三种动作按额头去刚体。输入是同一次动作的 13 个稀疏位移控制，评估剔除控制点周围 3 毫米、配准带和外围后的 13,021 点。按训练平均面的顶点面积加权，取三维位移均方根误差。下表的静止列用该人中性位作为预测，动作均值列用训练组平均位移。表情比较在 AST 的公共拓扑上进行，未证明 AGE 自身眼睑或牙列可直接复制扫描的运动。</p>
<p>首轮 5 轴 PCA 在牵嘴角时未通过。另以训练组留一法选取局部残差插值参数，用同一批 8 人探索性回看。再次锁定实现、阈值和名单后，仅用 6 名额外新身份验证修正算法。两个阶段人不同，不能用两组绝对差直接比较算法优劣。</p>
</details>
<footer><span>仅供本机研究 · 704² · 2× SSAA · Vulkan</span><span>
<a href="https://www.nature.com/articles/s41597-026-07098-2">Zhao 等 · AST-Face</a>　<a href="https://osf.io/xk4f6/">OSF 公共层 ↗</a>　<a href="lock.json">首轮锁</a>　<a href="confirm-lock.json">复验锁</a></span></footer>
</main>
<script>
const D=__DATA__, $=id=>document.getElementById(id);
const phases={neutral:'中性 · 8 人',pca:'表情首轮 · 8 人',confirm:'独立复验 · 6 人'},angles={front:'正面',left:'斜面 40°',profile:'侧面 80°'},actions={au12:'AU12 牵嘴角',au27:'AU27 张口',au43:'AU43 闭眼'},bases={f1:'F1 底座',m1:'M1 底座'};
const names={eye:'眼周',nose:'鼻部',cheek:'面颊',mouth:'口部',chin:'下巴',forehead:'前额',oral:'口部',all:'六区合计'};
let phase,identity,mode,angle,zoom=false;
const fmt=x=>x.toFixed(3);
function buttonList(id,dict,selected,fn){
 $(id).replaceChildren();
 Object.entries(dict).forEach(([k,t])=>{let b=document.createElement('button');b.textContent=t;b.dataset.value=k;b.setAttribute('aria-pressed',k===selected);b.onclick=()=>fn(k);$(id).append(b)})
}
const go=(p,i,m,a)=>location.hash=[p,i,m,a].join('/');
function table(id,header,rows){
 $(id).innerHTML='<thead><tr>'+header.map(k=>'<th>'+k+'</th>').join('')+'</tr></thead><tbody>'+rows.map(r=>'<tr>'+r.map(v=>'<td>'+v+'</td>').join('')+'</tr>').join('')+'</tbody>'
}
const color=(s,ok)=>'<span class="'+(ok?'ok':'bad')+'">'+s+'</span>';
function panel(label,name){
 const url='renders/'+name+'/'+angle+'.png';
 const fig=document.createElement('figure');
 fig.innerHTML='<figcaption><b>'+label+'</b><a href="'+url+'" target="_blank">原始帧 ↗</a></figcaption><div class="frame"><img alt="'+label+'" src="'+url+'"></div>';
 fig.lastChild.onclick=toggle;$('panels').append(fig)
}
function scale(){
 $('panels').classList.toggle('zoom',zoom);$('zoom').setAttribute('aria-pressed',zoom);$('zoom').textContent=zoom?'恢复全脸':'联动放大';
 $('panels').style.setProperty('--center',(angle==='profile'?'30% ':'50% ')+(mode==='au43'?'34%':mode.startsWith('au')?'67%':'50%'))
}
function toggle(){zoom=!zoom;scale()}
function render(){
 let [p,i,m,a]=location.hash.slice(1).split('/');
 phase=Object.hasOwn(phases,p)?p:'neutral';
 const neutral=phase==='neutral',second=phase==='confirm',rec=second?D.second:D.first;
 const list=rec.ids, opts=neutral?bases:actions;
 identity=list.includes(i)?i:list[0];mode=Object.hasOwn(opts,m)?m:Object.keys(opts)[0];angle=Object.hasOwn(angles,a)?a:'front';
 buttonList('groups',phases,phase,k=>go(k,identity,mode,angle));
 buttonList('people',Object.fromEntries(list.map(k=>[k,k.slice(-3)])),identity,k=>go(phase,k,mode,angle));
 buttonList('mode',opts,mode,k=>go(phase,identity,k,angle));
 buttonList('angles',angles,angle,k=>go(phase,identity,mode,k));
 $('panels').replaceChildren();
 let sid='AST '+identity.slice(-3);
 if(neutral){
  panel(sid+' · 中性扫描',identity+'/scan');panel(mode.toUpperCase()+' · 拟合前',mode);panel(mode.toUpperCase()+' · 拟合后',identity+'/'+mode);
  $('caption').textContent='两版共用同一投影相机和光照。只在六个测量区域计分，裁剪边缘、头顶与颈部不计入。点图同步放大。';
  $('leftTitle').textContent=sid+' · '+mode.toUpperCase()+' 留出深度差';
  $('rightTitle').textContent='首轮 · 全部中性结果';
  const data=rec.items[identity][mode].depth;
  table('individual',['名义 mm','拟合前','拟合后','有效射线'],Object.entries(data).map(([k,v])=>[names[k],fmt(v.before),color(fmt(v.after),v.after<v.before),v.shared+' / '+v.requested]));
  table('population',['名义 mm','F1 前','F1 后','M1 前','M1 后'],list.map(k=>[k.slice(-3),...['f1','m1'].flatMap(t=>{const q=rec.items[k][t].depth.all;return [fmt(q.before),color(fmt(q.after),q.after<q.before)]})]));
  const score=rec.neutral.regions.all;
  $('sample').textContent='目标与拟合使用同一份中性采集。遮蔽空间块的深度输入，按共同有效射线计算。';
  $('groupText').innerHTML=color(rec.neutral.passed?'总体通过':'总体未通过',rec.neutral.passed)+' · '+fmt(score.before)+' → '+fmt(score.after)+' 名义 mm。'+score.shared+' / '+score.requested+' 条射线可测。预设均值上限 1.35，每例总覆盖率至少 98%，拟合后不超过原误差的 65%。';
 }else{
  const root=identity+'/'+mode+'/',method=second?'局部插值':'五轴 PCA';
  panel(sid+' · 实测动作',root+'scan');panel('训练组平均位移',root+'prior');panel(method+' · 13 点控制',root+'prediction');
  $('caption').textContent='动作均值和预测均施加到同一人的中性网格。参考扫描来自该人的同种动作。表情网格与上方中性页的 AGE 母模分开评价。';
  const group=second?rec:rec.motion, act=group.actions, j=list.indexOf(identity);
  $('leftTitle').textContent=sid+' · '+actions[mode]+' 位移误差';
  $('rightTitle').textContent=second?'修正后独立复验 · 6 人':'首轮与探索性回看 · 8 人';
  table('individual',['名义 mm','静止','动作均值',method],Object.entries(act[mode]).map(([k,r])=>{const item=r.individual;return [k==='all'?'全区':names[k],fmt(item.rest[j]),fmt(item.prior[j]),color(fmt(item.fit[j]),item.fit[j]<item.prior[j])]}));
  table('population',['动作','静止','动作均值',method,second?'优于均值':'探索*'],Object.keys(actions).map(k=>{let r=act[k].all;return [k.toUpperCase(),fmt(r.rest),fmt(r.prior),color(fmt(r.fit),group.criteria[k]),second?r.improved_over_prior+' / 6':fmt(D.extra.tests[k].all.rms)]}));
  $('sample').textContent='全区包含口周、眼周、下巴和面颊以外的有效区域。绿字表示优于训练组动作均值。';
  $('groupText').innerHTML=color(group.passed?'预设门槛通过':'预设门槛未通过',group.passed)+' · 每种动作的全区误差不得超过静止基线的 75%，三者至少两种须优于动作均值。'+(second?'第 085 号的 AU43 比均值差，其余 17 项均有改善。':'* 已观察首轮结果后的局部插值回看，仅用于诊断。')
 }
 scale()
}
onhashchange=render;document.onkeydown=e=>{
 if(e.key==='Escape'){zoom=false;scale()}if(e.key==='ArrowLeft'||e.key==='ArrowRight'){let a=Object.keys(angles);go(phase,identity,mode,a[(a.indexOf(angle)+(e.key==='ArrowLeft'?2:1))%3])}
};
$('zoom').onclick=toggle;render()
</script></html>"""


def page(lab):
    verify_lock(lab)
    cfg=freeze(lab)
    data=dict(first=read_json(lab/'report.json'),second=read_json(lab/'confirm.json'),
              extra=read_json(lab/'explore.json'))
    require(data['first']['ids']==protocol()['blind'] and data['second']['ids']==cfg['test']
            and data['second']['protocol']==digest(lab/'confirm-lock.json'),'Incorrect split')
    for prefix,name,count in [('','report',294),('confirm-','confirm',162)]:
        images=read_json(lab/(prefix+'frames.json'))
        require(images['scores']==digest(lab/(name+'.json')) and images['shots']==count and
                3*len(images['frames'])==count,'Wrong frames')
        for path,meta in images['frames'].items():
            for angle in ['front','left','profile']:
                file=angle+'.png'
                require(digest(lab/'renders'/path/file)==meta['images'][file],'Image drift')
    return PAGE.replace('__DATA__',json.dumps(data,ensure_ascii=True,allow_nan=False,separators=(',',':')))


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    result=page(LAB)
    path=LAB/'index.html'
    if args.write:
        with path.open('x',encoding='utf-8') as h:
            h.write(result)
    require(path.read_text(encoding='utf-8')==result,'Gallery changed')
    print(path)
