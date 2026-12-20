"""AGE V13 ocular shape, motion and wet-surface review. Verify by default."""
from argparse import ArgumentParser
from pathlib import Path
import json
import numpy as np
from bake import WORK,call
from face_v8_eyes import UPPER,LOWER,curve
from face_v9_surface_review import record
from face_v10 import render,save
from face_v10_check import readback
from face_v11 import TARGETS
from face_v11_eye import socket
from face_v11_eye_review import camera
from face_v12_eye import CHART,FLAT
from face_v12_eye_review import SHOTS,contact,reflection
from face_v12_projection import PLAN
from mv_measure import digest,read_json,rgb
from nose_v5_mesh import parse,channel,repack
from verify import require

LABELS={'old':'V12 无发','shape':'仅改面部基底','geometry':'V13 几何 × V12 材质',
        'eyes':'加入新瞳孔','flat':'V13 平面虹膜','bare':'V13 无发'}


def measure(blob,k,settings):
    """Read the ocular axes from the registered shell on any clip."""
    chart=CHART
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
    return dict(poses=len(moments),tolerance_mm=[round(float(v),6) for v in (contact[:,1].min(),contact[:,1].max())],
                gap_z_rms_mm=round(float(np.mean(contact[:,2]**2)**.5),6),
                gap_z_peak_mm=round(float(abs(contact[:,2]).max()),6),
                open_y_mean_mm=round(float(np.mean(np.array(opening)[:,1])),6),
                shell_rest_separation_mm=round(float(spread[0]),6),
                shell_max_separation_mm=round(float(spread.max()),6),
                max_endpoint_error_mm=round(float(error.max()),6))

def flat(blob):
    d,b=parse(blob)
    p=d['meshes'][0]['primitives'][0]
    attr=p['attributes']['TEXCOORD_0']
    uv=channel(d,b,attr).copy()
    mask=(abs(uv-CHART)<.031).all(1)
    require(mask.sum()==7168 and not ((abs(uv-FLAT)<.031).all(1)).any(),'Wrong optical atlas')
    uv[mask]+=(FLAT-CHART).astype(uv.dtype)
    return repack(d,b,{attr:uv})


def study(work,k,write):
    lab=work/'face-v13-lab'
    src=lab/'actors'/k
    root=lab/'eye/study'/k
    name=k+'.glb'
    exe=lab/'runtime/age-asset.exe'
    prior=work/'face-v12-lab/eye/study'/k/'bare/frames'
    require(digest(exe)==PLAN['age12_sha256'],'V13 renderer changed')
    cfg=camera(work,k)
    cfg['shots'].extend(dict(cfg['shots'][0],name=shot,time=time) for shot,time in
                         [('half',2.345),('down',5.25),('up',5.70),('smile',3.)])
    recipe=read_json(src/'build.json')
    assets=recipe['assets']
    require(len({assets[m]['material'] for m in ('old','shape','geometry')})==1 and
            len({assets[m]['geometry'] for m in ('geometry','eyes','bare')})==1,'Changed controls')
    report={}
    for mode in LABELS:
        dest=root/mode
        key='bare' if mode=='flat' else mode
        file=src/key/name
        require(digest(file)==assets[key]['sha256'],'Changed head '+key)
        raw=flat(file.read_bytes()) if mode=='flat' else file.read_bytes()
        record(dest/name,raw,write)
        record(dest/'stage.age3d.at',(src/'bare/stage.age3d.at').read_bytes(),write)
        progress=dest/'frames/report.json'
        if write and progress.exists() and read_json(progress).get('status')=='pending':
            call(exe,dest,'check','portrait.age3d.at',dest/'frames','--ssaa',2)
        cap=render(exe,dest,cfg,write)
        if mode=='old':
            for view in SHOTS:
                require(cap['png'][view]==digest(prior/(view+'.png')),'V12 GPU replay changed')
        report[mode]=cap
        print(k,mode,cap['backend'],flush=True)
    require(len({v['world'] for v in report.values()})==1,'Changed AGE lights or camera')
    return report


def inspect(work,k,captures):
    lab=work/'face-v13-lab/eye'
    root=lab/'study'/k
    probes={}
    for mode,version in (('old','v12'),('bare','v13')):
        blob=(root/mode/(k+'.glb')).read_bytes()
        folder=work/('face-'+version+'-lab/actors')/k
        recipe=read_json(folder/'build.json')['eye']
        source=folder/'bare'/(k+'.glb')
        require(blob==source.read_bytes(),'Unexpected bare actor')
        probes[mode]=dict(geometry=measure(blob,k,recipe),contact=contact(work,k,version))
    old,new=(probes[m]['geometry'] for m in ('old','bare'))
    require(new['poses']==59 and new['max_endpoint_error_mm']<.02 and
            new['shell_max_separation_mm']<old['shell_max_separation_mm'] and
            new['gap_z_rms_mm']<old['gap_z_rms_mm'] and new['gap_z_rms_mm']<.2,
            'Closure or pointing regression')
    counts=probes['bare']['contact']['counts']
    require(not counts['detail_detail'] and not counts['globe_detail'],'Lash or tear-film crossing')
    response={}
    for shot in SHOTS:
        frames={mode:rgb(root/mode/'frames'/(shot+'.png')).astype(float) for mode in LABELS}
        delta=abs(frames['bare']-frames['flat']).max(2)
        response[shot]=dict(refraction_over3=int((delta>3).sum()),peak_delta=float(delta.max()),
                            specular={mode:reflection(frame,k) for mode,frame in frames.items()})
    require(response['oblique']['refraction_over3']>response['eye']['refraction_over3']>10000
            and response['closed']['refraction_over3']<.002*response['eye']['refraction_over3']
            and response['closed']['specular']['bare']['over180']==0,'Refraction or blink leakage')
    require(all(response[shot]['specular']['bare']['over180']>0 for shot in ('eye','aim','oblique')),
            'No moving reflection in registered eye views')
    return dict(probes=probes,views=response,captures=captures)


def run(work,write):
    lab=work/'face-v13-lab'
    root=lab/'eye'
    ref=digest(work/'face-v9-lab/surface/refs/adult-face.png')
    require(ref==PLAN['plate_sha256'],'Reference drift')
    for folder,filename in ((root,'motion.json'),(lab/'movie','manifest.json')):
        stamp=read_json(folder/filename)
        require(stamp['sha256']==digest(folder/stamp['movie']) and
                stamp['panels_checked']==4*stamp['frames'],'Unverified video')
    captures=read_json(root/'motion.json')['captures']
    report=dict(actors={},shots=SHOTS,labels=LABELS,reference=ref,
                movie=digest(lab/'movie/manifest.json'),motion=digest(root/'motion.json'))
    for k in ('f1','m1'):
        actor=inspect(work,k,study(work,k,write))
        actor['sweep']={}
        for mode in ('v12','v13'):
            source=root/'saccade'/mode/k
            file=source/'contacts.json'
            data=read_json(file)
            require(data['source']==digest(source/(k+'.glb')) and len(data['poses'])==128 and
                    digest(source/'capture.json')==captures[mode+'/'+k] and
                    not any(data['peak_counts'][n] for n in ('skin_skin','detail_detail','globe_detail')),
                    'Stale or failed sweep')
            actor['sweep'][mode]=dict(sha256=digest(file),peak_counts=data['peak_counts'],
                                     max_separation_mm=data['max_separation_mm'])
        report['actors'][k]=actor
    save(root/'report.json',report,write)
    page=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    payload=json.dumps(report,ensure_ascii=False,allow_nan=False,separators=(',',':'))
    record(root/'index.html',page.replace('__REPORT__',payload.replace('<',r'\u003c')).encode(),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    run(args.work.resolve(),args.write)
