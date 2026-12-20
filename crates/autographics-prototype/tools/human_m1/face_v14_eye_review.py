"""AGE V14 ocular shape, motion and wet-surface review. Verify by default."""
from argparse import ArgumentParser
from pathlib import Path
import json
import numpy as np
from bake import WORK,call
from face_v10_check import readback
from face_v14_eye_motion import START,END,keys,source as recorded,SCRIPT,PATH
from face_v9_surface_review import record
from face_v10 import render,save
from face_v13_eye_review import measure,flat
from face_v11 import TARGETS
from face_v11_eye import socket
from face_v11_eye_review import camera
from face_v12_eye import CHART
from face_v12_eye_review import SHOTS,contact,reflection
from face_v12_projection import PLAN
from mv_measure import digest,read_json,rgb
from nose_v5_mesh import parse,channel
from verify import require

LABELS={'old':'V13 无发','shape':'仅改面部基底','geometry':'V14 几何 × V13 材质',
        'eyes':'新瞳孔与睫毛','flat':'V14 平面虹膜','bare':'V14 无发'}


def study(work,k,write):
    lab=work/'face-v14-lab'
    src=lab/'actors'/k
    root=lab/'eye/study'/k
    name=k+'.glb'
    exe=lab/'runtime/age-asset.exe'
    prior=work/'face-v13-lab/eye/study'/k/'bare/frames'
    require(digest(exe)==PLAN['age12_sha256'],'V14 renderer changed')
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
                require(cap['png'][view]==digest(prior/(view+'.png')),'V13 GPU replay changed')
        report[mode]=cap
        print(k,mode,cap['backend'],flush=True)
    require(len({v['world'] for v in report.values()})==1,'Changed AGE lights or camera')
    return report


def inspect(work,k,captures):
    lab=work/'face-v14-lab/eye'
    root=lab/'study'/k
    probes={}
    for mode,version in (('old','v13'),('bare','v14')):
        blob=(root/mode/(k+'.glb')).read_bytes()
        folder=work/('face-'+version+'-lab/actors')/k
        recipe=read_json(folder/'build.json')['eye']
        source=folder/'bare'/(k+'.glb')
        require(blob==source.read_bytes(),'Unexpected bare actor')
        probes[mode]=dict(geometry=measure(blob,k,recipe),contact=contact(work,k,version))
    old,new=(probes[m]['geometry'] for m in ('old','bare'))
    require(new['poses']==59 and new['max_endpoint_error_mm']<.02 and
            abs(new['shell_max_separation_mm']-old['shell_max_separation_mm'])<.03 and
            new['gap_z_rms_mm']<old['gap_z_rms_mm'] and new['gap_z_rms_mm']<.04,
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


def tracking(blob,k,trajectory):
    """Reconstruct cyclopean aim from both actual globe poles in the delivered clip."""
    p,m,f,(t,w)=readback(blob,k,names=TARGETS)
    d,b=parse(blob)
    uv=channel(d,b,d['meshes'][0]['primitives'][0]['attributes']['TEXCOORD_0'])
    eye=(abs(uv-CHART)<.031).all(1)
    centres=[]
    hits=[]
    for side in (-1,1):
        ball=eye&(p[:,0]*side>0.)
        c,_=socket(p[ball])
        ids=ball&(p[:,2]>c[2])&(np.linalg.norm(uv-CHART,axis=1)<2.e-5)
        require(ids.sum()==64,'Ocular pole drift')
        ray=p[ids].mean(0)-c+w@m[:,ids].mean(1)
        centres.append(c)
        hits.append(ray*(1300./ray[:,2:]))
    look=np.degrees(np.arctan(np.mean(hits,axis=0)[:,:2]/1300.))
    prediction=look[START:END]-look[0]
    reference=np.asarray(trajectory['design_deg'])
    delta=np.linalg.norm(prediction-reference,axis=1)
    require(np.isfinite(delta).all() and delta.max()<.25,'Gaze projection drift')
    return dict(peak_deg=float(delta.max()),rms_deg=float(np.mean(delta**2)**.5),
                projected_deg=prediction.round(6).tolist())


def run(work,write):
    lab=work/'face-v14-lab'
    root=lab/'eye'
    ref=digest(work/'face-v9-lab/surface/refs/adult-face.png')
    require(ref==PLAN['plate_sha256'],'Reference drift')
    for folder,filename in ((root,'motion.json'),(lab/'movie','manifest.json')):
        stamp=read_json(folder/filename)
        require(stamp['sha256']==digest(folder/stamp['movie']) and
                stamp['panels_checked']==4*stamp['frames'],'Unverified video')
    captures=read_json(root/'motion.json')['captures']
    trace=read_json(root/'trajectory.json')
    original=keys(recorded(work))[2]
    require(trace==dict(**original,source=digest(lab/PATH),config=digest(SCRIPT)),'Changed tracker trace')
    report=dict(actors={},shots=SHOTS,labels=LABELS,reference=ref,trajectory=trace,
                movie=digest(lab/'movie/manifest.json'),motion=digest(root/'motion.json'))
    for k in ('f1','m1'):
        actor=inspect(work,k,study(work,k,write))
        actor['sweep']={}
        for mode in ('v13','v14'):
            source=root/'saccade'/mode/k
            file=source/'contacts.json'
            data=read_json(file)
            require(data['source']==digest(source/(k+'.glb')) and len(data['poses'])==128 and
                    digest(source/'capture.json')==captures[mode+'/'+k] and
                    not any(data['peak_counts'][n] for n in ('skin_skin','detail_detail','globe_detail')),
                    'Stale or failed sweep')
            trace_check=tracking((source/(k+'.glb')).read_bytes(),k,trace)
            actor['sweep'][mode]=dict(sha256=digest(file),peak_counts=data['peak_counts'],tracking=trace_check,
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
