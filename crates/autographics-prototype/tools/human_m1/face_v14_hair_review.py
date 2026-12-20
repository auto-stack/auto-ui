"""Run the fixed V13 skull with both V14 levels; compare jitter error against SSAA 2."""
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import numpy as np

from bake import call,shot,atom
from face_v9_surface_review import record
from face_v10 import save
from face_v11_runtime import face_rows
from face_v12_hair_review import PART,VIEWS,measure
from face_v13_hair_review import ear,options,capture,retry_incomplete
from face_v12_runtime import atlas
from face_v14_hair import bake
from mv_measure import digest,read_json,rgb
from verify import require


SPEC=read_json(Path(__file__).with_name('face_v14.at'))
BASE=SPEC['actors']
COUNT=13
# 13 subpixel phases over three pixels, tested in two locked V13 views.
STEP=.25
WINDOWS={'f1':dict(edge=[291,267,736,375],part=[460,88,615,275],
                   taper=[335,368,486,552],ear=[465,347,673,490]),
         'm1':dict(edge=[304,275,755,409],part=[485,88,693,296],
                   taper=[349,365,482,533],ear=[485,338,668,476])}


def controls(work,k):
    lab=work/'face-v13-lab'
    folder=lab/'actors'/k
    rig=folder/'bare/portrait.json'
    stage=folder/'bare/stage.age3d.at'
    bare=folder/'bare'/(k+'.glb')
    styled=folder/'styled'/(k+'.glb')
    exe=lab/'runtime/age-asset.exe'
    require((digest(bare),digest(styled),digest(rig))==tuple(BASE[k][m] for m in ('bare','styled','rig')),
            'V13 inputs changed')
    require(digest(exe)==SPEC['age14_sha256'] and digest(stage)==SPEC['stage_sha256'],'V13 studio drift')
    cfg=read_json(rig)
    cfg['shots']=[s for s in cfg['shots'] if s['name'] in VIEWS]
    require(len(cfg['shots'])==len(VIEWS),'Missing V13 camera')
    return exe,folder,stage.read_bytes(),bare.read_bytes(),cfg


def sweep_shots(cfg):
    shots=[]
    for view in ('front','side'):
        src=next(s for s in cfg['shots'] if s['name']==view)
        target,eye=map(np.array,(src['target'],src['eye']))
        r=np.cross(target-eye,[0.,1.,0.])
        depth=float(np.linalg.norm(target-eye))
        scale=2.*depth*np.tan(np.radians(src['fov']*.5))/cfg['width']
        right=r/np.linalg.norm(r)
        # Move in the image plane. At the target, the projected translation
        # has the specified magnitude. All cameras have zero pitch.
        direction=.8*right+np.array([0.,.6,0.])
        for i in range(COUNT):
            delta=direction*scale*(i-COUNT//2)*STEP
            shots.append(dict(src,name=f'{view}_{i:02}',eye=(eye+delta).tolist(),target=(target+delta).tolist()))
    return dict(cfg,shots=shots)


def jitter(raw,ssaa):
    # Temporal residual excludes the intended, smoothly moving edge by
    # subtracting the paired supersampled image before differencing.
    require(raw.shape==ssaa.shape and len(raw)==COUNT,'Motion mismatch')
    residual=raw-ssaa
    delta=np.diff(residual,axis=0)
    return dict(mae=float(abs(residual).mean()),rmse=float(np.mean(delta**2)**.5),
                p99=float(np.quantile(abs(delta),.99)),over12=float((abs(delta)>12.).mean()),
                contrast=float(ssaa.std()),ssaa_step=float(np.diff(ssaa,axis=0).std()))


def sweep(exe,dest,k,rig,write,replay):
    cfg=sweep_shots(rig)
    world='glide.age3d.at'
    if write and not (dest/world).exists():
        atom(exe,dest,'glide',cfg)
    require(read_json(dest/'glide.json')==cfg,'Incorrect phases')
    report=dict(scene=digest(dest/world),frames={},windows={})
    for mode,extra in (('native',[]),('aa',['--ssaa',2])):
        folder=dest/mode
        log=folder/'report.json'
        def take(path):
            return retry_incomplete(lambda:call(exe,dest,'check',world,path,*extra),path/'report.json')
        if write and (not log.is_file() or read_json(log)==dict(status='pending',passed=False)):
            take(folder)
        info=read_json(log)
        require(info['passed'] and info['size']==[1024,1024] and info['ssaa']==(1 if not extra else 2)
                and [s['name'] for s in info['shots']]==[s['name'] for s in cfg['shots']],'Motion report mismatch')
        def checks(path,metadata):
            return {s['name']:digest(path/s['file']) for s in metadata['shots']}
        hashes=checks(folder,info)
        require(len(set(hashes.values()))==2*COUNT,'Stationary camera')
        if replay:
            with TemporaryDirectory(dir=dest) as d:
                tmp=Path(d)/'frames'
                require(checks(tmp,take(tmp))==hashes,'Sweep drift')
        report['frames'][mode]=hashes
    for view in ('front','side'):
        windows={n:bounds for n,bounds in WINDOWS[k].items() if (n in ('edge','part'))==(view=='front')}
        def read(mode):
            arrays={n:[] for n in windows}
            for i in range(COUNT):
                im=rgb(dest/mode/f'{view}_{i:02}.png')
                for n,(x,y,b,c) in windows.items():
                    arrays[n].append(im[y:c,x:b].astype(float)@[.2126,.7152,.0722])
            return arrays
        raw,aa=read('native'),read('aa')
        for name,box in windows.items():
            report['windows'][name]=dict(box=box,**jitter(np.stack(raw[name]),np.stack(aa[name])))
    return report


def examine(work,k,write,replay):
    exe,base,stage,bare,cfg=controls(work,k)
    aim=next(s for s in cfg['shots'] if s['name']=='side')
    for name,a in [('opposite',-90.),('rear',123.)]:
        cfg['shots'].append(dict(shot(name,a,0,np.array(aim['target']),1.35,aim['fov']),subjects=[k]))
    root=work/'face-v14-lab/hair'/k
    results=dict(renderer=digest(exe),source=BASE[k]['bare'],part_x=PART[k])
    maps=[]
    for m in ('bare','styled','full','medium'):
        if m in ('full','medium'):
            model,stats=bake(bare,k,level=m)
            maps.append(atlas(model))
        else:
            model=(base/m/(k+'.glb')).read_bytes()
            stats=read_json(base/'build.json')['hair'] if m=='styled' else {}
        if m!='bare':
            face_rows(bare,model)
        out=root/m
        rec=capture(exe,out,k,model,stage,cfg,write,replay)
        if m in ('bare','styled'):
            old=read_json(base/m/'capture.json')
            require(old['source']==rec['source'] and old['renderer']==rec['renderer'] and
                    all(old['png'][s]==rec['png'][s] for s in VIEWS),'V13 split camera mismatch')
        row=dict(capture=rec,mesh=stats)
        if m=='bare':
            side=rgb(out/'frames/side.png')
            left=rgb(out/'frames/left.png')
        else:
            row.update(measure(out/'frames',left,PART[k]))
            row.update(ear=ear(rgb(out/'frames/side.png'),side,k))
            print(k,m,row['part_px'],row['ear'],flush=True)
        if m in ('styled','full'):
            row['sweep']=sweep(exe,out,k,cfg,write,replay)
            print(k,m,{n:round(r['rmse'],3) for n,r in row['sweep']['windows'].items()},flush=True)
        results[m]=row
    require(maps[0]==maps[1] and len({results[m]['capture']['world']
            for m in ('bare','styled','full','medium')})==1,'Hair atlas or camera drift')
    require(results['styled']['sweep']['scene']==results['full']['sweep']['scene'],'Jitter scene drift')
    results['maps']=maps[0]
    return results


def review(work,write,replay):
    out=work/'face-v14-lab/hair'
    results={k:examine(work,k,write,replay) for k in BASE}
    save(out/'measurements.json',results,write)
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    html=template.replace('__DATA__',json.dumps(results,allow_nan=False))
    record(out/'index.html',html.encode(),write)


if __name__=='__main__':
    args=options()
    review(args.work.resolve(),args.write,args.replay)
