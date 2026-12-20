"""Matched calibrated color frames for two animated AGE characters.

The V9 neutral scan, source photographs, retained viewports and detector are
immutable. Only the entity's rigid XYZ pose changes between cameras. Keep
all outputs local to the research workspace.
"""
from argparse import ArgumentParser
from pathlib import Path
import json
import shutil
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image
from scipy.spatial.transform import Rotation

from bake import WORK,atom,call,write_json
from face_v8_calibration import RIGS,source,check_inputs,to_world,summary,PAGE,LICENSE
from face_v9_camera import (SIDE,FOV,FOCAL,TARGET,GROUPS,LABEL,STYLE,MODEL_SHA256,VERSION,
                            camera,viewport,coverage,measure_file,landmark_error,pane,line)
from face_v9_inputs import ACTORS,mapped
from mv_measure import digest,read_json
from nose_views import CENTRES
from nose_v5_mesh import parse,channel
from verify import require

STAGES=('scan','v9','v10')


def project(rec,cam,info,depth,xyz):
    p=mapped(rec,(xyz-CENTRES[rec['actor']])*1000.)
    world=to_world(p,info)
    q=(world-cam.C)@cam.R.T
    return (q-[0.,0.,depth])*[.001,-.001,-.001]+TARGET,p,world


def transform(rec,cam,info,depth):
    axis,_,_=project(rec,cam,info,depth,np.vstack([np.zeros(3),np.eye(3)]))
    pos=axis[0]
    rot=(axis[1:]-pos).T
    require(abs(np.linalg.det(rot)-1.)<1.e-6 and np.allclose(rot.T@rot,np.eye(3),atol=1.e-7),
            'Identity registration did not preserve the camera rigidly')
    angles=Rotation.from_matrix(rot).as_euler('XYZ',degrees=True)
    return pos,angles


def geometry(path,actor):
    doc,b=parse(path.read_bytes())
    m,=doc['meshes']
    pr,=m['primitives']
    read=lambda i:channel(doc,b,i)
    xyz=read(pr['attributes']['POSITION']).astype(float)
    f=read(pr['indices']).reshape(-1,3)
    n=read(pr['attributes']['NORMAL']).astype(float)
    r,w=doc['animations'][0]['samplers']
    require(doc['nodes'][0]['name']==actor and 'probe'==doc['animations'][0]['name'] and
            np.array_equal(read(r['output'])[0],[0.,0.,0.,1.]) and
            not read(w['output'])[:len(pr['targets'])].any() and
            not read(w['input'])[0].any() and not any(m['weights']),'Requires neutral first sample')
    return xyz,f,n,len(pr['targets'])


def render(studio,age,cam,info,rec,frame,glb,geo,path):
    depth,origin,window,start,end=frame
    actor=rec['actor']
    xyz,faces,n,nt=geo
    pos,angles=transform(rec,cam,info,depth)
    eye=TARGET+[0.,0.,depth*.001]
    scene=dict(version=1,width=SIDE,height=SIDE,environment=read_json(studio/'m1.json')['environment'],
        entities=[dict(id='studio',asset=dict(source='stage.age3d.at')),
                  dict(id=actor,asset=dict(source=glb.name),position=pos.tolist(),
                       rotation=angles.tolist(),clip='probe')],
        shots=[dict(name='neutral',eye=eye.tolist(),target=TARGET.tolist(),time=0.,fov=FOV,subjects=[actor])])
    with TemporaryDirectory(dir=path.parent,prefix='age-') as tmp:
        folder=Path(tmp)
        shutil.copyfile(glb,folder/glb.name)
        shutil.copyfile(studio/'stage.age3d.at',folder/'stage.age3d.at')
        atom(age,folder,'rig',scene)
        report=call(age,folder,'check','rig.age3d.at',folder/'frames','--ssaa',2,'--masks','subjects')
        shot,=report['shots']
        require(report['passed'] and report['ssaa']==2 and report['size']==[SIDE,SIDE] and
                shot['subjects'][actor]>0 and not shot['inspection']['failures'],'Missing camera subject')
        with Image.open(folder/'frames'/shot['subject_masks'][actor]) as im:
            mask=np.asarray(im.convert('L'))>128
        p,face,world=project(rec,cam,info,depth,xyz)
        live=(p-eye)*[1000.,-1000.,-1000.]
        require(np.min(live[:,2])>100.,'Head near-plane intersection')
        xy=SIDE*.5+FOCAL*live[:,:2]/live[:,2:]
        iou=coverage(mask,xy,live[:,2],n,faces)
        uv=cam.project(world)
        within=((uv>=origin)&(uv<origin+window)).all(1)
        x,y,z=face.T
        inside=within&(abs(x)<65.)&(abs(y)<80.)&(z>-75.)
        require(inside.sum()>1000,'Insufficient head coverage')
        drift=np.linalg.norm(uv[inside]-(cam.pp+(xy[inside]-SIDE*.5)*cam.f/FOCAL),axis=1)
        shutil.copyfile(folder/'frames'/shot['file'],path)
        return dict(adapter=report['adapter'],backend=report['backend'],ssaa=2,targets=nt,
                    vertices=len(xyz),faces=len(faces),position=pos.tolist(),rotation=angles.tolist(),
                    glb_sha256=digest(glb),scene_sha256=digest(folder/'rig.age3d.at'),
                    frame_sha256=digest(path),mask_iou=iou,projection_gap_px=summary(drift))


def evaluate(studio,folder,rig,rec,source_row,age,dest,sources,geometries,write,replay):
    pose,key=source_row['pose'],source_row['key']
    cam=camera(folder,key)
    frame=viewport(cam,rig['scan'])
    _,origin,window,start,end=frame
    original=folder/(key+'.jpg')
    require(digest(original)==source_row['photo_sha256'] and
            digest(folder/(key+'.xmp'))==source_row['xmp_sha256'] and
            digest(studio/'stage.age3d.at')==source_row['studio_sha256'],'Changed source')
    photo=measure_file(original,np.r_[origin,origin+window])
    require(photo==source_row['photo'] and photo['ok'],'Photo measurement drift')
    require([a.tolist() for a in frame[1:]]==[source_row[k] for k in ('origin','window','start','end')],
            'Camera viewport drift')
    out=dest/pose/key
    if write:
        out.mkdir(exist_ok=True,parents=True)
    previous=out/'record.json'
    saved=read_json(previous) if previous.exists() else None
    require(saved is not None or write,'Missing calibrated evidence')
    stages=dict(scan=source_row['stages']['scan'])
    for stage,glb in sources.items():
        path=out/(stage+'.png')
        if saved:
            stats=saved['stages'][stage]['render']
            require(stats['glb_sha256']==digest(glb) and stats['frame_sha256']==digest(path),
                    'Camera model or image changed')
            if replay:
                with TemporaryDirectory(dir=out,prefix='replay-') as tmp:
                    image=Path(tmp)/'frame.png'
                    test=render(studio,age,cam,rig['scan'],rec,frame,glb,geometries[stage],image)
                require(test==stats,'Camera replay failed')
        else:
            stats=render(studio,age,cam,rig['scan'],rec,frame,glb,geometries[stage],path)
        obs=measure_file(path,np.rint(np.r_[start,end]).astype(int))
        stages[stage]=dict(render=stats,observed=obs,error=landmark_error(photo,obs,cam))
    require(stages['v9']['render']['scene_sha256']==stages['v10']['render']['scene_sha256'],
            'Different camera or lighting')
    row=dict(source_row,stages=stages,renderer_sha256=digest(age))
    row.pop('mesh_sha256')
    if saved:
        require(saved==row,'Camera record changed')
    else:
        write_json(previous,row)
    print(pose,key,{k:d['error'].get('mean_pp',d['error']) for k,d in stages.items()},flush=True)
    return row


def aggregate(rows):
    good=[row for row in rows if all(d['error']['ok'] for d in row['stages'].values())]
    stages={}
    if good:
        for k in STAGES:
            err=[r['stages'][k]['error'] for r in good]
            stages[k]=dict(mean_pp=float(np.mean([e['mean_pp'] for e in err])),
                           regions_pp={group:float(np.mean([100*e['regions_px'][group]/r['photo']['width_px']
                                      for r,e in zip(good,err)])) for group in GROUPS})
    return dict(qualified=len(rows),paired=len(good),stages=stages)


def run(work,age,write=False,replay=False):
    lab=work/'face-v10-lab'
    old=work/'face-v9-lab'
    out=lab/'camera'
    baseline=read_json(old/'camera'/'report.json')
    require(baseline['detector_sha256']==MODEL_SHA256 and baseline['summary']['paired']==6,
            'Expected the six calibrated V9 views')
    check_inputs(work/'nose-calibration')
    rows=[]
    inputs={}
    renderer=digest(age)
    for pose,actor in ACTORS.items():
        folder,rig,audit,_,_=source(work/'nose-calibration',pose)
        recipe=old/'fit'/pose/'identity.at'
        rec=read_json(recipe)
        files={'v9':old/'native'/pose/(actor+'.glb'),
               'v10':lab/'actors'/pose[4:7]/(actor+'.glb')}
        require(rec['pose']==pose and rec['actor']==actor and
                digest(recipe)==read_json(old/'native'/pose/'report.json')['identity'] and
                digest(files['v9'])==read_json(old/'native'/pose/'report.json')['model'],'Registration mismatch')
        meta=read_json(files['v10'].parent/'model.json')
        require(meta['source']==digest(files['v9']) and meta['glb']==digest(files['v10']) and
                not meta['gray'] and not meta['planar'],'V10 model is not the registered color asset')
        meta=read_json(files['v10'].parent/'model.json')
        require(meta['source']==digest(files['v9']) and meta['glb']==digest(files['v10']) and
                not meta['gray'] and not meta['planar'],'V10 model is not the registered color asset')
        data={k:geometry(path,actor) for k,path in files.items()}
        require(data['v9'][3]==4 and data['v10'][3]>4,'Missing animated subjects')
        inputs[pose]=dict(identity_sha256=digest(recipe),actor=actor)
        for key in audit['qualified_holdout_cameras']:
            row=baseline['views'][len(rows)]
            require(key in rig['test_cameras'] and audit['cameras'][key]['status']=='ok' and
                    pose==row['pose'] and key==row['key'],'Unregistered camera')
            scan=old/'camera'/pose/key/'scan.png'
            require(digest(scan)==row['stages']['scan']['render']['frame_sha256'],'Changed scan reference')
            rows.append(evaluate(work/'face-v8-review'/'before',folder,rig,rec,row,age,out,files,data,write,replay))
    require(len(rows)==6 and digest(age)==renderer,'Missing view or changed renderer')
    result=dict(version=10,protocol='Exploratory repeat of known neutral V9 cameras. Colored, animated '
        'V9 and V10 actors at zero seconds, full GLBs, same V10 renderer and studio, no refitting. '
        'Each 14-point detection residual in the photo, normalized by the original cheek distance. '
        'Scan column is the archived V9 clay capture. Equal weight per measurable camera.',
        renderer_sha256=renderer,source=PAGE,license=LICENSE,credit='HSRD-100 by Digital Reality Lab. '
        'Local pose alignment, surface fitting and calibrated projections.',
        earlier_sha256=digest(old/'camera/report.json'),detector=VERSION,detector_sha256=MODEL_SHA256,
        inputs=inputs,groups=GROUPS,excluded=baseline['excluded'],views=rows,
        by_pose={pose:aggregate([row for row in rows if row['pose']==pose]) for pose in ACTORS},
        summary=aggregate(rows))
    require(result['summary']['paired']>0,'No paired detections')
    report=out/'report.json'
    if write and not report.exists():
        write_json(report,result)
    require(read_json(report)==json.loads(json.dumps(result,allow_nan=False)),'Camera evidence drift')
    print(report,result['summary'],flush=True)
    return result


def panel(row,stage):
    tag=row['pose']+'/'+row['key']
    if stage=='photo':
        name='实拍照片'
        pos=np.array(row['origin'])
        size=np.array(row['window'])
        block=pane(row['url'],row['image_size'],pos,size,name)
        obs=row['photo']
        number='中性'
    else:
        name={'scan':'同人扫描 · 灰模','v9':'V9 · 彩色','v10':'V10 · 彩色'}[stage]
        pos=np.array(row['start'])
        size=np.array(row['end'])-pos
        url=('../..'+'/face-v9-lab/camera/' if stage=='scan' else '')+tag+'/'+stage+'.png'
        block=pane(url,[SIDE,SIDE],pos,size,name)
        obs=row['stages'][stage]['observed']
        error=row['stages'][stage]['error']
        number=f"{error['mean_pp']:.3f} pp" if error['ok'] else '未检测'
    points=''
    if obs['ok']:
        for xy in obs['points'].values():
            x,y=100.*(np.array(xy)-pos)/size
            points+=f'<span class="point" style="left:{x:.5f}%;top:{y:.5f}%"></span>'
    return (f'<figure class="{stage}"><figcaption>{name}<small>{number}</small></figcaption>'
            f'<div class="layer">{block}{points}</div></figure>')


def table(lines):
    return ('<div class="scroll"><table><thead><tr><th>测点距离</th><th>同人灰模</th>'
            '<th>V9 彩色</th><th>V10 彩色</th><th>彩色差值</th></tr></thead><tbody>'+
            ''.join(lines)+'</tbody></table></div>')


def section(row):
    pose,key=row['pose'],row['key']
    frames=''.join(panel(row,k) for k in ('photo',*STAGES))
    errors=[row['stages'][k]['error'] for k in STAGES]
    lines=[line(name,[100*err['regions_px'][g]/row['photo']['width_px'] if err['ok'] else None
                        for err in errors]) for g,name in LABEL.items()]
    lines.append(line('14 点均值',[e.get('mean_pp') for e in errors]))
    live=[row['stages'][k]['render'] for k in ('v9','v10')]
    iou=min(r['mask_iou'] for r in live)
    gap=max(r['projection_gap_px']['p95'] for r in live)
    return f"""<section id="{pose}-{key}" hidden><div class="panels">{frames}</div>
    <div class="columns">{table(lines)}<div class="notes"><h3>{pose} · {key}</h3>
    <p>左右两版彩色角色使用同一 AGE 程序、灯光、镜头和姿态。用测点按钮检查自动定位，移动指针可联动查看同一位置。</p>
    <p>数值以原照颊宽的百分点计，差值为 V10 减 V9，负值表示距离减小。
    两个彩色网格的 AGE 遮罩与独立投影交并比最低为 <b>{iou:.5f}</b>。
    相对 Brown3 的透视近似偏差 P95 最大为 <b>{gap:.2f} px</b>。</p>
    <a href="{pose}/{key}/record.json">逐点数据 ↗</a></div></div></section>"""


def page(data):
    links=''.join(f'<a href="#{r["pose"]}-{r["key"]}">{r["pose"][4:7]} · {r["key"]}</a>' for r in data['views'])
    blocks=''.join(section(r) for r in data['views'])
    totals=[]
    for name,group in [*data['by_pose'].items(),('按机位平均',data['summary'])]:
        scores=[group['stages'].get(k,{}).get('mean_pp') for k in STAGES]
        totals.append(line(f"{name}（{group['paired']}/{group['qualified']}）",scores))
    return f"""<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer"><title>AGE Human 10 · 实拍与彩色角色</title>
<style>{STYLE.replace('.v9 ','.v10 ')}
.layer{{position:relative;overflow:hidden;border-radius:0 0 6px 6px}}
.panels.zoom .layer{{transform:scale(1.85);transform-origin:var(--x,50%) var(--y,58%)}}
figure{{overflow:hidden;border-radius:6px}}figure figcaption{{position:relative;z-index:3}}
</style><body><header><div class="brand">AGE HUMAN<span>FACE / 10</span></div>
<a href="report.json">机位与测量数据 ↗</a></header>
<div class="bar"><h1>六机位 · 彩色实机复核</h1><nav>{links}</nav>
<div><button type="button" id="marks" aria-pressed="false">测点</button>
<button type="button" id="zoom" aria-pressed="false">放大</button></div></div>
{blocks}<details open><summary>按原照片脸宽归一化的 14 点距离</summary>{table(totals)}</details>
<footer><h3>验证范围</h3>
<p>沿用已观察过的 V9 中性相机与取景窗口，属于探索性复检。081 A11 的原始标定不一致，继续单列排除。
原照与同人扫描来自同一次采集。扫描灰模引用 V9 的实机归档，仅作参照。</p>
<p>两版彩色模型保留完整材质、蒙皮和动作轨，在原动画第 0 秒采样中性帧。
相机外参转为实体的刚性姿态，无二次对齐。两个版本使用相同摄影棚光照，现场光照没有复原。
发型为程序化设计。检测器会受到头发、颜色、光照和遮挡影响，数值不能代替身份识别或真实反射率验证。</p>
<p>检测器读取照片和灰模、彩色角色各自的四个眼角、五个鼻点、四个唇点及下巴，
测点沿渲染射线投回照片的 Brown3 坐标系。仅汇总四幅图均成功检测的机位，按机位等权。
所有照片和真人派生模型仅留本机。原始数据由 Digital Reality Lab 的
<a href="{PAGE}">HSRD-100</a> 提供，采用 <a href="{LICENSE}">CC BY 4.0</a>。
处理包括场景配准、局部取景、几何拟合和材质估计。</p></footer>
<script>
const panels=[...document.querySelectorAll('.panels')],links=[...document.querySelectorAll('nav a')];
function selectShot(){{
 const active=links.find(a=>a.hash===location.hash)||links[0];
 for(const a of links)a.toggleAttribute('aria-current',a===active);
 for(const s of document.querySelectorAll('section'))s.hidden='#'+s.id!==active.hash;
 window.scrollTo(0,0)
}}
window.addEventListener('hashchange',selectShot);selectShot();
document.getElementById('marks').onclick=e=>e.target.setAttribute('aria-pressed',document.body.classList.toggle('measured'));
document.getElementById('zoom').onclick=e=>{{
 const zoom=e.target.getAttribute('aria-pressed')!=='true';e.target.setAttribute('aria-pressed',zoom);
 for(const p of panels)p.classList.toggle('zoom',zoom)
}};
for(const f of document.querySelectorAll('figure')){{
 const p=f.parentElement;
 f.onpointermove=e=>{{
  const box=f.getBoundingClientRect(),h=f.querySelector('figcaption').offsetHeight;
  const t=(e.clientY-box.top-h)/(box.height-h);
  if(t<0)return;
  p.style.setProperty('--x',100*(e.clientX-box.left)/box.width+'%');
  p.style.setProperty('--y',100*t+'%');p.classList.add('active')
 }};
 f.onpointerleave=()=>p.classList.remove('active')
}}
</script></body></html>"""


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--exe',type=Path)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    work=args.work.resolve()
    lab=work/'face-v10-lab'
    age=(args.exe or lab/'runtime'/'age-asset.exe').resolve()
    result=run(work,age,args.write,args.replay)
    html=page(result)
    index=lab/'camera'/'index.html'
    if args.write and not index.exists():
        with index.open('x',encoding='utf8') as h:
            h.write(html)
    require(index.read_text(encoding='utf8')==html,'Stale V10 review')
