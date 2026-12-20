"""V15.7 camera-disjoint inverse lighting, local HSRD study on the unchanged V15.6 XYZ proxy."""
from argparse import ArgumentParser
import json
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image
from scipy.ndimage import map_coordinates
from scipy.optimize import lsq_linear
from scipy.spatial.transform import Rotation

from bake import WORK
from face_v8_calibration import BOXES, photo, source, raster, regions, to_world
from face_v9_camera import FOCAL, SIDE, TARGET, camera, viewport
from face_v9_surface_review import record
from face_v10 import save
from face_v10_camera import transform
from face_v15_appearance import CAMERA_SHA, LABELS, appearance, capture, summarize
from face_v152_paired import FIELDS, FROZEN, landmarks
from face_v152_runtime import seal
from face_v156_paired import CREDIT, ROOT as OLD, replay_models
from mv_measure import digest,read_json
from verify import require

ROOT=WORK/'face-v15-7-lab'/'paired'
STUDIO=WORK/'face-v8-review/before'
PREVIOUS='ce1572c43adfd07f6669e684bd00d698a03b39a7d5dba8e31ad73c1f4f53d1a8'
SPEC=Path(__file__).with_suffix('.at')
CFG=read_json(SPEC)
STAGES=('xyz','gain','relit')
DIRECTIONS=CFG['directions']
PROBES=('studio','ambient',*DIRECTIONS)


def split(pose,rig,audit):
    keys=CFG['training'][pose]
    tests=audit['qualified_holdout_cameras']
    require(len(set(keys))==len(keys)==2 and set(keys)<=set(rig['fit_cameras']) and
            not set(keys)&set(rig['test_cameras']) and set(tests)<=set(rig['test_cameras']),
            'Unknown or overlapping lighting cameras')
    return tuple(keys),tuple(tests)


def environment(old,rotation,tag,params=None):
    """The capture rig rotates the head instead of the camera. Rotate emitters with the head."""
    if tag in ('studio','xyz'):
        return old
    if tag=='gain':
        return dict(old,exposure=round(old['exposure']*params['gain'],6))
    if tag=='relit':
        controls=params['lights']
    else:
        require(tag=='ambient' or tag in DIRECTIONS,'Unknown light')
        controls={} if tag=='ambient' else {tag:1.}
    r=Rotation.from_euler('XYZ',rotation,degrees=True).as_matrix()
    entries=[]
    require(set(controls)<=set(DIRECTIONS),'Unrecognized lamp')
    for key in DIRECTIONS:
        v=controls.get(key,0.)
        if v==0:
            continue
        require(key in DIRECTIONS and 0.<v<=CFG['max'],'Invalid energy')
        ray=r@np.array(DIRECTIONS[key])
        loc=TARGET+ray*(CFG['radius']/np.linalg.norm(ray))
        entries.append(dict(position=np.round(loc,7).tolist(),color=CFG['color'],
                            energy=round(CFG['power']*v,6),distance=CFG['distance']))
    return dict(old,lights=entries)


def shot(exe,model,reg,folder,scan,cam,frame,env,dest,write,replay):
    # Each light is an AGE world parameter. No manipulation of saved pixels.
    save(dest.with_suffix('.at'),env,write)
    with TemporaryDirectory(dir=dest.parent,prefix='setup-') as tmp:
        studio=Path(tmp)
        (studio/'stage.age3d.at').write_bytes((STUDIO/'stage.age3d.at').read_bytes())
        save(studio/'m1.json',dict(environment=env),True)
        return capture(studio,exe,cam,scan,reg,frame,model,dest,write,replay,renderer_sha=digest(exe))


def probe(bank,key,reg,lights,write,replay,training):
    folder,scan,points,grid,exe,model,base=bank
    pose=reg['pose']
    cam=camera(folder,key)
    frame=viewport(cam,scan)
    _,rot=transform(reg,cam,scan,frame[0])
    root=ROOT/pose
    if training:
        root=root/'probe'
    images={}
    stats={}
    for tag in (PROBES if training else STAGES):
        dest=root/tag/(key+'.png')
        env=environment(base,rot,tag,lights)
        stats[tag]=shot(exe,model,reg,folder,scan,cam,frame,env,dest,write,replay)
        images[tag]=dest
        if write or replay:
            print(pose[4:7],key,tag,flush=True)
    first=next(iter(stats.values()))
    for item in stats.values():
        require(all(first[n]==item[n] for n in first if n not in ('frame_sha256','scene_sha256')),
                'Lighting changed camera or proxy')
    return images,stats


def training_samples(bank,key,images):
    folder,scan,points,grid,*_=bank
    cam,sample,visible,_=photo(folder,key,scan,grid,points)
    ref=sample(grid).astype(float)
    q=(to_world(grid,scan)-cam.C)@cam.R.T
    xy=SIDE*.5+FOCAL*q[...,:2]/q[...,2:]-.5
    coords=np.moveaxis(xy,-1,0)[::-1]
    pooled={}
    for label,path in images.items():
        with Image.open(path) as im:
            pooled[label]=map_coordinates(np.asarray(im.convert('L'),dtype=float),coords,
                                          order=1,cval=np.nan)
    valid=visible&np.isfinite(ref)&(q[...,2]>0)&np.isfinite(np.stack(list(pooled.values()))).all(0)
    rows=[]
    for area,mask in regions(grid).items():
        use=valid&mask
        require(use.sum()>100,'Insufficient calibration '+area)
        rows.append(np.column_stack([ref[use]]+[pooled[n][use] for n in PROBES]))
    return rows


def inputs():
    old=OLD/'report.json'
    frozen=WORK/'face-v15-lab/cameras.json'
    photos=WORK/'face-v10-lab/camera/report.json'
    require(digest(old)==PREVIOUS and digest(frozen)==FROZEN and digest(photos)==CAMERA_SHA,
            'Unexpected V15.6 controls')
    prior=read_json(old)
    exe=seal(WORK)
    require(digest(exe)==prior['renderer'],'Unexpected renderer')
    return prior,exe,read_json(frozen),read_json(photos)['views']


def setup(pose,case,exe,frozen):
    folder,rig,audit,p,f=source(WORK/'nose-calibration',pose)
    fit,test=split(pose,rig,audit)
    require(list(test)==case['cameras'] and list(rig['fit_cameras'])==case['train'],
            'Historical split changed')
    reg=read_json(WORK/'face-v9-lab/fit'/pose/'identity.at')
    model=replay_models(WORK,pose,case,frozen)['xyz']
    bank=folder,rig['scan'],p,raster(p,f),exe,model,read_json(STUDIO/'m1.json')['environment']
    return bank,reg,fit,test


def lamps(bank,reg,keys,write,replay):
    captures={}
    observations=[]
    for key in keys:
        images,stats=probe(bank,key,reg,None,write,replay,True)
        captures[key]=dict(frames=stats,inputs={ext:digest(bank[0]/(key+'.'+ext))
                             for ext in ('jpg','xmp','mask.png')})
        observations.extend(training_samples(bank,key,images))
    return captures,observations


def linear(code):
    """Approximate inverse of the AGE ACES curve, only for fitting training observations."""
    s=np.clip(np.asarray(code,dtype=float)/255.,0.,.94)
    y=np.where(s<=.04045,s/12.92,((s+.055)/1.055)**2.4)
    a=2.51-2.43*y
    b=.03-.59*y
    return (np.sqrt(b*b+.56*a*y)-b)/(1.2*a)


def fit(obs):
    """Robust nonnegative fit to equally weighted camera x region cells."""
    require(len(obs)==12 and all(x.ndim==2 and x.shape[1]==len(PROBES)+1 and len(x)>100
            and np.isfinite(x).all() and x.min()>=0 and x.max()<=255 for x in obs),
            'Need two complete, finite lighting views')
    data=np.vstack(obs)
    target,studio,ambient,*spots=linear(data).T
    delta=np.maximum(0.,np.stack(spots,axis=1)-ambient[:,None])
    # First-order local derivative of the inverse tone curve. Prevent bright
    # outliers and clipped highlights dominating the solution in linear space.
    w=np.concatenate([np.full(len(row),1./np.sqrt(len(row))) for row in obs])
    slope=np.clip(.5*(linear(data[:,0]+1)-linear(data[:,0]-1)),.001,.009)
    def robust(a,b,limit):
        dims=a.shape[1]
        x=np.zeros(dims)
        weights=w/slope
        for i in range(7):
            system=np.vstack([weights[:,None]*a,3.*np.eye(dims)])
            rhs=np.r_[weights*b,np.zeros(dims)]
            result=lsq_linear(system,rhs,bounds=(.0,limit),method='bvls')
            require(result.success,'Lighting solve failed')
            x=result.x
            residual=(a@x-b)/slope
            weights=w/(slope*np.sqrt(np.maximum(1.,abs(residual)/10.)))
        return x
    gain=float(np.clip(robust(studio[:,None],target,2.5)[0],.5,2.5))
    energies=robust(delta,target-ambient,CFG['max'])
    require(0.<energies.sum()<=9.,'Lighting power outside supported range')
    return dict(gain=round(gain,5),lights={k:round(float(x),5) for k,x in zip(DIRECTIONS,energies)})


def stats(rows):
    good=[r for r in rows if all(r['detector'][k]['ok'] for k in STAGES)]
    return dict(means=summarize(rows),frames=len(rows),paired_detections=len(good),
                regions={s:{n:{m:float(np.mean([r['appearance'][s][n][m] for r in rows]))
                                 for m in ('mae','bias','zncc')} for n in BOXES} for s in STAGES},
                detector={s:{m:float(np.mean([r['detector'][s][m] for r in good])) if good else None
                             for m in ('mean_pp','iris_pp')} for s in STAGES})


def evaluate(bank,reg,key,params,previous,photo_row,write,replay):
    folder,scan,points,grid,exe,model,base=bank
    require(previous['key']==key and previous['pose']==reg['pose'] and
            all(previous[f]==photo_row[f] for f in FIELDS) and
            digest(folder/(key+'.jpg'))==previous['photo_sha256'] and
            digest(folder/(key+'.xmp'))==previous['xmp_sha256'] and
            digest(STUDIO/'stage.age3d.at')==previous['studio_sha256'],'Unregistered camera')
    images,frames=probe(bank,key,reg,params,write,replay,False)
    require(previous['stages']['xyz']==frames['xyz'],'Changed V15.6 render')
    measured=appearance(folder,key,scan,grid,points,images)
    require(previous['appearance']['xyz']==measured['xyz'],'Changed V15.6 region sample')
    row={f:previous[f] for f in (*FIELDS,'url')}
    require((ROOT/row['url']).resolve()==(folder/(key+'.jpg')).resolve(),'Photo URL changed')
    row.update(stages=frames,appearance=measured)
    row['detector']=landmarks(WORK,row,photo_row['photo'],images)
    require(row['detector']['xyz']==previous['detector']['xyz'],'Changed V15.6 landmark error')
    row['means']=summarize([row])
    return row


def acquire(write=False,replay=False):
    prior,exe,frozen,photos=inputs()
    rows=[]
    fits={}
    for pose,case in prior['cases'].items():
        bank,reg,keys,test=setup(pose,case,exe,frozen)
        # Phase one receives only registration cameras. No held image or score
        # is supplied to the estimation step or used to select a variant.
        probes,observations=lamps(bank,reg,keys,write,replay)
        params=fit(observations)
        freeze=ROOT/pose/'light.at'
        save(freeze,dict(pose=pose,training=keys,configuration=digest(SPEC),**params),write)
        fits[pose]=dict(probes=probes,fit=keys,test=test,recipe=digest(freeze),**params)
        print(pose,params,flush=True)
        for key in test:
            original,=[v for v in prior['views'] if (v['pose'],v['key'])==(pose,key)]
            photo_row,=[v for v in photos if (v['pose'],v['key'])==(pose,key)]
            rows.append(evaluate(bank,reg,key,params,original,photo_row,write,replay))
    n=sum(len(v['probes'])*len(PROBES) for v in fits.values())
    require(len(rows)==6 and n==36,'Missing paired frames')
    result=dict(version='15.7',renderer=digest(exe),credit=CREDIT,previous=PREVIOUS,
                stages=STAGES,views=rows,frames=len(STAGES)*len(rows),calibration_frames=n,
                fits=fits,overall=stats(rows),by_pose={p:stats([r for r in rows if r['pose']==p]) for p in fits},
                protocol='V15.6 XYZ GLB, registered neutral faces, historical camera splits. '
                'Two registration cameras per person, nine probe images per training camera. '
                'Compare V15.6 studio, exposure only, and fixed-exposure subject-relative direct lights. '
                'Robust nonnegative linear fit with approximate inverse ACES luminance and equal region weights. '
                'Evaluation uses actual AGE rendered frames without image corrections. Known identities and scenes; '
                'not photometric ground truth or an independent identity test.')
    print(result['overall']['means'],result['overall']['detector'],flush=True)
    save(ROOT/'report.json',result,write)
    return result


def page(report):
    fields=('pose','key','url','origin','window','start','end','image_size','appearance','detector','means')
    slim=dict(fits={k:{n:v[n] for n in ('fit','test','gain','lights')} for k,v in report['fits'].items()},
              labels=LABELS,power=CFG['power'],stages=STAGES,overall=report['overall'],by_pose=report['by_pose'],
              views=[{n:r[n] for n in fields} for r in report['views']])
    body=json.dumps(slim,sort_keys=True,ensure_ascii=False,separators=(',',':'),allow_nan=False)
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    return template.replace('@@DATA@@',body.replace('<',r'\u003c')).encode()


def run(write=False,replay=False):
    require(not (write and replay),'Select one action')
    result=acquire(write,replay)
    record(ROOT/'index.html',page(result),write)
    return result


if __name__=='__main__':
    args=ArgumentParser(description=__doc__)
    modes=args.add_mutually_exclusive_group()
    modes.add_argument('--write',action='store_true')
    modes.add_argument('--replay',action='store_true')
    run(**vars(args.parse_args()))
