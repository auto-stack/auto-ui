"""Independent AGE closeups for registered F1/M1. Write once, verify by default."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from bake import WORK,shot
from face_v8_eyes import UPPER,LOWER,curve
from face_v9_surface_review import record
from face_v10 import rig,render,save
from face_v10_check import readback
from face_v10_model import CENTRES
from face_v10_motion import NAMES
from face_v11 import TARGETS,inputs,swap_geometry,confirm_track
from face_v11_eye import bake
from mv_measure import rgb
from verify import require

VIEWS=(('eye',0,0.),('oblique',45,0.),('closed',0,2.4),('aim',0,4.2))
CENTERS=dict(f1=(510,496),m1=(530,455))
LABELS=dict(old='V10 无发',geometry='仅改眼周几何',flat='V11 眼部 · 平面虹膜',
            ocular='V11 眼部 · 折射',bare='V11 无发 · 全部改动')


def camera(work,k):
    cfg=rig(work,k)
    x,y,z=CENTRES[k]
    center=[x+.030,y+.036,z-.010]
    cfg['shots']=[dict(shot(name,angle,0,center,.27,10.4,at),subjects=[k])
                  for name,angle,at in VIEWS]
    return cfg


def samples(frame,k):
    # Fixed 1024 px projection and regions in display space. The patches
    # include skin and lashes. They do not estimate physical reflectance.
    x,y=CENTERS[k]
    luma=frame@np.array([.2126,.7152,.0722])
    field=luma[y-69:y+70,x-184:x+185]
    lower=luma[y+100:y+140,x-119:x+120]
    medial=luma[y-57:y+58,x-164:x-115]
    return dict(center=[x,y],field_pixels=field.size,bright_gt180=int((field>180).sum()),
                field_p99=round(float(np.percentile(field,99)),3),
                medial_p99=round(float(np.percentile(medial,99)),3),
                lower_p99=round(float(np.percentile(lower,99)),3))


def closure(blob,k,names):
    p,m,_,(t,w)=readback(blob,k,names=names)
    key=np.argmin(abs(t-2.4))
    require(abs(t[key]-2.4)<1.e-4,'Missing blink')
    blink=p+np.einsum('i,ijk->jk',w[key],m)
    gaps=[]
    for side in (-1,1):
        pivot=np.mean(p[LOWER[side],0])
        coords=(blink-[pivot,0.,0.])*[side,1.,1.]
        xx=np.linspace(-7.,7.,57)
        gaps.extend(curve(coords,UPPER[side],xx)[:,1]-curve(coords,LOWER[side],xx)[:,1])
    require(0.<min(gaps)<max(gaps)<.2,'Central eyelids failed contact tolerance')
    return [round(float(x),6) for x in (min(gaps),max(gaps))]


def study(work,root,k,exe,write):
    prior=inputs(work,k)
    old=(prior/'base.glb').read_bytes()
    ocular,_=bake(old,k)
    flat,_=bake(old,k,planar=True)
    bare=(work/'face-v11-lab/actors'/k/'bare'/(k+'.glb')).read_bytes()
    confirm_track(old,bare,k)
    blobs=dict(old=old,geometry=swap_geometry(old,ocular),ocular=ocular,flat=flat,bare=bare)
    report={}
    for name in LABELS:
        blob=blobs[name]
        dest=root/k/name
        record(dest/(k+'.glb'),blob,write)
        record(dest/'stage.age3d.at',(prior/'stage.age3d.at').read_bytes(),write)
        capture=render(exe,dest,camera(work,k),write)
        neutral=rgb(dest/'frames/eye.png')
        report[name]=dict(capture=capture,neutral=samples(neutral,k),
                          gap_mm=closure(blob,k,TARGETS if name=='bare' else NAMES))
        print(k,name,report[name]['neutral'],report[name]['gap_mm'],flush=True)
    def frame(mode,view):
        return rgb(root/k/mode/'frames'/(view+'.png')).astype(float)
    parallax={}
    for view,_,_ in VIEWS:
        delta=abs(frame('ocular',view)-frame('flat',view)).max(2)
        parallax[view]=int((delta>3.).sum())
    require(parallax['oblique']>parallax['eye'] and parallax['closed']<10,
            'Invalid view-dependent refraction or incomplete blink')
    return dict(modes=report,refraction_pixels_gt3=parallax)


def gallery(data):
    body=['<!doctype html><html lang="zh-CN"><meta charset="utf-8"><title>AGE V11 眼部对照</title>',
          '<style>body{font:16px system-ui;background:#171921;color:#ddd;margin:2em}a{color:#bedaf5}p{max-width:68em;line-height:1.7}section{display:flex;gap:.6em}figure{flex:1;margin:0}img{width:100%;display:block}figcaption{padding:.45em 0}</style>',
          '<h1>AGE V11 · 眼部对照</h1>',
          '<p>相机距目标 270 mm，视场角 10.4°。同一引擎、灯光与舞台，全部无发。点击查看 1024 × 1024 原图。前四列只改动眼周，最后一列包含 V11 的皮肤和唇颏。</p>',
          '<p>亮像素计数取正视图固定 369 × 139 像素区域，按 8 位 RGB 显示亮度加权值大于 180 统计。闭眼残差取左右各 57 个中央睑缘采样点。两项均无法衡量真人相似度，闭眼仍可见睫毛交叠。<a href="report.json">查看记录</a></p>']
    for k,rows in data.items():
        modes=rows['modes']
        body.append('<h2>'+k.upper()+'</h2>')
        for (view,_,_),title in zip(VIEWS,['正视','侧视 45°','闭眼','视线偏转']):
            body.append('<h3>'+title+'</h3><section>')
            for name,label in LABELS.items():
                path=f'{k}/{name}/frames/{view}.png'
                values=modes[name]
                note=''
                if view=='eye':
                    note=f" · {values['neutral']['bright_gt180']} px"
                elif view=='closed':
                    note=f" · 最大间距 {values['gap_mm'][1]:.3f} mm"
                body.append(f'<figure><a href="{path}"><img src="{path}" alt="{label}"></a><figcaption>{label}{note}</figcaption></figure>')
            body.append('</section>')
    return '\n'.join(body+['</html>']).encode()


def main():
    parser=ArgumentParser()
    parser.add_argument('--work',type=Path,default=WORK)
    parser.add_argument('--write',action='store_true')
    args=parser.parse_args()
    work=args.work.resolve()
    root=work/'face-v11-lab/eye/study'
    exe=work/'face-v11-lab/runtime/age-asset.exe'
    data={k:study(work,root,k,exe,args.write) for k in CENTERS}
    save(root/'report.json',data,args.write)
    record(root/'index.html',gallery(data),args.write)


if __name__=='__main__':
    main()
