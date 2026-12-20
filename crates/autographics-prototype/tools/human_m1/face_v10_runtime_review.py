"""Generate a local review of the V10 native decoder and two LODs."""
from argparse import ArgumentParser
from pathlib import Path
import json
import subprocess
from tempfile import NamedTemporaryFile

from bake import WORK
from face_v10_runtime import verify_result
from mv_measure import read_json
from verify import require

PAGE = """<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE · 原生压缩与自动分级</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#f6f8f6;color:#19343a;font:15px/1.5 'Segoe UI','Microsoft YaHei',sans-serif;font-variant-numeric:tabular-nums}main{margin:auto;max-width:1700px;padding:0 3% 35px}
header,.row,nav,.band,figcaption{display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap}header{padding:14px 0;border-bottom:1px solid #c7d6d4}header strong{letter-spacing:2px}a{color:#00695d;text-decoration:none}h1{font-size:26px;margin:14px 0}button{border:1px solid #c1d1d0;color:#163946;font:inherit;padding:6px 12px;border-radius:5px;background:transparent;cursor:pointer}button[aria-pressed=true]{color:white;background:#00695d;border-color:#00695d}.band{padding:8px;background:#e6eeec;border-radius:6px;margin:2px 0 12px}nav{justify-content:flex-start}
#shots{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}figure{margin:0;border-radius:6px;overflow:hidden;background:#29373b}figure:nth-child(2){background:#00695d}figcaption{padding:7px 11px;color:white;font-size:14px}figcaption a{color:#efffff;font-size:12px}figure div{overflow:hidden}img{width:100%;display:block;cursor:zoom-in;transform-origin:50% 53%}.zoom img{transform:scale(2.3);cursor:zoom-out}p{font-size:14px;color:#4d666d}strong{color:#00695d}
.tables{display:grid;grid-template-columns:1fr 1fr;gap:24px}table{width:100%;font-size:14px;border-collapse:collapse;text-align:right}th,td{padding:6px 9px;border-bottom:1px solid #dae4e3}th{text-align:inherit}td:first-child,th:first-child{text-align:left}thead,tr.selected{background:#e5eeea}tr.selected{color:#00695d;font-weight:600}h2{font-size:18px;margin:6px 0}footer{margin-top:22px;border-top:1px solid #c8d4d1;font-size:13px}
@media(max-width:840px){.tables{grid-template-columns:1fr}#shots{gap:4px}button{padding:5px 8px}th,td{font-size:12px;padding:5px 3px}figcaption{font-size:12px}}@media(max-width:610px){#shots{grid-template-columns:1fr}h1{font-size:22px}.row{margin-bottom:8px}}
</style>
<main><header><strong>AGE HUMAN　 /　10</strong><a id="file">运行记录 ↗</a></header>
<div class="row"><h1>原生压缩与自动分级</h1><nav id="actors"></nav></div>
<div class="band"><nav id="poses"></nav><button id="zoom">联动放大</button></div>
<div id="shots"></div>
<p id="summary"></p>
<div class="tables">
<section><h2>按距离切换网格</h2>
<table><thead><tr><th>镜头</th><th>距离 / m</th><th>选档</th><th>三角面</th><th>同档差</th><th>跨档差</th></tr></thead><tbody id="rows"></tbody></table>
<p>阈值 2.00 m，滞回 8%。离开时到 2.16 m 切换中档，靠近时低于 1.84 m 恢复高清。表中差值为 0～255 的 RGB 平均绝对差。</p>
</section>
<section><h2>模型字节数</h2>
<table><thead><tr><th>层级</th><th>顶点数</th><th>GLB</th><th>独立 AF9</th></tr></thead><tbody id="sizes"></tbody></table>
<p id="total"></p><p>高低档网格在场景加载时一次解码并常驻，共享材质贴图和一套动画。原始 GLB 只供逐像素对照。中档模型保留下牙与眼部材质，减少毛发与面部加密点。</p>
<nav><a id="sample">独立档场景 ↗</a><a id="patch">共享基网场景 ↗</a><a id="contact">接触检测 ↗</a></nav>
</section></div><footer><p>本机 AGE 运行验证。独立档和共享基网补丁均已逐帧与对应 GLB 直接加载结果核对。中间图可切换镜头查看同一实体的实际分级结果。</p></footer></main>
<script>
const data=__DATA__, $=k=>document.getElementById(k), keys=Object.keys(data), poses=['近景','离开阈值带','远景','返回阈值带','近景恢复','再次离开'], tiers=['高清','中档'];
let who=keys[0],idx=0; function go(k,i){location.hash=k+'/'+i}
function fmt(n){return n.toLocaleString('en-US')}
function row(a,active){return '<tr class="'+(active?'selected':'')+'"><td>'+a.join('</td><td>')+'</td></tr>'}
function controls(group,list,current,fn){
 const node=$(group);node.replaceChildren();
 list.forEach((k,i)=>{let b=document.createElement('button');b.textContent=k;b.setAttribute('aria-pressed',current===i);b.onclick=()=>fn(i);node.append(b)})
}
function render(){
 const [k,v]=location.hash.slice(1).split('/');who=keys.includes(k)?k:keys[0];idx=poses[+v]?+v:0;
 const d=data[who],s=d.shots[idx],dir=who+'/';
 controls('actors',keys.map(k=>k.toUpperCase()),keys.indexOf(who),i=>go(keys[i],idx));controls('poses',poses,idx,i=>go(who,i));
 for(const [el,file] of Object.entries({sample:'auto.age3d.at',patch:'patch.age3d.at',contact:'contacts.json',file:'runtime.json'}))$(el).href=dir+file;
 $('shots').innerHTML=['full','auto','medium'].map((name,i)=>{const src=dir+name+'/'+s.name+'.png';
 const label=['高清 · GLB','自动 · '+tiers[s.level]+' AF9','中档 · GLB'][i];
 return '<figure><figcaption>'+label+'<a href="'+src+'" target="_blank">原始帧 ↗</a></figcaption><div><img alt="'+label+'" src="'+src+'"></div></figure>'}).join('');
 $('rows').innerHTML=d.shots.map((p,i)=>row([poses[i],p.distance.toFixed(2),tiers[p.level],fmt(p.triangles),p.selected_mae.toFixed(3),p.full_vs_medium_mae.toFixed(3)],i===idx)).join('');
 $('sizes').innerHTML=d.levels.map((t,i)=>row([tiers[i],fmt(t.vertices),fmt(t.bytes),fmt(t.af9_bytes)],s.level===i)).join('');
 $('summary').innerHTML='<strong>'+s.distance.toFixed(2)+' m · '+tiers[s.level]+' · '+fmt(s.triangles)+' 面</strong>　点击图片联动放大，方向键切换镜头。两档保留 '+d.levels[0].targets.length+' 路形变。';
 $('total').textContent='以高清档作模板，中档差量为 '+fmt(d.patch_bytes)+' 字节。按实际文件计，含 Atom 场景与舞台的独立双档共 '+fmt(d.auto_disk)+' 字节，差量双档共 '+fmt(d.patch_disk)+' 字节。纹理含 mip 共 '+fmt(d.textures)+' 字节。';
}
$('zoom').onclick=()=>{$('zoom').setAttribute('aria-pressed',$('shots').classList.toggle('zoom'))};
$('shots').onclick=e=>{if(e.target.tagName==='IMG')$('zoom').click()};
onkeydown=e=>{if(e.key==='ArrowRight'||e.key==='ArrowLeft')go(who,(idx+poses.length+(e.key==='ArrowRight'?1:-1))%poses.length)};onhashchange=render;render()
</script></html>"""


def rejection_checks(exe, root):
    """Validate malformed manifest combinations against the real Rust loader."""
    for source, detail, reason in [
        ('f1/full.af9',dict(source='f1/medium-patch.af9',base='m1/full.af9',distance=2.),'hash mismatch'),
        ('f1/full.af9',dict(source='m1/medium.af9',distance=2.),'node layout'),
        ('f1/medium.af9',dict(source='f1/full.af9',distance=2.),'increase'),
        ('f1/full.af9',dict(source='f1/medium.af9',distance=0.),'distance'),
        ('f1/full.af9',dict(source='f1/medium-patch.af9',distance=2.),'missing base'),
        ('f1/full.af9',dict(source='f1/medium.af9',distance=2.,hysteresis=.30),'hysteresis'),
        ('f1/full.af9',dict(source='../f1/full.af9',distance=2.),'project-relative'),
        ('f1/stage.age3d.at',dict(source='f1/medium.af9',distance=2.),'requires an imported model')]:
        doc=dict(version=1,entities=[dict(id='test',asset=dict(source=source,lod=detail))])
        with NamedTemporaryFile('w',delete=False,dir=root,suffix='.age3d.json') as fp:
            json.dump(doc,fp)
        try:
            run=subprocess.run([exe,'validate',fp.name],cwd=root,capture_output=True)
            require(run.returncode==2 and reason in run.stderr.decode(errors='replace'),
                    'Expected rejection for '+reason)
        finally:
            Path(fp.name).unlink()
    print('8 invalid world configurations rejected')


def render(work,out,actors,write):
    exe=work/'face-v10-lab/runtime/age-asset.exe'
    data={}
    for key in actors:
        where=out/key
        verify_result(work,exe,key,where)
        stats=read_json(where/'runtime.json')
        contacts=read_json(where/'contacts.json')
        require(contacts['medium']==stats['levels'][1]['sha256'] and
                contacts['full']==stats['levels'][0]['sha256'] and stats['actor']==key,
                'Mismatched contact evidence')
        # The engine budgets a normalized recipe. The editable Atom files
        # on disk also include formatting and are a little larger.
        for name,low in [('auto','medium.af9'),('patch','medium-patch.af9')]:
            stats[name+'_disk']=sum((where/f).stat().st_size for f in
                ('full.af9',low,'stage.age3d.at',name+'.age3d.at'))
        data[key]=stats
    html=PAGE.replace('__DATA__',json.dumps(data,ensure_ascii=True,allow_nan=False))
    path=out/'index.html'
    if write:
        with path.open('x',encoding='utf8') as fp:
            fp.write(html)
    require(path.read_text(encoding='utf8')==html,'Runtime review drift')
    print(path)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--out',type=Path)
    cli.add_argument('--actors',nargs='+',choices=['f1','m1'],default=['f1','m1'])
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--check-errors',action='store_true',help='Also run invalid dual-actor import cases')
    a=cli.parse_args()
    dest=(a.out or a.work/'face-v10-lab/runtime').resolve()
    render(a.work.resolve(),dest,a.actors,a.write)
    if a.check_errors:
        rejection_checks(a.work.resolve()/'face-v10-lab/runtime/age-asset.exe',dest)
