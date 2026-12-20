"""Add neutral, uniform-material captures of the final V9 meshes to the V9 camera audit.

Only reads the earlier gallery and recipe. The camera pose, crop, detector
and error definition remain fixed. The final topology is rendered locally.
"""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np

from bake import AGE, WORK, write_json
from face_v9_camera import (STAGES, RIGS, SIDE, LABEL, GROUPS, STYLE, LICENSE, PAGE, MODEL_SHA256,
                            camera, viewport, crop, evaluate, source, check_inputs, paired, shot,
                            measure_file, landmark_error, pane)
from face_v9_model import geometry
from mv_measure import digest, read_json
from verify import require


ALL=(*STAGES,'final')
NAMES=dict(scan='同人扫描',v8='V8 · 母模',v9='V9 · 拟合',final='V9 · 增强')


def final_mesh(folder,pose,native=False):
    recipe=folder/'fit'/pose/'identity.at'
    rec=read_json(recipe)
    require(rec['pose']==pose and rec['actor'] in ('f1','m1'),'Unexpected identity')
    file=folder/('native' if native else 'look')/pose/(rec['actor']+'.glb')
    d,_,_,_,points,faces,_=geometry(rec,file.read_bytes())
    require(d['images'][0]['name']=='v9_regional_skin_cornea' and np.isfinite(points).all(),
            'Expected final V9 asset')
    ids,f=crop(points,faces)
    return points[ids],f,dict(glb_sha256=digest(file),identity_sha256=digest(recipe))


def extend(work,age,out,folder,rig,row,mesh,write,replay):
    pose,key=row['pose'],row['key']
    cam=camera(folder,key)
    frame=viewport(cam,rig['scan'])
    p,f,inputs=mesh
    path=out/pose/key
    if write:
        path.mkdir(exist_ok=True,parents=True)
    studio=work/'face-v8-review'/'before'
    target=path/'final.png'
    record=path/'record.json'
    saved=read_json(record) if record.exists() else None
    if saved:
        info=saved['stages']['final']['render']
        require(saved['inputs']==inputs and info['frame_sha256']==digest(target),
                'Final geometry or image changed')
        if replay:
            with TemporaryDirectory(dir=path,prefix='verify-') as temp:
                fresh=shot(age,studio,cam,rig['scan'],*frame,p,f,Path(temp)/'final.png')
            require(info==fresh,'Replay differs from original capture')
    else:
        require(write,'Missing final camera evidence')
        info=shot(age,studio,cam,rig['scan'],*frame,p,f,target)
    base=row['stages']['v9']['render']
    require(info['scene_sha256']==base['scene_sha256'] and info['vertices']>base['vertices'] and
            info['faces']>base['faces'],'Camera or topology mismatch')
    measured=measure_file(target,np.rint(np.r_[frame[3],frame[4]]).astype(int))
    err=landmark_error(row['photo'],measured,cam)
    stage=dict(render=info,observed=measured,error=err)
    extended=dict(row,inputs=inputs,stages=dict(row['stages'],final=stage))
    if saved:
        require(extended==saved,'Final camera measurements changed')
    else:
        write_json(record,extended)
    print(pose,key,'final',err.get('mean_pp',err),flush=True)
    return extended


def aggregate(rows):
    valid=[row for row in rows if all(d['error']['ok'] for d in row['stages'].values())]
    result=dict(qualified=len(rows),paired=len(valid),stages={})
    if valid:
        for k in ALL:
            values=[r['stages'][k]['error'] for r in valid]
            result['stages'][k]=dict(mean_pp=float(np.mean([s['mean_pp'] for s in values])),
                regions_pp={name:float(np.mean([100*s['regions_px'][name]/r['photo']['width_px']
                                  for r,s in zip(valid,values)])) for name in GROUPS})
    return result


def run(work,age,write=False,replay=False,native=False):
    lab=work/'face-v9-lab'
    original=lab/'camera'
    out=lab/('camera-native' if native else 'camera-final')
    baseline=read_json(original/'report.json')
    require(baseline['detector_sha256']==MODEL_SHA256 and
            digest(age)==read_json(work/'face-v8-review'/'report.json')['renderer_sha256'],
            'Camera protocol mismatch')
    check_inputs(work/'nose-calibration')
    rows=[]
    for pose in RIGS:
        folder,rig,audit,p,f=source(work/'nose-calibration',pose)
        ids,ff=crop(p,f)
        file=lab/'fit'/pose/'face.npz'
        grids=dict(scan=(p[ids],ff),**paired(file))
        fitted=final_mesh(lab,pose,native)
        for key in audit['qualified_holdout_cameras']:
            require(key in rig['test_cameras'] and audit['cameras'][key]['status']=='ok',
                    'Camera no longer qualified')
            row=evaluate(work,age,original,folder,rig,key,grids,file,False,replay)
            require(row==baseline['views'][len(rows)],'Original results changed')
            rows.append(extend(work,age,out,folder,rig,row,fitted,write,replay))
    groups={pose:aggregate([r for r in rows if r['pose']==pose]) for pose in RIGS}
    combined=aggregate(rows)
    require(len(rows)==len(baseline['views'])==6 and combined['paired']>0,'Missing observations')
    results=dict(baseline,by_pose=groups,summary=combined,views=rows,
                 baseline_sha256=digest(original/'report.json'),
                 protocol='Four AGE untextured meshes. Original photo landmarks vs native render '
                 'landmarks via Brown3. Mean distance divided by original photo cheek width in percent. '
                 'Camera-weighted. The final version evaluates the geometry only.')
    if native:
        results['variant']='native'
        results['protocol']+=' Exploratory repeat after reviewing the same cameras. Not a new blind test.'
        results['earlier_sha256']=digest(lab/'camera-final'/'report.json')
    report=out/'report.json'
    if write and not report.exists():
        write_json(report,results)
    require(read_json(report)==results,'Changed final comparison')
    print(report,combined)
    return results


def figure(row,k,variant):
    name=row['pose']+'/'+row['key']+'/'+k+'.png'
    if k=='photo':
        title='原始照片'
        value='中性表情'
        obs=row['photo']
        pos=np.array(row['origin'])
        size=np.array(row['window'])
        view=pane(row['url'],row['image_size'],pos,size,title)
    else:
        title='V9 · '+variant if k=='final' else NAMES[k]
        data=row['stages'][k]
        value=f"{data['error']['mean_pp']:.2f} pp" if data['error']['ok'] else '不可测'
        obs=data['observed']
        pos=np.array(row['start'])
        size=np.array(row['end'])-pos
        url=name if k=='final' else '../camera/'+name
        view=pane(url,[SIDE,SIDE],pos,size,title)
    marks=[]
    if obs['ok']:
        for p in obs['points'].values():
            x,y=100*(np.array(p)-pos)/size
            marks.append(f'<span class="point" style="left:{x:.5f}%;top:{y:.5f}%"></span>')
    return (f'<figure class="{k}"><figcaption>{title}<small>{value}</small></figcaption>'
            f'<div class="layer">{view}{"".join(marks)}</div></figure>')


def line(name,scores):
    def difference(i):
        if scores[i] is None or scores[3] is None:
            return '<td>—</td>'
        d=scores[3]-scores[i]
        return f'<td class="{"down" if d<0 else "up"}">{d:+.3f}</td>'
    vals=''.join(f'<td>{v:.3f}</td>' if v is not None else '<td>—</td>' for v in scores)
    return f'<tr><th>{name}</th>{vals}{difference(1)}{difference(2)}</tr>'


def table(lines,variant):
    cols=['测点距离',*list(NAMES.values())[:3],'V9 · '+variant,variant+' − V8',variant+' − 拟合']
    return ('<div class="scroll"><table><thead><tr>'+''.join(f'<th>{c}</th>' for c in cols)
            +'</tr></thead><tbody>'+''.join(lines)+'</tbody></table></div>')


def section(row,variant):
    pose,key=row['pose'],row['key']
    panels=''.join(figure(row,k,variant) for k in ('photo',*ALL))
    stats=row['stages']
    errs=[stats[k]['error'] for k in ALL]
    lines=[]
    for k,name in LABEL.items():
        values=[d['regions_px'][k]*100/row['photo']['width_px'] if d['ok'] else None for d in errs]
        lines.append(line(name,values))
    lines.append(line('14 点均值',[d['mean_pp'] if d['ok'] else None for d in errs]))
    iou=min(d['render']['mask_iou'] for d in stats.values())
    gap=max(d['render']['projection_gap_px']['p95'] for d in stats.values())
    return f"""<section id="{pose}-{key}" hidden>
    <div class="panels">{panels}</div>
    <div class="columns"><div>{table(lines,variant)}</div>
    <div class="notes"><h3>{pose} · {key}</h3>
    <p>比较同一机位的原照和四个 AGE 灰模。误差单位为原照脸宽百分点，负变化表示误差下降。
    移动指针可同步定位，按“测点”查看自动检测结果。</p>
    <p>AGE 透视与 Brown3 投影差的 95 分位最高为 <b>{gap:.2f} px</b>。
    独立光栅化与 AGE 遮罩的交并比最低为 <b>{iou:.5f}</b>。</p>
    <a href="{pose}/{key}/record.json">逐点记录 ↗</a></div></div></section>"""


def html(data):
    native=data.get('variant')=='native'
    variant='保形' if native else '增强'
    notice=('<p><b>探索性复检</b>　已观察过同一批机位的结果，再对取消美术唇部形变的网格复测。'
            '未增加独立盲测相机。<a href="../camera-final/index.html">查看增强网格复核 ↗</a></p>'
            if native else '')
    links=[]
    for row in data['views']:
        pose,key=row['pose'],row['key']
        links.append(f'<a href="#{pose}-{key}">{pose[4:7]} · {key}</a>')
    totals=[]
    for pose,group in list(data['by_pose'].items())+[('全部机位',data['summary'])]:
        scores=[group['stages'].get(k,{}).get('mean_pp') for k in ALL]
        totals.append(line(f"{pose}（{group['paired']}/{group['qualified']}）",scores))
    return f"""<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="referrer" content="no-referrer"><title>AGE Human · {variant}网格复核</title><style>{STYLE}
.layer{{position:relative}}.point{{pointer-events:none}}
.panels{{grid-template-columns:repeat(5,minmax(0,1fr))}}
.columns{{grid-template-columns:minmax(0,1.7fr) minmax(0,1fr)}}
.v9 figcaption{{background:#273338}}.final figcaption{{background:var(--ink)}}
@media(max-width:1150px){{.columns{{grid-template-columns:100%}}figcaption{{font-size:12px}}}}
@media(max-width:915px){{.panels{{grid-template-columns:repeat(2,minmax(0,1fr))}}}}
</style>
<body><header><div class="brand">AGE HUMAN <span>FACE / 09</span></div>
<a href="../camera/index.html">拟合复核</a><a href="report.json">全部测量数据 ↗</a></header>
<div class="bar"><h1>留出机位 · {variant}网格复核</h1><nav>{''.join(links)}</nav>
<button type="button" aria-pressed="false" id="marks">测点</button></div>{notice}
{''.join(section(row,variant) for row in data['views'])}
<details open><summary>各机位测量均值</summary>{table(totals,variant)}</details>
<footer><h3>如何读图</h3>
<p>从左到右依次为中性原照、同一次采集的扫描、V8 母模、拟合后的 V9、加入细分和眼周等结构的 V9 {variant}网格。
三维模型统一使用 AGE 的无色灰模材质。{variant}版读取最终 GLB 的中性几何，在原刚性变换和相机下重拍，未启用其肤色、
虹膜和光学贴图。此处仅判断形状变化与图像检测结果。</p>
<p>沿用拟合复核页的原始机位、裁窗和自动检测器。各图独立检测四个眼角、五个鼻部点、四个口唇点和一个下巴点。
灰模测点经 Brown3 换算至照片坐标，保留检测得到的原始位置，未重新对齐。误差按每张原照的双颊间距归一化，
14 点等权，按机位等权汇总。括号内为可测数和合格数。检测误差也受灰模纹理缺失和光照影响。</p>
<p>081 A11 延续前期标定异常判定，六个合格机位只在 AGE 拟合时留出，数据提供方可能用过这些照片。
本机通过 CSS 引用原始照片的面部视窗。来源为 Digital Reality Lab 的 <a href="{PAGE}">HSRD-100</a>，
采用 <a href="{LICENSE}">CC BY 4.0</a>，处理包含局部取景、刚性配准、几何拟合、法线重算和灰模渲染。</p></footer>
<script>
const links=[...document.querySelectorAll('nav a')],groups=[...document.querySelectorAll('section')];
function select(){{
 const a=links.find(x=>x.hash===location.hash)||links[0];
 for(const link of links)link.toggleAttribute('aria-current',link===a);
 for(const group of groups)group.hidden='#'+group.id!==a.hash;
 window.scrollTo(0,0)
}}
window.addEventListener('hashchange',select);select();
document.querySelector('#marks').onclick=e=>e.target.setAttribute('aria-pressed',document.body.classList.toggle('measured'));
for(const frame of document.querySelectorAll('.frame')){{
 const panel=frame.closest('.panels');
 frame.onpointermove=e=>{{
  const r=frame.getBoundingClientRect();
  panel.style.setProperty('--x',100*(e.clientX-r.left)/r.width+'%');
  panel.style.setProperty('--y',100*(e.clientY-r.top)/r.height+'%');panel.classList.add('active')
 }}
 frame.onpointerleave=()=>panel.classList.remove('active')
}}
</script></body></html>"""


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--exe',type=Path,default=AGE)
    cli.add_argument('--native',action='store_true',help='Exploratory repeat on the same cameras, with the native identity topology')
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    data=run(args.work.resolve(),args.exe.resolve(),args.write,args.replay,args.native)
    page=html(data)
    index=args.work/'face-v9-lab'/('camera-native' if args.native else 'camera-final')/'index.html'
    if args.write and not index.exists():
        index.write_text(page,encoding='utf8')
    require(index.read_text(encoding='utf8')==page,'Changed final comparison page')
