"""Reproducible V10 actor bake / contact audit / AGE captures. Verify by default."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import json

from bake import WORK,atom,call,shot
from face_v8_compare import bases
from face_v8_whole import scene
from face_v9_inputs import ACTORS
from face_v9_surface_review import record
from face_v10_blind import motion
from face_v10_model import bake
from face_v10_hair import bake as hair
from face_v10_check import audit
from mv_measure import digest,read_json
from nose_views import CENTRES
from verify import require

REAL={p[4:7]:p for p in ACTORS}
PEOPLE={**bases(),**{k:ACTORS[p] for k,p in REAL.items()}}
EXTRA=dict(gaze=4.2,down=5.25,up=5.70,round_o=6.50,wide_i=6.8,closed_m=7.39)


def save(file,data,write):
    record(file,(json.dumps(data,ensure_ascii=False,sort_keys=True,allow_nan=False,indent=2)+'\n').encode(),write)


def sources(old,key):
    actor=PEOPLE[key]
    name=actor if key in REAL else key
    if key in REAL:
        folder=old/'native'/REAL[key]
        sha=read_json(folder/'report.json')['model']
        frames=folder/'frames'
    else:
        folder=old/'surface/after'
        sha=read_json(old/'surface/surface.json')['cases'][key]['glb_sha256']
        frames=old/'surface/whole/after'/key
    path=folder/(name+'.glb')
    require(digest(path)==sha,'V9 source drift')
    template=old/'surface/after'/(name+'.glb')
    require(digest(template)==read_json(old/'surface/surface.json')['cases'][name]['glb_sha256'],'Template drift')
    return actor,path,template,frames


def make(dest,key,source,template,lab):
    actor=PEOPLE[key]
    base,stats=bake(source.read_bytes(),actor,template.read_bytes(),motion(lab/'blind'))
    record(dest/'base.glb',base,True)
    final,stats['hair']=hair(base,actor)
    record(dest/(actor+'.glb'),final,True)
    record(dest/'stage.age3d.at',(source.parent/'stage.age3d.at').read_bytes(),True)
    stats.update(source=digest(source),template=digest(template),base=digest(dest/'base.glb'),
                 glb=digest(dest/(actor+'.glb')),train=digest(lab/'blind/motion.json'))
    save(dest/'model.json',stats,True)
    return stats


def rig(work,key):
    actor=PEOPLE[key]
    cfg=scene(work/'face-v8-review',key if key not in REAL else actor)
    cfg['entities'][1]['asset']['source']=actor+'.glb'
    for name,t in EXTRA.items():
        cfg['shots'].append(dict(cfg['shots'][0],name=name,time=t))
    x,y,z=CENTRES[actor]
    for name,angle in [('portrait',0),('turn',36),('side',90)]:
        cfg['shots'].append(dict(shot(name,angle,0,[x,y+.035,z-.096],1.35,14.4,0.),subjects=[actor]))
    return cfg


def render(exe,dest,cfg,write,*,masks=False):
    name='portrait.age3d.at'
    if write and not (dest/name).exists():
        atom(exe,dest,'portrait',cfg)
    require(read_json(dest/'portrait.json')==cfg,'Camera drift')
    frames=dest/'frames'
    if write and not (frames/'report.json').exists():
        call(exe,dest,'check',name,frames,'--ssaa',2,*(['--masks','subjects'] if masks else []))
    live=call(exe,dest,'validate',name)
    report=read_json(frames/'report.json')
    require(live['passed'] and report['passed'] and live['stats']==report['stats'] and
            report['ssaa']==2 and report['size']==[1024,1024] and
            len(report['shots'])==len(cfg['shots']),'AGE validation failed')
    png={}
    for obs,req in zip(report['shots'],cfg['shots']):
        n=req['name']
        require(obs['name']==n and obs['file']==n+'.png' and not obs['inspection']['failures']
                and obs['subjects'][req['subjects'][0]]>0,'Bad render '+n)
        png[n]=digest(frames/obs['file'])
    require(len(set(png.values()))==len(png),'Duplicate camera or inert animation')
    evidence=dict(png=png,renderer=digest(exe),world=digest(dest/name),report=digest(frames/'report.json'),
                  source=digest(dest/cfg['entities'][1]['asset']['source']),
                  adapter=report['adapter'],backend=report['backend'])
    save(dest/'capture.json',evidence,write)
    return evidence


def process(work,key,step,exe):
    lab=work/'face-v10-lab'
    dest=lab/'actors'/key
    actor,src,ref,_=sources(work/'face-v9-lab',key)
    print(step,key,flush=True)
    if step=='bake':
        make(dest,key,src,ref,lab)
        return
    model=read_json(dest/'model.json')
    path=dest/(actor+'.glb')
    require(model['source']==digest(src) and model['glb']==digest(path) and model['base']==digest(dest/'base.glb')
            and model['train']==digest(lab/'blind/motion.json') and model['template']==digest(ref),'Data drift')
    if step=='audit':
        data=audit(path.read_bytes(),actor,ref.read_bytes())
        data['glb']=digest(path)
        save(dest/'contact.json',data,True)
    if step in ('render','verify'):
        render(exe,dest,rig(work,key),step=='render')
    if step in ('audit','verify'):
        test=read_json(dest/'contact.json')
        require(test['glb']==model['glb'] and not any(test['oral']['peak_counts'].values()),'Mouth contact '+key)
        for r in ('oral','orbital'):
            require(not test[r]['degenerate'] and not any(test[r]['peak_flips'].values()) and
                    not test[r]['peak_counts']['skin_skin'],'Invalid triangles '+key)
        require(all(0.<lo<=hi<.26 for lo,hi in test['closed_mm'].values()),'Closure drift')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--exe',type=Path)
    cli.add_argument('--step',choices=['bake','audit','render','verify'],default='verify')
    cli.add_argument('--workers',type=int,choices=range(1,5),default=2)
    cli.add_argument('--keys',nargs='+',choices=PEOPLE,default=list(PEOPLE))
    args=cli.parse_args()
    work=args.work.resolve()
    engine=(args.exe or work/'face-v10-lab/runtime/age-asset.exe').resolve()
    with ProcessPoolExecutor(max_workers=args.workers) as pool:
        tasks=[pool.submit(process,work,k,args.step,engine) for k in args.keys]
        for task in tasks:
            task.result()
