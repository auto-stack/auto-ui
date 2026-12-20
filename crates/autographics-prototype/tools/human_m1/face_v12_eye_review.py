"""AGE V12 close-up controls on the released bare heads, V11 replay and binocular QA."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from bake import WORK
from face_v8_eyes import UPPER,LOWER,curve
from face_v9_surface_review import record
from face_v10 import render,save
from face_v10_check import readback
from face_v11 import TARGETS
from face_v11_eye import CHART as OLD,socket
from face_v11_eye_review import VIEWS,CENTERS,camera,closure
from face_v12_eye import CHART,bake
from face_v12_projection import PLAN
from mv_measure import digest,read_json,rgb
from nose_v5_mesh import parse,channel
from verify import require

LABELS={'old':'V11 原版','geometry':'V12 几何 × V11 材质','flat':'V12 平面虹膜','bare':'V12 完整眼部'}
SHOTS={'eye':'正视','oblique':'45°','closed':'闭眼','aim':'侧向注视',
       'half':'半闭','down':'下视','up':'上视','smile':'微笑'}


def study(work,k,write):
    lab=work/'face-v12-lab'
    src=lab/'actors'/k
    root=lab/'eye/study'/k
    name=k+'.glb'
    exe=lab/'runtime/age-asset.exe'
    prior=work/'face-v11-lab/eye/study'/k/'bare/frames'
    require(digest(exe)==PLAN['age12_sha256'],'V12 renderer changed')
    cfg=camera(work,k)
    cfg['shots'].extend(dict(cfg['shots'][0],name=shot,time=time) for shot,time in
                         [('half',2.345),('down',5.25),('up',5.70),('smile',3.)])
    recipe=read_json(src/'build.json')
    def read(mode):
        file=src/mode/name
        require(digest(file)==recipe['assets'][mode]['sha256'],'Changed V12 '+mode)
        return file.read_bytes()
    flat,stats=bake(read('shape'),k,planar=True)
    require(dict(stats,planar=False)==recipe['eye'],'Eye recipe drift')
    report={}
    for mode in LABELS:
        dest=root/mode
        raw=flat if mode=='flat' else read(mode)
        record(dest/name,raw,write)
        record(dest/'stage.age3d.at',(src/'bare/stage.age3d.at').read_bytes(),write)
        cap=render(exe,dest,cfg,write)
        if mode=='old':
            for view,_,_ in VIEWS:
                require(cap['png'][view]==digest(prior/(view+'.png')),'V11 GPU replay changed')
        report[mode]=cap
        print(k,mode,cap['backend'],flush=True)
    require(len({v['world'] for v in report.values()})==1,'Changed AGE lights or camera')
    return report


def reflection(frame,k):
    x,y=CENTERS[k]
    window=frame[y-96:y+97,x-185:x+186]
    luminance=window@np.array([.2126,.7152,.0722])
    dy,dx=np.unravel_index(luminance.argmax(),luminance.shape)
    peak=float(luminance.max())
    return dict(center_px=[x,y],area_px=int(luminance.size),peak=round(peak,3),
                over180=int((luminance>180.).sum()),
                peak_delta_px=[int(dx-185),int(dy-96)] if peak>180. else None)


def axis(blob,k,chart,settings):
    """Back-project the shell axis of each *stored* morph, independent of RGB.

    V11 has a separate off-centre pupil in its shader, so the older physical
    axis is descriptive only. Never treat that as a measured fixation error.
    """
    doc,buf=parse(blob)
    attrs=doc['meshes'][0]['primitives'][0]['attributes']
    uv=channel(doc,buf,attrs['TEXCOORD_0'])
    p,m,_,(time,keys)=readback(blob,k,names=TARGETS)
    eye=(abs(uv-chart)<.031).all(1)
    require(eye.sum()==7168,'Unregistered corneal rows')
    names=('rest',*TARGETS)
    points=np.array([settings['targets_mm'][n] for n in names])
    moments=np.sort(np.r_[time,.5*(time[1:]+time[:-1])])
    weights=np.column_stack([np.interp(moments,time,w) for w in keys.T])
    basis=np.c_[1.-weights.sum(1),weights]
    hits=[]
    raw=[]
    sag=[]
    opening=[]
    for side in (-1,1):
        ball=eye&(p[:,0]*side>0.)
        center,r=socket(p[ball])
        pole=ball&(p[:,2]>center[2])&(np.linalg.norm(uv-chart,axis=1)<2.e-5)
        require(pole.sum()==64,'Missing anterior pole')
        local=p[pole].mean(0)-center
        rays=local+np.vstack([np.zeros(3),m[:,pole].mean(1)])
        require(np.max(abs(np.linalg.norm(rays,axis=1)-(r+.73)))<.001,'Nonrigid ocular endpoint')
        def project(v,targets):
            require(np.all(v[:,2]>0.),'Reversed ocular axis')
            return center+v*((targets[:,2]-center[2])/v[:,2])[:,None]
        raw.append(project(rays,points))
        hits.append(project(basis@rays,basis@points))
        xx=np.linspace(-7.,7.,57)
        for d,bucket in ((m[TARGETS.index('blink')],sag),(0.,opening)):
            q=(p+d-center)*[side,1.,1.]
            bucket.extend(curve(q,UPPER[side],xx)-curve(q,LOWER[side],xx))
    error=np.linalg.norm(np.array(raw)-points,axis=2)
    spread=np.linalg.norm(hits[1]-hits[0],axis=1)
    contact=np.array(sag)
    return dict(poses=len(moments),tolerance_mm=closure(blob,k,TARGETS),
                gap_z_rms_mm=round(float(np.mean(contact[:,2]**2)**.5),6),
                gap_z_peak_mm=round(float(abs(contact[:,2]).max()),6),
                open_y_mean_mm=round(float(np.mean(np.array(opening)[:,1])),6),
                shell_rest_separation_mm=round(float(spread[0]),6),
                shell_max_separation_mm=round(float(spread.max()),6),
                max_endpoint_error_mm=round(float(error.max()),6) if np.array_equal(chart,CHART) else None)


def contact(work,k,version):
    """Match the original 59-pose triangle audit to the exact bare prefix."""
    folder=work/('face-'+version+'-lab/actors')/k
    styled=folder/'styled'/(k+'.glb')
    file=folder/'contacts.json'
    stats=read_json(file)
    require(stats['source']==digest(styled),'Stale orbital audit')
    a,d,tri,(t,w)=readback((folder/'bare'/(k+'.glb')).read_bytes(),k,names=TARGETS)
    b,e,full,(s,z)=readback(styled.read_bytes(),k,names=TARGETS)
    require(np.array_equal(a,b[:len(a)]) and np.array_equal(d,e[:,:len(a)]) and
            np.array_equal(tri,full[:len(tri)]) and full[len(tri):].min()>=len(a) and
            np.array_equal(t,s) and np.array_equal(w,z),'Bare and styled orbital meshes differ')
    old=stats['orbital']
    require(len(old['poses'])==59 and not any(old['peak_flips'].values()) and
            not old['degenerate'] and not old['peak_counts']['skin_skin'],'Orbital geometry regression')
    return dict(sha256=digest(file),counts=old['peak_counts'],flips=old['peak_flips'],
                degenerate=old['degenerate'])


def inspect(work,k,captures):
    lab=work/'face-v12-lab'
    root=lab/'eye/study'/k
    recipe=read_json(lab/'actors'/k/'build.json')['eye']
    probes={}
    for mode,version,chart in (('old','v11',OLD),('bare','v12',CHART)):
        folder=root/mode
        blob=(folder/(k+'.glb')).read_bytes()
        source=work/('face-'+version+'-lab/actors')/k/'bare'/(k+'.glb')
        require(blob==source.read_bytes(),'Unexpected bare actor')
        probes[mode]=dict(geometry=axis(blob,k,chart,recipe),contact=contact(work,k,version))
    gaze=probes['bare']['geometry']
    require(gaze['poses']==59 and gaze['max_endpoint_error_mm']<.02 and
            gaze['shell_max_separation_mm']<2.,'Binocular registration error')
    counts=probes['bare']['contact']['counts']
    require(not counts['detail_detail'] and not counts['globe_detail'],'Lash or tear-film crossing')
    response={}
    for shot in SHOTS:
        frames={mode:rgb(root/mode/'frames'/(shot+'.png')).astype(float) for mode in LABELS}
        delta=abs(frames['bare']-frames['flat']).max(2)
        response[shot]=dict(refraction_over3=int((delta>3).sum()),peak_delta=float(delta.max()),
                            specular={mode:reflection(frame,k) for mode,frame in frames.items()})
    require(response['oblique']['refraction_over3']>response['eye']['refraction_over3']>10000
            and response['closed']['refraction_over3']<.001*response['eye']['refraction_over3']
            and response['closed']['specular']['bare']['over180']==0,'Refraction or blink leakage')
    require(all(response[shot]['specular']['bare']['over180']>0 for shot in ('eye','aim','oblique')),
            'No moving reflection in registered eye views')
    return dict(probes=probes,views=response,captures=captures)


def gallery(actors):
    result=['''<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>AGE V12 · 双眼注视与睑缘</title>
<style>
:root{color-scheme:dark}body{background:#13191e;color:#ebeeef;font:16px/1.65 system-ui;margin:auto;max-width:1500px;padding:2.8vw}
a,small,summary{color:#90dfcf}h1,h2,h3{line-height:1.25}h2{padding-top:20px;border-top:1px solid #49575e}h3{margin-bottom:9px}
p{max-width:78em;color:#c2cbd0}table{font-variant-numeric:tabular-nums;border-collapse:collapse;width:100%}
td,th{border-bottom:1px solid #36434c;text-align:right;padding:7px}th:first-child,td:first-child{text-align:left}
label,nav a{padding:5px 12px;cursor:pointer}nav{background:#1d2830;position:sticky;top:0;z-index:1;padding:9px}
.pair{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px}figure{margin:0}figcaption{padding:5px 0}
.pair img{width:100%;aspect-ratio:1.68;object-fit:cover;object-position:center 39%;display:block}
.more{display:none}#full:checked~article .pair{grid-template-columns:repeat(4,minmax(0,1fr))}
#full:checked~article .more{display:block}#full:checked~article img{aspect-ratio:1}
article{scroll-margin:60px}.spread{overflow:auto}.spread table{min-width:680px}.ref{display:flex;align-items:center;gap:18px}
.ref div{width:260px;flex-shrink:0}.ref svg{display:block;width:100%}small{letter-spacing:.04em}
@media(max-width:780px){.ref{display:block}#full:checked~article .pair{grid-template-columns:repeat(2,minmax(0,1fr))}body{font-size:14px}}
</style>
<small>AGE 3D　/　V12　/　EYES</small><h1>双眼注视与睑缘</h1>
<nav><a href="#f1">F1</a><a href="#m1">M1</a><a href="#methods">测量方法</a><a href="report.json">记录</a><a href="../movie/comparison.mp4">动态对照</a></nav>
<p>两位成年角色，使用最终无发模型和同一舞台、灯光、相机。AGE 在 270 mm 处以 10.4° 视场角拍摄，1024 × 1024，2 倍超采样。V11 每人四个原有视角均通过逐文件复拍核对。点击任一画面查看原始帧。</p>
<input id="full" type="checkbox"><label for="full">展开四列原图，加入同材质与平面虹膜对照</label>''']
    ref='../../face-v9-lab/surface/refs/adult-face.png'
    for k,data in actors.items():
        a,b=[data['probes'][mode] for mode in ('old','bare')]
        old,new=a['geometry'],b['geometry']
        glare=data['views']['eye']['specular']
        x,y=(330,166) if k=='f1' else (337,658)
        result.append(f'''<article id="{k}"><h2>{k.upper()}</h2>
<div class="ref"><div><a href="{ref}"><svg viewBox="{x-50} {y-35} 100 59"><image href="{ref}" width="1536" height="1024"/></svg></a></div>
<p>左图取自原始合成灰模参考，放大查看眼形和高光位置。分辨率与灯光不同，仅作视觉对照。V12 固定窗口最亮点相对窗口中心移动到 {glare['bare']['peak_delta_px']} px，V11 为 {glare['old']['peak_delta_px']} px。<br>
V12 在设计平面上的端点最大偏差为 {new['max_endpoint_error_mm']:.4f} mm。59 个姿态中双眼落点间距最大为 {new['shell_max_separation_mm']:.3f} mm。</p></div>
<div class="spread"><table><tr><th>测量</th><th>V11</th><th>V12</th></tr>''')
        def row(title,x,y):
            result.append(f'<tr><td>{title}</td><td>{x}</td><td>{y}</td></tr>')
        row('中性位睑裂中央平均高度 / mm',f"{old['open_y_mean_mm']:.3f}",f"{new['open_y_mean_mm']:.3f}")
        row('闭眼上、下睑缘 Y 间距范围 / mm',*(' – '.join(f'{v:.4f}' for v in s['tolerance_mm']) for s in (old,new)))
        row('闭眼睑缘 Z 向距离均方根 / mm',f"{old['gap_z_rms_mm']:.3f}",f"{new['gap_z_rms_mm']:.3f}")
        for name,title in [('detail_detail','睫毛与泪线内部'),('globe_detail','眼球与睫毛泪线'),
                           ('skin_detail','皮肤与睫毛泪线'),('skin_globe','皮肤与眼球'),
                           ('skin_brow','皮肤与眉毛'),('brow_brow','眉毛内部'),('skin_skin','皮肤内部')]:
            row(title+'相交三角对峰值',a['contact']['counts'][name],b['contact']['counts'][name])
        row('正视高亮像素数',glare['old']['over180'],glare['bare']['over180'])
        result.append('</table></div>')
        for shot,title in SHOTS.items():
            view=data['views'][shot]
            result.append(f"<h3>{title}</h3><div class=pair>")
            for mode,label in LABELS.items():
                path=f'study/{k}/{mode}/frames/{shot}.png'
                cls=' class="more"' if mode in ('flat','geometry') else ''
                result.append(f'<figure{cls}><a href="{path}"><img loading="lazy" src="{path}" alt="{k} {title} {label}"></a><figcaption>{label}</figcaption></figure>')
            result.append(f"</div><small>V12 折射与平面虹膜相差超过 3 个色阶的像素数为 {view['refraction_over3']}，最大通道差为 {view['peak_delta']:.0f}。</small>")
        result.append('</article>')
    result.append('''<article id="methods"><h2>测量方法与边界</h2>
<p>几何测量直接回读 GLB。用眼球后半球拟合球心，用前极环 64 个顶点的均值确定轴线。双眼朝向头部局部坐标前方 1.30 m 平面上的共同目标，表情和口型带有小幅预设偏移。比较中性位和 13 个形变端点与设计目标的距离，再检查 30 个关键帧与相邻中点的双眼落点间距。V11 在着色器中单独偏移瞳孔，物理轴间距不能作为其注视误差。该项只验证模型实现，未测真人视线。</p>
<p>闭眼取 2.40 s，半闭取 2.345 s。各眼沿横向中央 14 mm 取 57 对睑缘点。深度差和高度差分别报告，任一投影吻合都不能证明三维密合。检查发型版本和无发版本的眼部网格、索引、时序与形变完全相同，再读取同一批 59 个姿态的三角形穿越峰值。皮肤与眼球交接、眉根和睫毛仍有相交，不能推断连续动作全程没有穿插。</p>
<p>亮点使用固定的 371 × 193 像素窗口，取 8 位显示 RGB 加权亮度超过 180 的像素，坐标向右和向下为正。图中亮点与反射强度受光源影响。平面虹膜只关闭屈折位移，比较全幅任一通道差超过 3 的像素。F1 闭眼仍有轻微漏出，M1 睑缘前后仍有错位。近看可见睫毛间距规律、内眼角分界与眉片锯齿。</p>
</article></html>''')
    return '\n'.join(result).encode()


def main():
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    work=args.work.resolve()
    root=work/'face-v12-lab/eye'
    ref=digest(work/'face-v9-lab/surface/refs/adult-face.png')
    require(ref==PLAN['plate_sha256'],'Changed reference plate')
    actors={k:inspect(work,k,study(work,k,args.write)) for k in CENTERS}
    save(root/'report.json',dict(actors=actors,reference=ref),args.write)
    record(root/'index.html',gallery(actors),args.write)


if __name__=='__main__':
    main()
