"""Optional post-evaluation shading variant, independent of the frozen V13 identity."""
from argparse import ArgumentParser
from pathlib import Path
import json

import numpy as np
from scipy.ndimage import gaussian_filter,map_coordinates
from bake import WORK
from face_v6_model import surface_component
from face_v9_surface_review import record
from face_v10 import save
from face_v11 import TARGETS
from face_v12_projection import mesh,ROWS
from face_v13_hair_review import controls,capture
from face_v13_skin_review import relight,SUN
from mv_measure import digest,read_json,rgb
from nose_v5_mesh import parse,channel,repack
from surface import normalize,smooth
from verify import require


def band(p,skin):
    """Anatomical support in the original tip-centred frame, below the lid."""
    x,y,z=(p-p[ROWS['tip']]).T
    weight=skin*smooth(11.,24.,abs(x))*smooth(64.,48.,abs(x))*smooth(-57.,-34.,z)
    weight*=smooth(3.,17.,y)*smooth(35.,29.,y)
    index=np.flatnonzero(weight>0.)
    require(len(index)>500,'No malar band')
    return index,weight[index,None]


def smooth_increment(p,skin,idx,delta):
    """Low pass a differential field, not the inherited skin normals.
    One sample per nominal mm cell prevents dense ocular topology dominating.
    """
    x,y,z=(p-p[ROWS['tip']]).T
    keep=skin&(abs(x)<73.)&(y>-14.)&(y<52.)&(z>-58.)
    grid=np.stack([y+16.,x+75.])
    i,j=np.rint(grid[:,keep]).astype(int)
    bins=i*151+j
    freq=np.bincount(bins,minlength=151*70)
    active=(freq>0).reshape(70,151)
    scale=gaussian_filter(active.astype(float),(9.,4.5))
    result=[]
    for dim in range(3):
        accum=np.bincount(bins,weights=delta[keep,dim],minlength=151*70)
        value=(accum/np.maximum(freq,1)).reshape(70,151)
        blur=gaussian_filter(value,(9.,4.5))/np.maximum(scale,.1)
        result.append(map_coordinates(blur,grid[:,idx],order=1))
    return np.column_stack(result)


def bake(old,shape,styled,k):
    p,f=mesh(old,k)
    skin,_,_=surface_component(p,f,520)
    ids,w=band(p,skin)
    def unpack(blob):
        doc,buf=parse(blob)
        prim=doc['meshes'][0]['primitives'][0]
        require(doc['meshes'][0]['extras']['targetNames']==list(TARGETS) and
                np.array_equal(f.ravel(),channel(doc,buf,prim['indices']).ravel()[:f.size]),
                'Expected registered V13 face')
        normals=[x['NORMAL'] for x in [prim['attributes'],*prim['targets']]]
        return doc,buf,normals
    ref=unpack(old)
    geo=unpack(shape)
    current=unpack(styled)
    doc,buf,streams=current
    def attr(t,n):
        d,b,s=t
        return channel(d,b,s[n])
    def normal(t,n):
        a=attr(t,0).astype(float)
        return normalize(a+attr(t,n)) if n else a
    updates={}
    changes={}
    for n,s in enumerate(streams):
        source=normal(current,n)
        delta=normal(geo,n)-normal(ref,n)
        low=smooth_increment(p,skin,ids,delta)
        correction=low*.53-delta[ids]
        # Apply a smaller gain to small disturbances. This keeps the
        # otherwise soft transition of the male sample virtually intact.
        amplitude=np.percentile(np.linalg.norm(delta[ids],axis=1),93)
        gain=float(.22+.76*smooth(.065,.17,amplitude))
        updated=normalize(source[ids]+correction*w*gain)
        out=attr(current,n).copy()
        out[ids]=updated if n==0 else updated-updates[streams[0]][ids]
        updates[s]=out
        degrees=np.degrees(np.arccos(np.clip((normalize(source[ids])*updated).sum(1),-1.,1.)))
        require(np.isfinite(degrees).all() and degrees.max()<18.,'Excessive shading correction')
        changes['rest' if not n else TARGETS[n-1]]=dict(peak=float(degrees.max()),
                      mean=float(degrees.mean()),gain=gain)
    result=repack(doc,buf,updates)
    check_isolation(styled,result,streams,ids)
    return result,dict(rows=len(ids),changes_deg=changes)


def check_isolation(original,changed,streams,ids):
    a,b=parse(original)
    d,e=parse(changed)
    require(a==d,'Unexpected metadata or layout change')
    mask=np.ones(len(b),bool)
    for s in streams:
        src=channel(a,b,s)
        dest=channel(d,e,s)
        index=a['accessors'][s]
        block=a['bufferViews'][index['bufferView']]
        offset=block.get('byteOffset',0)+index.get('byteOffset',0)
        require(block.get('byteStride',12)==12 and src.shape[1]==3 and src.dtype.itemsize==4,
                'Expected packed normal triples')
        mask[offset+12*ids[:,None]+np.arange(12)]=False
        require(np.isfinite(dest).all(),'Invalid normals')
    require(len(b)==len(e) and np.array_equal(np.frombuffer(b,np.uint8)[mask],
                    np.frombuffer(e,np.uint8)[mask]),'Unexpected non-normal GLB edits')


def build(work,k,write,replay=False):
    root=work/'face-v13-lab'
    src=root/'actors'/k
    exe,_,stage,_,_=controls(work,k)
    info=read_json(src/'build.json')
    names=('old','shape','styled')
    def get(n):
        path=src/n/(k+'.glb')
        require(digest(path)==info['assets'][n]['sha256'],'Stale V13 head')
        return path.read_bytes()
    blob,stats=bake(*[get(n) for n in names],k)
    cfg=read_json(src/'styled/portrait.json')
    yaw=36 if k=='f1' else 31
    shots=('front','left','profile','angle'+str(yaw),'blink','smile','gaze','down','up')
    cfg['shots']=[s for s in cfg['shots'] if s['name'] in shots]
    require(len(cfg['shots'])==len(shots),'Missing motion shot')
    out=root/'finish'/k
    rec=capture(exe,out,k,blob,stage,cfg,write,replay)
    print(k,stats['rows'],stats['changes_deg']['rest'],flush=True)
    return dict(capture=rec,stats=stats,base={n:info['assets'][n]['sha256'] for n in names})


def valley(path):
    # F1 inspection led to these boxes. This is an appearance diagnostic,
    # not a holdout measurement. Both subjects use the same side bands.
    y=rgb(path).astype(float)@[.2126,.7152,.0722]
    band=np.c_[y[:,340:404],y[:,620:684]]
    rows=[float(band[i:i+10].mean()) for i in [561,585,609]]
    return dict(luma=rows,dip=(rows[0]+rows[2])*.5-rows[1])


def actor(work,k,write,replay):
    root=work/'face-v13-lab'
    src=root/'actors'/k/'styled'
    exe,_,stage,_,_=controls(work,k)
    out=root/'finish'/k
    result=build(work,k,write,replay)
    cfg=read_json(out/'portrait.json')
    control=capture(exe,out/'control',k,(src/(k+'.glb')).read_bytes(),stage,cfg,write,replay)
    base=read_json(src/'capture.json')
    require(base['renderer']==control['renderer'] and
            all(base['png'][key]==val for key,val in control['png'].items()) and
            control['world']==result['capture']['world'],'Post-evaluation view drift')
    result.update(control=control,lights={},portrait={})
    for name,folder in [('base',out/'control'),('alt',out)]:
        result['portrait'][name]=valley(folder/'frames/front.png')
        result['lights'][name]={light:relight(work,exe,folder,k,light,write,replay) for light in SUN}
    for light in SUN:
        require(result['lights']['base'][light]['scene']==result['lights']['alt'][light]['scene'],
                'Variable light')
    print(k,result['portrait'],flush=True)
    return result


PAGE="""<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE V13 · 面颊法线复查</title>
<style>
*{box-sizing:border-box}body{background:#f4f6f5;color:#193731;font:15px/1.65 "Segoe UI","Microsoft YaHei",sans-serif;margin:auto;width:94%;max-width:1820px;font-variant-numeric:tabular-nums}
nav,header,section,figcaption{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}header{padding:13px 0;border-bottom:1px solid #ccd7d6}header strong{letter-spacing:.15em;color:#00695d}a{color:#00695d;text-decoration:none}
h1{font-size:26px;margin:14px 0 4px}h2{font-size:18px;margin-top:20px}p{color:#49605e;margin:6px 0 12px}nav{justify-content:flex-start}
button{font:inherit;color:inherit;border-radius:5px;border:1px solid #b5c9c3;padding:4px 11px;background:none;cursor:pointer}button[aria-pressed=true]{background:#00695d;color:white;border-color:#00695d}
main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px;margin-top:12px}figure{margin:0;border-radius:6px;overflow:hidden;background:#344749}figcaption{color:white;padding:6px 10px}figure:nth-child(2){background:#00695d}figcaption a{color:#f2f8f6;font-size:13px}
figure div{overflow:hidden}img{width:100%;display:block;transform-origin:var(--focus);cursor:zoom-in}.zoom img{transform:scale(2.25);cursor:zoom-out}
aside{display:grid;grid-template-columns:1.12fr 1fr;gap:4%}table{border-collapse:collapse;width:100%;text-align:right;font-size:14px}th,td{padding:6px;border-bottom:1px solid #cad9d5}th{text-align:inherit}th:first-child,td:first-child{text-align:left}tbody tr:nth-child(2){background:#e4efea;color:#00695d}
@media(max-width:1000px){main{grid-template-columns:repeat(2,minmax(0,1fr))}aside{display:block}h1{font-size:22px}}@media(max-width:540px){body{font-size:13px}table{font-size:12px}th,td{padding:4px 1px}button{padding:4px 6px}figcaption a{display:none}}

body{max-width:1350px}main{max-width:1140px;margin:14px auto 0}aside{margin-top:12px}
</style>
<header><strong>AGE HUMAN　 /　13</strong><nav><a href="measurements.json">复查记录 ↗</a><a href="../index.html">返回冻结版本 ↗</a></nav></header>
<section><h1>眼下横纹 · 局部法线对照</h1><nav id="actor"></nav></section>
<p>盲评结束后新增的外观选项。左列是 V13 已封存的原版，右列只改面颊法线。原版实测、留出结果和运行包全部保留。可切换表情与光线，在同一位置联动放大。</p>
<section><nav id="shot"></nav><button id="zoom" aria-pressed="false">联动放大</button></section>
<main></main>
<aside>
<div><h2>正面固定窗口 · 亮度变化</h2><table><thead><tr><th>着色</th><th>上带</th><th>中带</th><th>下带</th><th>横纹对比</th></tr></thead><tbody></tbody></table>
<p>正面标准灯光，两侧各 64 列，横坐标 340–403 和 620–683。上、中、下三带分别从第 561、585、609 行开始，各 10 行。横纹对比取上下均值减去中带亮度。正值表示中带较暗。单位为 0–255 色阶。</p></div>
<div><h2>改动范围</h2><p id="change"></p>
<p>只平滑上颊区 V13 形体与 V12 基底之间的法线增量，保留眼部形变和其余面部细节。逐字节核对三角形、顶点坐标、UV、纹理、材质与 13 路动画位移。窗口根据 F1 原帧选取，仅能诊断这处可见阴影，不能推断独立样本的形态改善。</p>
<nav><a id="glb">可选 GLB</a><a id="scene">AGE 场景</a></nav></div>
</aside>
<script>
const data=__DATA__,actors=['f1','m1'],labels=['V13 封存版','V13 面颊法线选项'];
const $=s=>document.querySelector(s);
function buttons(id,values,pick,fn){
 $(id).replaceChildren(...values.map((v,i)=>{let b=document.createElement('button');b.textContent=v;b.setAttribute('aria-pressed',i===pick);b.onclick=()=>fn(i);return b}))
}
function draw(){
 const [name,n]=location.hash.slice(1).split('/'),k=actors.includes(name)?name:'f1',d=data[k],a=k==='f1'?36:31;
 const keys=['front','angle'+a,'left','profile','blink','smile','gaze','down','up','sun_left','sun_right','sun_grazing'];
 const i=Number.isInteger(+n)&&+n>=0&&+n<keys.length?+n:0,view=keys[i],light=view.startsWith('sun_');
 buttons('#actor',['F1','M1'],actors.indexOf(k),j=>location.hash=actors[j]+'/'+i);
 buttons('#shot',['正面',a+'°','45°','90°','闭眼','微笑','转眼','下看','上看','左光','右光','掠射光'],i,j=>location.hash=k+'/'+j);
 $('main').style.setProperty('--focus',light?'29% 36%':i===3?'33% 55%':'50% 55%');
 $('main').innerHTML=['control/',''].map((path,j)=>{
   let url=k+'/'+path+(light?view+'/'+view.slice(4):'frames/'+view)+'.png';
   return '<figure><figcaption>'+labels[j]+'<a href="'+url+'" target="_blank">原帧 ↗</a></figcaption><div><img src="'+url+'" alt="'+labels[j]+'"></div></figure>'
 }).join('');
 $('tbody').innerHTML=['base','alt'].map((m,j)=>{const v=d.portrait[m];return '<tr><td>'+labels[j]+'</td><td>'+[...v.luma,v.dip].map(t=>t.toFixed(2)).join('</td><td>')+'</td></tr>'}).join('');
 $('#glb').href=k+'/'+k+'.glb';$('#scene').href=k+'/portrait.age3d.at';
 const v=d.stats.changes_deg.rest;
 $('#change').textContent='中性法线修正区 '+d.stats.rows.toLocaleString('en-US')+' 个顶点。平均角度变化 '+v.mean.toFixed(3)+'°，最大 '+v.peak.toFixed(3)+'°。';
}
$('#zoom').onclick=()=>$('#zoom').setAttribute('aria-pressed',$('main').classList.toggle('zoom'));
$('main').onclick=e=>{if(e.target.tagName==='IMG')$('#zoom').click()};
onhashchange=draw;
draw()
</script></html>"""


def review(work,write,replay):
    root=work/'face-v13-lab/finish'
    data={k:actor(work,k,write,replay) for k in ('f1','m1')}
    save(root/'measurements.json',data,write)
    record(root/'index.html',PAGE.replace('__DATA__',json.dumps(data,allow_nan=False)).encode(),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    group=cli.add_mutually_exclusive_group()
    group.add_argument('--write',action='store_true')
    group.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    review(args.work.resolve(),args.write,args.replay)
