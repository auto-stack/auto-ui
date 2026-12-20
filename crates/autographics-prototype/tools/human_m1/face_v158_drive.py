"""Isolated noncommercial transfer probe from synchronous Multiface frames into AGE targets.

No source identity, coefficients or fitted clips are imported into either actor recipe.
The association is fixed on E003 and the older V15.6 topology for both candidates.
"""
from argparse import ArgumentParser
from pathlib import Path
import json

import numpy as np
from scipy.optimize import minimize
from scipy.spatial import cKDTree

from bake import WORK
from face_v6_model import surface_component
from face_v6_stats import rigid
from face_v9_surface_review import record
from face_v10 import save
from face_v10_motion import marks
from face_v11 import TARGETS
from face_v12_projection import mesh
from face_v152_capture import source as files,run_view
from face_v152_runtime import seal
from face_v153 import scene
from face_v157_jaw import PLAN as PREVIOUS,OLD as V156
from face_v158 import ROOT,ACTORS,load
from face_v158_capture import REFERENCES
from face_v158_paired import source,setup,SPEC,BASIS,CREDIT,LICENSE,URL
from mv_measure import read_json,digest
from nose_v5_mesh import parse,channel,repack
from verify import require

OUT=ROOT/'transfer/final'
TAGS=('E003','E004','E006','E009','E010')
SELECT=np.array([0,1,3,6,7,8,9,10,11,12])


def associate(k,base):
    # Frozen registration, no posed scan is supplied. All coordinates in
    # nominal mm. Use the V15.6 neutral skin for correspondences, never hair.
    path=V156/'actors'/k/'skin'/(k+'.glb')
    require(digest(path)==PREVIOUS[k]['skin'],'Changed transport chart')
    p,f=mesh(path.read_bytes(),k)
    p-=p[marks()['tip']]
    skin=surface_component(p,f,520)[0]
    src=np.flatnonzero(skin&(abs(p[:,0])<73)&(p[:,1]>-78)&(p[:,1]<102)&(p[:,2]>-74))
    tree=cKDTree(p[src])
    reference=base-base[base[:,2].argmin()]
    R=np.diag([1.,-1.,-1.])
    t=np.zeros(3)
    zone=(abs(reference[:,0])<58)&(abs(reference[:,1])<69)&(reference[:,2]<52)
    for _ in range(16):
        q=reference@R+t
        dist,idx=tree.query(q)
        take=zone&(dist<np.percentile(dist[zone],87))
        require(take.sum()>500,'Insufficient neutral overlap')
        R,t=rigid(reference[take],p[src[idx[take]]])
    dist,idx=tree.query(reference@R+t,k=6)
    weight=1./(dist**2+1.2)
    weight/=weight.sum(1,keepdims=True)
    return R,src[idx],weight,dist[:,0]


def solve(design,goal):
    require(design.shape==(len(goal),len(SELECT)) and np.isfinite(design).all()
            and np.isfinite(goal).all() and len(goal)>15,'Invalid motion observations')
    # Constrain combinations to the interpolation domain. Keep independent
    # blink because the E003 reference is a closed-eye pose.
    c=design.T@design+.4*np.eye(len(SELECT))
    b=design.T@goal
    budget=np.ones(len(SELECT))
    budget[2]=0.
    result=minimize(lambda x:.5*x@c@x-b@x,np.zeros(len(b)),jac=lambda x:c@x-b,
        method='SLSQP',bounds=[(0.,1.)]*len(b),
        constraints=[dict(type='ineq',fun=lambda x:1.-budget@x,jac=lambda x:-budget)],
        options={'ftol':1.e-7,'maxiter':250})
    require(np.isfinite(result.x).all() and budget@result.x<=1.00001 and result.success,
            'Failed motion fit '+result.message)
    return np.round(result.x,6)


def apertures():
    # Do not infer blinks from a jaw displacement. Use normalized aperture
    # within each physical camera; the closed-pose detector bias cancels.
    observations=read_json(ROOT/'paired/report.json')
    require(observations['spec']==digest(SPEC),'Changed capture')
    a=np.array([[observations['cases'][tag]['views'][cam]['eye_pct']
                 for cam in observations['cameras']] for tag in TAGS])
    span=a.max(0)-a[0]
    require(np.isfinite(a).all() and np.all(span>1.),'Insufficient eyelid excursion')
    return dict(zip(TAGS,np.median(np.clip((a-a[0])/span,0.,1.),axis=1).tolist()))


def couple(coeff):
    # A full AU12 has already lowered the upper lid and raised the lower.
    # Clamp additive closure to the unused fraction of the ocular range.
    v=coeff.copy()
    v[2]=min(v[2],max(0.,1.-v[1]-v[0]))
    return v


def fit(k,inputs):
    base=inputs[BASIS][0]
    ids,stable,masks=setup(base)
    rot,idx,w,d=associate(k,base)
    visible=d<8.
    ids=ids[visible[ids]]
    valid={n:m&visible for n,m in masks.items()}
    require(len(ids)>55 and min(m.sum() for m in valid.values())>10 and
            not valid['face'][ids].any(),'Sparse split drift')
    heads={}
    poses={}
    aperture=apertures()
    diagnostics=read_json(ROOT/'eye/report.json')['actors'][k]['geometry']
    for tag in TAGS:
        p=inputs[tag][0]
        r,t=rigid(p[stable],base[stable])
        poses[tag]=(p@r+t-base)@rot
    for mode in ('prior','styled'):
        doc,buf=parse(load(k,mode))
        head=doc['meshes'][0]
        require(tuple(head['extras']['targetNames'])==tuple(TARGETS),'Unknown expression names')
        targets=head['primitives'][0]['targets']
        design=np.stack([np.einsum('ij,ijk->ik',w,channel(doc,buf,targets[i]['POSITION'])[idx])*1000.
                         for i in SELECT],axis=-1)
        rest=design[:,:,2]
        table={}
        gap=diagnostics['v157' if mode=='prior' else 'v158']['poses']
        excursion=gap['rest']['central_lid_mm']-gap['blink']['central_lid_mm']
        drop=(gap['rest']['central_lid_mm']-gap['smile']['central_lid_mm'])/excursion
        for tag,delta in poses.items():
            coeff=solve(design[ids].reshape(-1,len(SELECT)),(delta+rest)[ids].ravel())
            original=float(coeff[2])
            coeff[2]=round(float(np.clip(1.-aperture[tag]-drop*coeff[1],0.,1.)),6)
            coeff=couple(coeff)
            if tag==BASIS:
                coeff*=0.
                coeff[2]=1.
            motion=design@coeff-rest
            errors={n:dict(static=float(np.linalg.norm(delta[m],axis=1).mean()),
                        driven=float(np.linalg.norm((motion-delta)[m],axis=1).mean())) for n,m in valid.items()}
            table[tag]=dict(weights=coeff.tolist(),errors=errors,geometry_blink=original,
                            observed_aperture=aperture[tag])
        heads[mode]=table
    meta=dict(points=len(ids),held={n:int(m.sum()) for n,m in valid.items()},
              median_nearest_mm=float(np.median(d[valid['face']])),coefficients=[TARGETS[i] for i in SELECT])
    return heads,meta


def clip(blob,table):
    doc,buf=parse(blob)
    rigid_pose,blend=doc['animations'][0]['samplers']
    times=channel(doc,buf,blend['input']).ravel()
    index=[0,4,7,10,13]
    rot=channel(doc,buf,rigid_pose['output']).copy()
    rot[:]=[0,0,0,1]
    weights=channel(doc,buf,blend['output']).copy()
    rows=weights.reshape(len(times),len(TARGETS))
    rows[:]=0.
    for tag,i in zip(TAGS,index):
        rows[i,SELECT]=table[tag]['weights']
    # Separate static samples; do not imply that different takes form a performance.
    doc['asset']['copyright']+=' Noncommercial Multiface expression diagnostic only. '+CREDIT+' '+LICENSE
    return repack(doc,buf,{rigid_pose['output']:rot,blend['output']:weights}),times[index]


def run(write=False,replay=False):
    inputs,_,_=source(read_json(SPEC))
    require(set(inputs)==set(TAGS),'Different take roster')
    exe=seal(WORK)
    actors={}
    for k in ACTORS:
        results,meta=fit(k,inputs)
        for mode,table in results.items():
            dest=OUT/k/mode
            blob,times=clip(load(k,mode),table)
            record(dest/(k+'.glb'),blob,write)
            src=files(WORK,k)
            record(dest/'stage.age3d.at',src['stage'].read_bytes(),write)
            cfg=scene(src,k,'studio',REFERENCES[k]['yaw'])
            cameras=[s for s in cfg['shots'] if s['name'] in ('front','angle35')]
            cfg['shots']=[dict(shot,name=tag+'_'+shot['name'],time=float(time))
                          for tag,time in zip(TAGS,times) for shot in cameras]
            view=run_view(exe,dest,'studio',cfg,write,replay)
            require(len(set(f['png'] for f in view['frames'].values()))>=8,'Frozen transfer')
            meta[mode]=dict(model=digest(dest/(k+'.glb')),table=table,view=view)
            print(k,mode,{n:[round(np.mean([table[tag]['errors'][n][key] for tag in TAGS[1:]]),3)
                    for key in ('static','driven')] for n in meta['held']},flush=True)
        actors[k]=meta
    save(OUT/'report.json',dict(actors=actors,source=digest(SPEC),credit=CREDIT,license=LICENSE,url=URL,
        renderer=digest(exe),frames=40,protocol='Five separate takes. E003 closed baseline. V15.6 fixed '
        'surface correspondences. Errors use held vertices of four poses, in nominal mesh mm. '
        'Three-camera photo aperture drives blink. No held 3D motion enters the solve. No identity transfer.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
