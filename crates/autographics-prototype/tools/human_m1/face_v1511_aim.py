"""Discrete physical fixation targets. Targets are not video or unobserved motion labels."""
from argparse import ArgumentParser
from hashlib import sha256
import numpy as np

from bake import WORK
from face_v6_model import rotate
from face_v9_surface_review import record
from face_v10 import save
from face_v10_motion import marks
from face_v152_capture import source,run_view
from face_v152_runtime import seal
from face_v153 import scene
from face_v154 import PLAN as REFS
from face_v159_sequence import append
from face_v159_transfer import geometry
from face_v1510_base import decode
from face_v1510_tissue import Driver
from face_v1511 import ROOT,ACTORS,load
from face_v1511_play import compile_clip
import face_v1511_gaze as gaze
from mv_measure import read_json,digest
from nose_v5_mesh import parse,channel,repack
from nose_portrait import encode
from surface import normals,normalize
from verify import require

DEST=ROOT/'aim'


def legacy(obs):
    x,y=gaze.vector(obs,'iris')
    return np.clip([(x+.01)*112.,(y-.069)*166.],[-12.,-11.],[12.,11.])


def commands():
    model=read_json(gaze.FIT)
    rows=gaze.observations(gaze.HELD)
    require(not set(model['train']).intersection(rows) and len(rows)==11,'Mismatched test people')
    data=[]
    for h,v in gaze.targets():
        samples=[r[(h,v)] for r in rows.values()]
        new=[gaze.predict(r[(h,v)],r[0,0],calibration=model) for r in rows.values()]
        data.append(dict(h=h,v=v,prior=np.mean([legacy(obs) for obs in samples],axis=0).tolist(),
                         joint=np.mean(new,axis=0).tolist()))
    return data


def rig(k,mode,commands):
    # Static calibration plates; poses do not interpolate between unrelated photographs.
    driver=Driver(k,*geometry(k,'joint'))
    blob=load(k,'old' if mode=='prior' else 'bare')
    doc,buf=parse(blob)
    primitive=doc['meshes'][0]['primitives'][0]
    attr=primitive['attributes']
    neutral=channel(doc,buf,attr['POSITION']).astype(float)*1000.
    neutral-=neutral[marks()['tip']].copy()
    original=channel(doc,buf,attr['NORMAL']).astype(float)
    clock,shape=doc['animations'][0]['samplers']
    n=len(commands)
    weights=np.eye(n,dtype='<f4')
    times=np.arange(n,dtype='<f4')*.1
    patches={clock['input']:times[:,None],clock['output']:np.tile(np.array([0.,0.,0.,1.],'<f4'),(n,1)),
             shape['output']:weights.reshape(-1,1)}
    baseline=np.asarray(driver.measure(neutral)['gaze_deg'])
    before=normals(neutral,driver.f)
    extra=[]
    for j,command in enumerate(commands):
        ray=np.asarray(command[mode])
        # Maintain the actor's rest vergence and the eyelid margin around the globe.
        pose,_=driver.drive(neutral,gaze_deg=baseline+ray)
        after=normals(pose,driver.f)
        mask=(np.linalg.norm(before,axis=1)>.5)&(np.linalg.norm(after,axis=1)>.5)&(np.linalg.norm(pose-neutral,axis=1)>1.e-8)
        delta=np.zeros_like(neutral,dtype='<f4')
        delta[mask]=rotate(before[mask],after[mask],normalize(original[mask]))-original[mask]
        channels=dict(POSITION=np.asarray(.001*(pose-neutral),dtype='<f4'),NORMAL=delta)
        if j<len(primitive['targets']):
            patches.update({primitive['targets'][j][name]:d for name,d in channels.items()})
        else:extra.append(channels)
    doc,data=parse(repack(doc,buf,patches))
    buf=bytearray(data)
    mesh=doc['meshes'][0]
    for values in extra:
        mesh['primitives'][0]['targets'].append({n:append(doc,buf,x) for n,x in values.items()})
    mesh['weights']=[0.]*n
    mesh['extras']['targetNames']=['fixation_'+str(i) for i in range(n)]
    doc['asset']['copyright']+=' '+gaze.CREDIT+' Local non-commercial calibration.'
    bare=encode(doc,buf)
    poses,values,clock=decode(bare)
    require(np.array_equal(values,weights) and np.array_equal(clock,times),'Discrete grid timing')
    actual=[(np.array(driver.measure(p)['gaze_deg'])-baseline).mean(0).tolist() for p in poses]
    styled,_=compile_clip(k,mode,bare)
    return styled,actual


def capture(k,mode,commands,write,replay):
    path=DEST/k/mode
    model,rays=rig(k,mode,commands)
    files=source(WORK,k)
    record(path/(k+'.glb'),model,write)
    record(path/'stage.age3d.at',files['stage'].read_bytes(),write)
    cfg=scene(files,k,'studio',REFS[k]['yaw'])
    cfg['shots']=[dict(cfg['shots'][0],name='p'+str(j),time=min(j*.1,1.99999)) for j in range(21)]
    log=run_view(seal(WORK),path,'studio',cfg,write,replay)
    features=[gaze.observe(path/'studio'/('p'+str(i)+'.png')) for i in range(21)]
    rows=[]
    for obs,actual,r in zip(features,rays,commands,strict=True):
        measured=gaze.predict(obs,features[10])
        rows.append(dict(requested=r[mode],actual=actual,measured=measured.tolist(),
                         target=[r['h'],r['v']]))
    stats={name:gaze.statistics([v for v in rows if any(v['target'])],name)
           for name in ('requested','actual','measured')}
    result=dict(rows=rows,stats=stats,model=sha256(model).hexdigest(),view=log)
    save(path/'capture.json',result,write)
    print(k,mode,[round(g['mean'],3) for g in stats.values()],flush=True)
    return result


def run(write=False,replay=False):
    cmds=commands()
    actors={}
    for k in ACTORS:
        actors[k]={mode:capture(k,mode,cmds,write,replay) for mode in ('prior','joint')}
        require(actors[k]['prior']['view']['world']==actors[k]['joint']['view']['world'],'Camera changed')
    save(DEST/'report.json',dict(targets=cmds,actors=actors,renderer=digest(seal(WORK)),frames=84,
          calibration=digest(gaze.FIT),people=gaze.HELD,protocol='Same 11 held people per target. '
          'Legacy near-frontal iris heuristic vs frozen subject-centred model, both averaged per target. '
          'All 21 rendered, 20 noncentral poses scored. Readback is rotation relative to rest. '
          'Image-derived angles use the same predictor; not independent ground truth.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
