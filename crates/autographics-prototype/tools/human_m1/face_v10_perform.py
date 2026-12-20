"""Compile a series of 13-point expression controls to an AGE GLB morph track."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from bake import WORK,atom,call
from face_v6_donors import LANDMARKS
from face_v8_contacts import track
from face_v9_surface_review import record
from face_v10 import rig,save
from face_v10_blind import DRIVERS,motion
from face_v10_blind_drive import ExpressionField
from face_v10_check import audit
from face_v10_motion import NAMES,marks
from mv_measure import read_json,digest
from nose_v5_mesh import parse,channel,repack
from verify import require

RECIPE=Path(__file__).with_suffix('.at')
ACTION={'au12':1,'au27':0,'au43':3}


def project(action,delta,field,intensity):
    """Project onto a supported anatomical axis, preserving the closed-lid key.

    Shape amplitudes are bounded by the tested clip. Between AUs we always
    return to rest, so an eye closure cannot extrapolate a speech target.
    """
    require(type(intensity) in (float,int) and 0.<=intensity<=1.,'Invalid intensity')
    if action=='au43':
        # Smooth AST lids do not define a cleft. Use the actual closure
        # controller, with the requested intensity driving blink progress.
        return float(intensity)
    names=[k for k in marks() if 'eye' not in k]
    target=field[[LANDMARKS[k] for k in names]]
    axis=delta[[marks()[k] for k in names]]
    den=float((axis*axis).sum())
    require(den>1. and np.isfinite(target).all(),'Degenerate motion')
    return float(np.clip((axis*target).sum()/den,0.,1.)*intensity)


def compile_clip(blob,recipe,layer,train):
    require(set(recipe)=={'version','events'} and recipe['version']==10 and
            isinstance(recipe['events'],list) and 1<=len(recipe['events'])<=64,'Invalid performance')
    d,b=parse(blob)
    mesh=d['meshes'][0]
    pr=mesh['primitives'][0]
    require(mesh['extras']['targetNames']==list(NAMES),'Incompatible expression rig')
    r,w=d['animations'][0]['samplers']
    require(r['input']==w['input'] and w.get('interpolation','LINEAR')=='LINEAR','Unexpected sampler')
    events=recipe['events']
    times=np.arange(2*len(events)+1,dtype='<f4')*.55
    weights=np.zeros((len(times),len(NAMES)),dtype='<f4')
    steps=[]
    for j,event in enumerate(events):
        require(isinstance(event,dict) and set(event)=={'action','intensity','controls'} and
                event['action'] in ACTION,'Unknown action or controls')
        name=event['action']
        controls=event['controls']
        if controls=='training_median':
            controls={k:train[name][k] for k in DRIVERS}
        require(isinstance(controls,dict),'Expected named guides')
        field=layer(name,controls)
        index=ACTION[name]
        axis=channel(d,b,pr['targets'][index]['POSITION']).astype(float)*1000.
        strength=project(name,axis,field,event['intensity'])
        weights[2*j+1,index]=strength
        steps.append(dict(action=name,target=NAMES[index],weight=strength,time=float(times[2*j+1])))
    streams={r['input']:times[:,None],w['output']:weights.reshape(-1,1),
             r['output']:np.tile(channel(d,b,r['output'])[0],(len(times),1))}
    out=repack(d,b,streams)
    live,values=track(*parse(out),len(NAMES))
    require(np.array_equal(live,times) and np.array_equal(values,weights),'Track lost on export')
    return out,steps


def run(work,actor,recipe,output,write):
    lab=work/'face-v10-lab'
    src=lab/'actors'/actor
    name=actor+'.glb'
    engine=lab/'runtime/age-asset.exe'
    check=read_json(src/'model.json')
    require(check['glb']==digest(src/name),'Source drift')
    blob,steps=compile_clip((src/name).read_bytes(),read_json(recipe),ExpressionField(lab/'blind'),
                            motion(lab/'blind'))
    record(output/name,blob,write)
    record(output/'stage.age3d.at',(src/'stage.age3d.at').read_bytes(),write)
    cfg=rig(work,actor)
    first=cfg['shots'][0]
    cfg['shots']=[first]+[dict(first,name='pose'+str(i),time=s['time']) for i,s in enumerate(steps)]
    if write and not (output/'perform.age3d.at').exists():
        atom(engine,output,'perform',cfg)
    require(read_json(output/'perform.json')==cfg,'Performance drift')
    dst=output/'frames'
    if write and not (dst/'report.json').exists():
        call(engine,output,'check','perform.age3d.at',dst,'--ssaa',2)
    report=read_json(dst/'report.json')
    require(report['passed'] and len(report['shots'])==len(cfg['shots']),'Playback failed')
    tracks={s['name']:digest(dst/s['file']) for s in report['shots']}
    for i,s in enumerate(steps):
        if s['weight']>.1:
            require(tracks['pose'+str(i)]!=tracks['front'],'Inert pose')
    result=dict(recipe=digest(recipe),source=check['glb'],output=digest(output/name),steps=steps,
                engine=digest(engine),png=tracks,world=digest(output/'perform.age3d.at'))
    save(output/'performance.json',result,write)
    template=work/'face-v9-lab/surface/after'/name
    contact=audit(blob,actor,template.read_bytes(),performance=True)
    require(not any(contact['oral']['peak_counts'].values()),'Performance mouth intersection')
    for part in ['oral','orbital']:
        status=contact[part]
        require(not status['peak_counts']['skin_skin'] and not status['degenerate']
                and not any(status['peak_flips'].values()),'Performance topology regression')
    save(output/'contact.json',contact,write)
    print(actor,steps,flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--actor',choices=('f1','m1'),required=True)
    cli.add_argument('--recipe',type=Path,default=RECIPE)
    cli.add_argument('--out',type=Path)
    cli.add_argument('--write',action='store_true')
    a=cli.parse_args()
    base=a.work.resolve()
    run(base,a.actor,a.recipe,(a.out or base/'face-v10-lab/perform'/a.actor).resolve(),a.write)
