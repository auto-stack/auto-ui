"""Read-only photo test of the registered V8 and fitted V9 meshes on six cameras.

Only the local interactive page references the unmodified capture files. No
body, UVs, source colors or reusable scan geometry are written to the gallery.
"""
from argparse import ArgumentParser
import json
from pathlib import Path
import shutil
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image

from bake import AGE, WORK, atom, call, write_json
from face_observe import MODEL_SHA256, VERSION, observe
from face_v8_cal_preview import mesh, pane, raster
from face_v8_calibration import RIGS, source, check_inputs, to_world, summary, PAGE, LICENSE
from mv_measure import digest, read_json
from nose_calibrated import camera
from surface import normals
from verify import require


# Use the native centred AGE pinhole at the original pose. Accommodate each
# principal point and focal length with an axis-aligned viewport, never moving
# or scaling the object to match a detection. Units below are mm or pixels.
SIDE = 1152
FOV = 12.
FOCAL = SIDE*.5/np.tan(np.radians(FOV*.5))
TARGET = np.array([0.,1.575,0.])
GROUPS = dict(eye=('eye_outer_l','eye_inner_l','eye_inner_r','eye_outer_r'),
              nose=('nose_root','nose_tip','nose_base','ala_l','ala_r'),
              mouth=('mouth_l','mouth_r','lip_top','lip_bottom'),
              chin=('chin',))
LABEL = dict(eye='眼角',nose='鼻部',mouth='口唇',chin='下巴')
STAGES = ('scan','v8','v9')


def crop(points,faces):
    """Use the same source triangles for both fitted and unfitted versions."""
    require(faces.ndim==2 and faces.shape[1]==3 and faces.dtype.kind in 'iu' and
            faces.size>0 and faces.min()>=0 and faces.max()<len(points),'Bad camera indices')
    x,y,z=points.T
    keep=(abs(x)<115)&(y>-101)&(y<165)&(z>-163)&(z<40)
    ids,inv=np.unique(faces[keep[faces].all(1)],return_inverse=True)
    require(len(ids)>1000,'Too little facial geometry')
    return ids,inv.reshape(-1,3)


def paired(file):
    with np.load(file,allow_pickle=False) as data:
        old,new=(data[k].astype(float) for k in ('v8','v9'))
        require(old.shape==new.shape and old.ndim==2 and old.shape[1]==3
                and np.isfinite(old).all() and np.isfinite(new).all(),'Invalid vertices')
        ids,f=crop(old,data['faces'])
        require(np.linalg.norm(old[ids]-new[ids],axis=1).max()<80.,'V9 vertices not in V8 frame')
    return dict(v8=(old[ids],f),v9=(new[ids],f))


def viewport(cam,info):
    centre=to_world(np.array([0.,17.,-56.]),info)
    depth=float((centre-cam.C)@cam.R[2])
    block=round(cam.f*32./depth)
    window=np.array([6,7])*block
    origin=np.rint(cam.project(centre)-window*.5).astype(int)
    origin=np.clip(origin,0,cam.size-window)
    scale=FOCAL/cam.f
    start=SIDE*.5+(origin-cam.pp)*scale
    end=start+window*scale
    require(depth>0 and block>0 and (origin>=0).all() and (start>=0).all() and
            (end<=SIDE).all(), 'Face not inside the fixed view')
    return depth,origin,window,start,end


def observer(image):
    # No image rescaling, local warping or manual landmark correction.
    data=observe(image,'face')
    if data['reason']=='view_mismatch':
        data=observe(image,'oblique')
    return data


def landmark_error(photo,shot,cam):
    """Compare detections in original photograph pixels, without a similarity fit."""
    if not (photo['ok'] and shot['ok']):
        return dict(ok=False,photo=photo['reason'],age=shot['reason'])
    residuals,regions,projected={},{},{}
    for region,names in GROUPS.items():
        xy=np.array([shot['points'][k] for k in names])
        # Undo only the AGE pinhole, then apply the measured Brown3 intrinsics.
        rays=np.c_[(xy-SIDE*.5)/FOCAL,np.ones(len(xy))]@cam.R
        uv=cam.project(cam.C+rays)
        ref=np.array([photo['points'][k] for k in names])
        dist=np.linalg.norm(uv-ref,axis=1)
        projected.update(zip(names,uv.tolist()))
        residuals.update(zip(names,dist.tolist()))
        regions[region]=float(dist.mean())
    values=list(residuals.values())
    mean=float(np.mean(values))
    return dict(ok=True,points=projected,error_px=residuals,regions_px=regions,
                summary_px=summary(values),mean_pp=100.*mean/photo['width_px'])


def coverage(mask,xy,z,n,f):
    """Check a fixed 1/16 lattice of the raw supersample mask independently."""
    require(mask.shape==(SIDE*2,SIDE*2),'Invalid subject mask size')
    # Subsample centres (2.5+4*i) in the original supersampled coordinates.
    observed=mask[2::4,2::4]
    # AGE culls back faces. This matters at the open neck in upward views.
    a,b,c=xy[f].transpose(1,0,2)
    u,v=b-a,c-a
    front=u[:,0]*v[:,1]<u[:,1]*v[:,0]
    _,expected=raster((2*xy-.5)/4,z,n,f[front],(SIDE//2,SIDE//2))
    union=int((observed|expected).sum())
    require(union>10000,'Empty face mask')
    iou=float((observed&expected).sum()/union)
    require(iou>.995,'AGE camera mismatch '+str(iou))
    return iou


def shot(age,studio,cam,info,depth,origin,window,start,end,points,faces,path):
    world=to_world(points,info)
    q=(world-cam.C)@cam.R.T
    require(q[:,2].min()>0.,'Head behind camera')
    eye=TARGET+[0.,0.,depth*.001]
    p=((q-[0.,0.,depth])*[.001,-.001,-.001]).astype('<f4')
    # Weld normals across V8 UV seams only for the monochrome comparison.
    unique,inv=np.unique(p,axis=0,return_inverse=True)
    inv=inv.ravel()
    n=normals(unique.astype(float),inv[faces])[inv].astype('<f4')
    require(np.linalg.norm(n,axis=1).min()>.9,'Degenerate clay surface normal')
    env=read_json(studio/'m1.json')['environment']
    scene=dict(version=1,width=SIDE,height=SIDE,environment=env,
               entities=[dict(id='studio',asset=dict(source='stage.age3d.at')),
                         dict(id='scan',asset=dict(source='scan.glb'),position=TARGET.tolist())],
               shots=[dict(name='clay',eye=eye.tolist(),target=TARGET.tolist(),fov=FOV,subjects=['scan'])])
    # Keep only the screenshot and numerical observations after validation.
    with TemporaryDirectory(dir=path.parent,prefix='age-') as folder:
        temp=Path(folder)
        (temp/'scan.glb').write_bytes(mesh(p,n,faces.astype('<u4')))
        shutil.copyfile(studio/'stage.age3d.at',temp/'stage.age3d.at')
        atom(age,temp,'head',scene)
        report=call(age,temp,'check','head.age3d.at',temp/'frames','--ssaa',2,'--masks','subjects')
        frame,=report['shots']
        require(report['passed'] and report['size']==[SIDE,SIDE] and report['ssaa']==2 and
                frame['subjects']['scan']>0,'Failed camera benchmark')
        with Image.open(temp/'frames'/frame['subject_masks']['scan']) as im:
            mask=np.asarray(im.convert('L'))>128
        live=(p+TARGET.astype('f')-eye.astype('f'))*[1000.,-1000.,-1000.]
        xy=SIDE*.5+FOCAL*live[:,:2]/live[:,2:]
        iou=coverage(mask,xy,live[:,2],n,faces)
        # This measures the native projection approximation, separately from
        # photo-to-render landmark residuals. Keep all three versions visible.
        projected=cam.project(world)
        within=((projected>=origin)&(projected<origin+window)).all(1)
        x,y,z=points.T
        valid=within&(abs(x)<65)&(abs(y)<80)&(z>-75)
        approx=cam.pp+(xy-SIDE*.5)*cam.f/FOCAL
        delta=np.linalg.norm(projected[valid]-approx[valid],axis=1)
        require(len(delta)>1000,'Face outside camera')
        shutil.copyfile(temp/'frames'/frame['file'],path)
        result=dict(adapter=report['adapter'],backend=report['backend'],ssaa=2,
                    glb_sha256=digest(temp/'scan.glb'),scene_sha256=digest(temp/'head.age3d.at'),
                    frame_sha256=digest(path),mask_iou=iou,projection_gap_px=summary(delta),
                    vertices=len(p),faces=len(faces))
    return result


def measure_file(path,box):
    with Image.open(path) as im:
        obs=observer(np.array(im.crop(tuple(box)).convert('RGB')))
    if obs['ok']:
        obs['points']={k:(np.array(obs['points'][k])+box[:2]).tolist()
                       for names in GROUPS.values() for k in names}
        obs.pop('features')
    return obs


def evaluate(work,age,out,folder,rig,key,grids,file,write,replay):
    pose=rig['source_pose']
    cam=camera(folder,key)
    frame=viewport(cam,rig['scan'])
    _,origin,window,start,end=frame
    original=folder/(key+'.jpg')
    require(digest(original)==rig['input_sha256'][original.name],'Photograph changed')
    photo=measure_file(original,np.r_[origin,origin+window])
    dest=out/pose/key
    if write:
        dest.mkdir(exist_ok=True,parents=True)
    studio=work/'face-v8-review'/'before'
    record=dict(pose=pose,key=key,photo=photo,
                url='../../'+original.relative_to(work).as_posix(),image_size=list(cam.size),
                window=window.tolist(),origin=origin.tolist(),
                start=start.tolist(),end=end.tolist(),focal=cam.f,principal=cam.pp.tolist(),
                photo_sha256=digest(original),xmp_sha256=digest(folder/(key+'.xmp')),
                mesh_sha256=digest(file),renderer_sha256=digest(age),
                studio_sha256=digest(studio/'stage.age3d.at'),stages={})
    saved_file=dest/'record.json'
    saved=read_json(saved_file) if saved_file.exists() else None
    if saved:
        require(all(saved[k]==v for k,v in record.items() if k!='stages'),
                'Changed camera inputs '+str(saved_file))
    else:
        require(write,'Missing camera comparison '+str(saved_file))
    for stage in STAGES:
        framefile=dest/(stage+'.png')
        if not saved:
            stats=shot(age,studio,cam,rig['scan'],*frame,*grids[stage],framefile)
        else:
            stats=saved['stages'][stage]['render']
            require(digest(framefile)==stats['frame_sha256'],'Changed camera shot '+str(framefile))
            if replay:
                with TemporaryDirectory(dir=dest,prefix='verify-') as temp:
                    fresh=shot(age,studio,cam,rig['scan'],*frame,*grids[stage],Path(temp)/'frame.png')
                    require(fresh==stats,'Not reproducible '+str(framefile))
        measured=measure_file(framefile,np.rint(np.r_[start,end]).astype(int))
        err=landmark_error(photo,measured,cam)
        record['stages'][stage]=dict(render=stats,observed=measured,error=err)
    require(len({s['render']['scene_sha256'] for s in record['stages'].values()})==1,
            'Camera framing drift')
    if saved:
        require(record==saved,'Changed camera measurement '+str(saved_file))
    else:
        write_json(saved_file,record)
    print(pose,key,{s:round(d['error']['mean_pp'],3) if d['error']['ok'] else d['error']
                    for s,d in record['stages'].items()},flush=True)
    return record


def summarize(rows):
    valid=[r for r in rows if all(d['error']['ok'] for d in r['stages'].values())]
    result=dict(qualified=len(rows),paired=len(valid),stages={})
    if valid:
        for k in STAGES:
            obs=[r['stages'][k]['error'] for r in valid]
            result['stages'][k]=dict(mean_pp=float(np.mean([d['mean_pp'] for d in obs])),
                regions_pp={name:float(np.mean([100*d['regions_px'][name]/r['photo']['width_px']
                                  for r,d in zip(valid,obs)])) for name in GROUPS})
    return result


def run(work,age,write=False,replay=False):
    out=work/'face-v9-lab'/'camera'
    require(digest(age)==read_json(work/'face-v8-review'/'report.json')['renderer_sha256'],
            'Use the AGE build frozen in V8')
    check_inputs(work/'nose-calibration')
    rows=[]
    excluded={}
    for pose in RIGS:
        folder,rig,audit,p,f=source(work/'nose-calibration',pose)
        ids,ff=crop(p,f)
        file=out.parent/'fit'/pose/'face.npz'
        grids=dict(scan=(p[ids],ff),**paired(file))
        keys=audit['qualified_holdout_cameras']
        require(set(keys)=={k for k in rig['test_cameras'] if audit['cameras'][k]['status']=='ok'}
                and len(set(keys))==len(keys),'Unfrozen camera split')
        excluded[pose]=[k for k in rig['test_cameras'] if k not in keys]
        for key in keys:
            rows.append(evaluate(work,age,out,folder,rig,key,grids,file,write,replay))
    groups={pose:summarize([r for r in rows if r['pose']==pose]) for pose in RIGS}
    combined=summarize(rows)
    require(len(rows)==6 and combined['paired']>0,'Incomplete paired landmark comparison')
    results=dict(version=9,protocol='AGE neutral untextured geometry. Unaligned native detections on '
        'test RGB and single-material AGE clay, mapped to the photo through Brown3. '
        'Distance in original pixels, then percentage of the photo cheek width. '
        'Use identical camera sets for all three meshes. Camera-weighted mean.',
        license=LICENSE,source=PAGE,credit='HSRD-100 by Digital Reality Lab. Local processing only.',
        detector=VERSION,detector_sha256=MODEL_SHA256,groups=GROUPS,excluded=excluded,
        by_pose=groups,summary=combined,views=rows)
    if write and not (out/'report.json').exists():
        write_json(out/'report.json',results)
    require(read_json(out/'report.json')==json.loads(json.dumps(results,allow_nan=False)),
            'Camera evidence changed')
    page=html(results)
    index=out/'index.html'
    if write and not index.exists():
        index.write_text(page,encoding='utf8')
    require(index.read_text(encoding='utf8')==page,'Camera gallery changed')
    print(index,combined)


def card(row,stage):
    tag=row['pose']+'/'+row['key']
    ref=row['photo']
    names=[k for names in GROUPS.values() for k in names]
    o=np.array(row['origin'])
    window=np.array(row['window'])
    start=np.array(row['start'])
    size=np.array(row['end'])-start
    if stage=='photo':
        title='原始照片'
        url=row['url']
        block=pane(url,row['image_size'],o,window,title)
        info='中性表情'
        obs=ref
        pos=o
        scale=window
    else:
        title=dict(scan='扫描 · AGE',v8='V8 · 拟合前',v9='V9 · 拟合后')[stage]
        url=tag+'/'+stage+'.png'
        block=pane(url,[SIDE,SIDE],start,size,title)
        data=row['stages'][stage]
        err=data['error']
        info=f"{err['mean_pp']:.2f} pp" if err['ok'] else '不可测'
        obs=data['observed']
        pos=start
        scale=size
    marks=[]
    if obs['ok']:
        for k in names:
            x,y=100*(np.array(obs['points'][k])-pos)/scale
            marks.append(f'<span class="point" style="left:{x:.5f}%;top:{y:.5f}%"></span>')
    block=block[:-6]+''.join(marks)+'</div>'
    return f'<figure class="{stage}"><figcaption>{title}<small>{info}</small></figcaption>{block}</figure>'


def table(rows):
    return ('<div class="scroll"><table><thead><tr><th>图像测点距离</th><th>同人扫描</th>'
            '<th>拟合前</th><th>拟合后</th><th>变化</th></tr></thead><tbody>'+
            ''.join(rows)+'</tbody></table></div>')


def line(name,scores):
    def cell(x):
        return f'<td>{x:.3f}</td>' if x is not None else '<td>—</td>'
    diff='<td>—</td>'
    if None not in scores:
        v=scores[2]-scores[1]
        diff=f'<td class="{"down" if v<0 else "up"}">{v:+.3f}</td>'
    return '<tr><th>'+name+'</th>'+''.join(cell(x) for x in scores)+diff+'</tr>'


def section(row):
    pose,key=row['pose'],row['key']
    panels=''.join(card(row,k) for k in ('photo',*STAGES))
    stats=row['stages']
    errs=[stats[k]['error'] for k in STAGES]
    lines=[]
    for k,name in LABEL.items():
        lines.append(line(name,[d['regions_px'][k]*100/row['photo']['width_px'] if d['ok'] else None
                                for d in errs]))
    lines.append(line('14 点均值',[d['mean_pp'] if d['ok'] else None for d in errs]))
    iou=min(d['render']['mask_iou'] for d in stats.values())
    gap=max(d['render']['projection_gap_px']['p95'] for d in stats.values())
    return f"""<section id="{pose}-{key}" hidden>
    <div class="panels">{panels}</div>
    <div class="columns"><div>{table(lines)}</div>
    <div class="notes"><h3>{pose} · {key}</h3>
    <p>在同一相机视窗下比较三个 AGE 灰模。移动指针可同步定位，
    按“测点”查看自动提取的位置。误差单位为原照片的脸宽百分点，负变化表示误差缩小。</p>
    <p>AGE 透视与 Brown3 投影差的 95 分位最大为
    <b>{gap:.2f} px</b>，渲染遮罩与独立光栅化的交并比最低为 <b>{iou:.5f}</b>。</p>
    <a href="{pose}/{key}/record.json">逐点原始像素距离 ↗</a></div></div></section>"""


STYLE = """
:root{background:#f6f7f4;color:#173239;font:15px/1.6 system-ui,'Microsoft YaHei',sans-serif;
font-variant-numeric:tabular-nums;--ink:#005e52;--muted:#56676f;--line:#d2ded8}
*{box-sizing:border-box}body{max-width:1710px;margin:auto;padding:0 3vw 35px}
header,.bar,nav,figcaption{display:flex;align-items:center;justify-content:space-between;
gap:8px;flex-wrap:wrap}header{padding:15px 0;border-bottom:1px solid var(--line);font-size:14px}
.brand{letter-spacing:.17em;font-weight:700}header span{color:var(--ink);margin-left:15px}
a{text-decoration:none;color:var(--ink)}a:hover{text-decoration:underline}
h1{margin:18px 0;font-size:clamp(22px,2vw,30px)}p,h3,small,figure{margin:0}small{font-weight:400}
nav a,button{border:1px solid #ccd8d2;border-radius:4px;background:none;color:#183d42;
padding:5px 11px;font:inherit;font-size:14px;cursor:pointer}
nav a[aria-current],button[aria-pressed=true]{color:white;background:var(--ink);border-color:var(--ink)}
nav{justify-content:flex-start}button{background:#fff}
.panels{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:10px;margin:14px 0 20px}
figure{min-width:0}figcaption{background:#273338;color:#fff;padding:8px 12px;font-size:14px;
font-weight:600;border-radius:6px 6px 0 0}.v9 figcaption{background:var(--ink)}
.frame{position:relative;overflow:hidden;aspect-ratio:6/7;background:#354045;border-radius:0 0 6px 6px;
cursor:crosshair}.frame i{display:block;position:absolute;background-size:100% 100%;background-repeat:no-repeat}
.point{display:none;position:absolute;width:6px;height:6px;border-radius:50%;transform:translate(-50%,-50%);
background:#7affc8;box-shadow:0 0 0 1px #17423e}.measured .point{display:block}
.active .frame:before,.active .frame:after{content:'';position:absolute;background:#fff9;z-index:2}
.active .frame:before{width:1px;height:100%;left:var(--x)}.active .frame:after{height:1px;width:100%;top:var(--y)}
.columns{display:grid;gap:25px;grid-template-columns:minmax(0,1.2fr) minmax(0,1fr)}
table{font-size:14px;width:100%;border-collapse:collapse;white-space:nowrap}
.scroll{overflow:auto}td,th{text-align:right;border-bottom:1px solid var(--line);padding:6px 10px}
th:first-child{text-align:left}thead{background:#e7ede9;color:#476061}tr:last-child td{font-weight:650}
.notes,footer{color:var(--muted);font-size:14px}p{margin:7px 0}h3,b{color:#173239}
.down{color:#006455}.up{color:#a24022}footer{border-top:1px solid var(--line);margin-top:22px;padding:15px 0}
summary{cursor:pointer;font-weight:600;color:var(--ink)}details{margin-top:20px}details table{margin-top:12px}
@media(max-width:915px){.panels{grid-template-columns:repeat(2,minmax(0,1fr))}
.columns{grid-template-columns:100%}figcaption,small{font-size:12px}figcaption{padding:6px}
nav a,button{font-size:12px;padding:5px 7px}.panels{gap:6px}
td,th{padding:6px 4px;font-size:12px}.point{width:4px;height:4px}}
"""


def html(data):
    sections=[]
    links=[]
    for row in data['views']:
        pose,key=row['pose'],row['key']
        sections.append(section(row))
        links.append(f'<a href="#{pose}-{key}">{pose[4:7]} · {key}</a>')
    totals=[]
    for pose,group in list(data['by_pose'].items())+[('全部机位',data['summary'])]:
        scores=[group['stages'].get(k,{}).get('mean_pp') for k in STAGES]
        totals.append(line(f"{pose}（{group['paired']}/{group['qualified']}）",scores))
    return f"""<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="referrer" content="no-referrer"><title>AGE Human · 同人标定复核</title><style>{STYLE}</style>
<body><header><div class="brand">AGE HUMAN <span>FACE / 09</span></div><a href="report.json">全部测量数据 ↗</a></header>
<div class="bar"><h1>留出机位 · 同人标定复核</h1><nav>{''.join(links)}</nav>
<button type="button" aria-pressed="false" id="marks">测点</button></div>
{''.join(sections)}
<details open><summary>同一人物的不同视角</summary>{table(totals)}</details>
<footer><h3>如何读图</h3>
<p>使用同次采集的中性照片和三维扫描。扫描提供拟合目标，照片来自 AGE 未参与拟合的相机。
数据提供方在重建扫描时仍可能使用这些照片。081 A11 在早期的标定检查中失配，仅展示六个通过检查的机位。
每组实拍依次对照原始扫描面片、配准后的基准角色和拟合后的角色，三个灰模都由 AGE 用同一材质和光照渲染。
灰模不含原始肤色与眼球纹理，头发和扫描缺陷也可能影响检测。</p>
<p>照片与灰模各自自动检测眼角 4 点、鼻部 5 点、口唇 4 点、下巴 1 点。
灰模测点沿 AGE 相机射线转回照片的 Brown3 坐标，再计算到照片测点的距离。没有二次对齐。
各机位按原照双颊间距归一化，逐点等权。汇总仅计四图都能测量的机位，各机位等权，括号为可测数和合格数。
同人扫描与照片也会因缺少纹理、光照与检测偏差产生误差。此指标不能直接解读为三维距离或身份识别分数。</p>
<p>本机页面只引用原始 JPEG，以 CSS 限定面部窗口。采集来自 Digital Reality Lab 的
<a href="{PAGE}">HSRD-100</a>，采用 <a href="{LICENSE}">CC BY 4.0</a>。处理包含刚性配准、面部局部取景、
几何拟合、法线重算与灰模渲染。原始扫描和照片留在研究目录。</p></footer>
<script>
const links=[...document.querySelectorAll('nav a')],groups=[...document.querySelectorAll('section')];
function openShot(){{
 const a=links.find(x=>x.hash===location.hash)||links[0];
 for(const link of links)link.toggleAttribute('aria-current',link===a);
 for(const group of groups)group.hidden='#'+group.id!==a.hash;
 window.scrollTo(0,0)
}}
window.addEventListener('hashchange',openShot);openShot();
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
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true',help='Render and save a fresh local gallery')
    mode.add_argument('--replay',action='store_true',help='Rerender all geometry and compare hashes')
    args=cli.parse_args()
    run(args.work.resolve(),args.exe.resolve(),args.write,args.replay)
