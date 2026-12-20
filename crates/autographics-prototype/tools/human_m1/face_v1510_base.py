"""Replay the V15.9 driver on new releases, including the actual signed GLB animation."""
from argparse import ArgumentParser
from hashlib import sha256
import numpy as np

from face_v6_stats import rigid
from face_v9_surface_review import record
from face_v10 import save
from face_v10_motion import marks
from face_v159_transfer import trajectory,compile_clip
from face_v159_sequence import setup,TIP
from face_v1510 import ROOT,ACTORS
from face_v1510_source import entry,subjects
from mv_measure import read_json,digest
from nose_v5_mesh import parse,channel
from verify import require

DEST=ROOT/'transfer'


def read(key,photos):
    from face_v1510_source import load,neutral,subjects
    frames,f,cams=load(key,photos=photos)
    p=neutral(key)
    # Use one orientation for the whole study. Correspondence is verified
    # by topology, never by a nearest-to-camera vertex or a posed landmark.
    r0,t0=rigid(p,neutral('speech_a'))
    base=p@r0+t0
    base-=base[TIP].copy()
    tags=list(frames)
    grid=np.array(tags,dtype=int)
    require(len(tags)==16 and np.all(np.diff(grid)>0) and np.ptp(np.diff(grid))==0,
            'Not an evenly sampled published clip')
    # One time unit per released frame. No claim of a physical capture rate.
    times=(grid-grid[0])/np.diff(grid)[0]*.1
    data=np.stack([frames[t][0] for t in tags])
    require(data.shape[1:]==base.shape and np.isfinite(data).all() and np.isfinite(base).all(),'Invalid frame')
    ids,stable,masks=setup(base)
    aligned=[]
    rotations=[]
    for posed in data:
        r,t=rigid(posed[stable],base[stable])
        rotations.append((r,t))
        aligned.append(posed@r+t)
    return frames,f,cams,dict(base=base,actual=data,times=times,tags=tags,aligned=np.stack(aligned),
                              ids=ids,stable=stable,masks=masks,rotations=rotations)


def decode(blob):
    doc,b=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    sampler=doc['animations'][0]['samplers'][1]
    t=channel(doc,b,sampler['input']).reshape(-1)
    w=channel(doc,b,sampler['output']).reshape(len(t),-1)
    p=channel(doc,b,pr['attributes']['POSITION']).astype(float)*1000.
    p-=p[marks()['tip']].copy()
    d=np.stack([channel(doc,b,u['POSITION']) for u in pr['targets']])
    require(len(d)==w.shape[1] and np.all(np.diff(t)>0),'Invalid animated head')
    return p+np.einsum('ij,jkc->ikc',w.astype(float),d)*1000.,w,t


def prior(k,key,d,write=False):
    dest=DEST/key/k/'prior'
    w,curve,modes,_,stats=trajectory(k,d,'joint')
    blob=compile_clip(k,'joint',w,curve,modes,d['times'])
    record(dest/(k+'.glb'),blob,write)
    model=dict(version='15.9',subject=entry(key)['subject'],action=entry(key)['action'],
               model=sha256(blob).hexdigest(),frames=d['tags'],scores=stats['scores']['compressed'],
               stats=stats['stats'],held=stats['held'],controls=stats['controls'])
    save(dest/'model.json',model,write)
    print(key,k,model['stats']['rank'],model['scores']['face']['mae'],flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--keys',nargs='+')
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    for key in args.keys or subjects():
        d=read(key,False)[3]
        for k in ACTORS:prior(k,key,d,args.write)
