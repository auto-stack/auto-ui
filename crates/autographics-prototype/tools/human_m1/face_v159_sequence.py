"""Sequence-level expression fit and synchronized projection on the frozen AGE renderer."""
from argparse import ArgumentParser
from hashlib import sha256
from tempfile import TemporaryDirectory
from pathlib import Path
import numpy as np

from bake import WORK
from face_v6_stats import rigid
from face_v6_scan_preview import emit_static
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import run_view
from face_v152_runtime import seal
from face_v158_paired import (sample_indices,fit,world,scene,STUDIO,CREDIT,URL,LICENSE,observed,
                              attach,score)
from face_v159 import ROOT
from face_v159_basis import Basis,derivatives,SETUP
from mv_measure import digest,read_json
from nose_v5_mesh import parse
from nose_portrait import encode
from surface import normals
from verify import require

DEST=ROOT/'sequences'
STAGES=('prior','joint','measured')
TIP=206


def setup(p):
    from scipy.spatial import cKDTree
    x,y,z=(p-p[TIP]).T
    roi=(abs(x)<65)&(y>-65)&(y<94)&(z<65)
    stable=np.flatnonzero((y< -59)&(y>-100)&(abs(x)<63)&(z<80))
    roi[stable]=False
    ids=sample_indices(p,roi,112)
    held=roi&(cKDTree(p[ids]).query(p)[0]>3.)
    masks=dict(face=held,eye=held&(y>=-38)&(y< -5),mouth=held&(abs(x)<38)&(y>17)&(y<60),
               chin=held&(abs(x)<37)&(y>=60)&(y<92))
    require(len(stable)>20 and min(m.sum() for m in masks.values())>=15,'Missing coverage')
    return ids,stable,masks


def read(key,photos):
    from face_v159_source import load,neutral,subjects
    frames,f,cams=load(key,photos=photos)
    p=neutral(key)
    # Use one orientation for the whole study. Correspondence is verified
    # by topology, never by a nearest-to-camera vertex or a posed landmark.
    r0,t0=rigid(p,neutral(subjects()[0]))
    base=p@r0+t0
    base-=base[TIP].copy()
    tags=list(frames)
    grid=np.array(tags,dtype=int)
    require(5<=len(tags)<=28 and np.all(np.diff(grid)>0) and np.ptp(np.diff(grid))==0,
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


def errors(reference,values,masks,times):
    d1,d2=derivatives(times)
    residual=values-reference
    results={}
    for region,mask in masks.items():
        x=residual[:,mask]
        length=np.linalg.norm(x,axis=-1)
        def derivative(a):
            return float(np.linalg.norm(np.einsum('ij,jkl->ikl',a,x),axis=2).mean())
        results[region]=dict(mae=float(length.mean()),p95=float(np.percentile(length,95)),
                velocity=derivative(d1),acceleration=derivative(d2),
                per_frame=length.mean(1).tolist())
    return results


def dictionary(others):
    require(len(others)>0,'No independent reference motions')
    rows=np.concatenate([d['aligned']-d['base'] for d in others],axis=0)
    # Dual Gram matrix, non-centred so the expression mean stays available.
    flat=rows.reshape(len(rows),-1)
    s,u=eigh_small(flat@flat.T)
    keep=np.flatnonzero(s>max(s[-1]*1.e-6,1.e-6))[::-1][:20]
    return ((u[:,keep].T@flat)/len(rows)**.5).reshape(len(keep),-1,3)


def eigh_small(a):
    from scipy.linalg import eigh
    return eigh(a)


def coupled(p,f,ids,stable,points,times,prior):
    # Fit coefficients on the observed indices only and propagate the
    # remaining displacement with the V15.8 surface Laplacian.
    _,dd=derivatives(times)
    x=prior[:,ids].reshape(len(prior),-1)
    y=(points-p[ids]).reshape(len(points),-1)
    a=x@x.T+np.eye(len(x))*4.
    coeff=np.linalg.solve(a,x@y.T).T
    predicted=np.einsum('tk,kij->tij',coeff,prior)
    target=points-predicted[:,ids]
    local=[]
    for row in target:
        _,result=fit(p,f,ids,row,(stable,p[stable]))
        local.append(result-p)
    offsets=predicted+np.stack(local)
    filtered=np.linalg.solve(np.eye(len(points))+.018*dd.T@dd,offsets.reshape(len(points),-1))
    return p+offsets,p+filtered.reshape(offsets.shape)


def reconstruct(f,d,prior):
    p,ids,masks,times=(d[name] for name in ('base','ids','masks','times'))
    points=d['aligned'][:,ids]
    require(not masks['face'][ids].any() and not masks['face'][d['stable']].any(),'Observation leakage')
    # In the basis frame the viewer is on +Z. No expression data determines
    # the neutral chart, its patches, or the spatial holdout.
    chart=(p-p[TIP])*[1.,-1.,-1.]
    bank=Basis(chart,np.ones(len(chart),bool))
    design=bank.design(chart)
    states={'rigid':np.broadcast_to(p,d['aligned'].shape)}
    old=[]
    for m in points:
        _,v=fit(p,f,ids,m,(d['stable'],p[d['stable']]))
        old.append(v)
    states['prior']=np.stack(old)
    for name,continuous in [('radial',True)]:
        coefficients=bank.fit(design[ids],points-p[ids],times,continuous)
        states[name]=p+np.einsum('ij,tjk->tik',design,coefficients)
    states['instant'],states['joint']=coupled(p,f,ids,d['stable'],points,times,prior)
    stats={mode:errors(d['aligned'],rows,masks,times) for mode,rows in states.items()}
    def restore(track):
        return np.stack([(q-t)@r.T for q,(r,t) in zip(track,d['rotations'])])
    variants={key:restore(states[key]) for key in ('prior','joint','rigid')}
    variants['measured']=d['actual']
    return variants,stats


def append(doc,data,a):
    arr=np.ascontiguousarray(a,dtype='<f4')
    rows=arr.reshape(len(arr),-1)
    idx=len(doc['accessors'])
    doc['accessors'].append(dict(bufferView=len(doc['bufferViews']),componentType=5126,
        type='SCALAR' if rows.shape[1]==1 else 'VEC3',count=len(arr),
        min=rows.min(0).tolist(),max=rows.max(0).tolist()))
    doc['bufferViews'].append(dict(buffer=0,byteOffset=len(data),byteLength=arr.nbytes))
    data.extend(arr.tobytes())
    return idx


def grey(points,f,times):
    meta=dict(id='face',title='Multiface continuous capture',credit=CREDIT,
              source=URL,license='CC BY-NC 4.0, local study only',license_url=LICENSE)
    p=points[0]
    n=normals(p,f)
    with TemporaryDirectory(dir=DEST) as s:
        path=Path(s)/'neutral.glb'
        emit_static(path,p.astype('<f4'),n.astype('<f4'),f.astype('<u4'),meta)
        doc,buf=parse(path.read_bytes())
    data=bytearray(buf)
    def add(arr):return append(doc,data,arr)
    node=doc['meshes'][0]
    count=len(times)-1
    node['weights']=[0.]*count
    node['extras']=dict(targetNames=['sample_'+str(i+1) for i in range(count)])
    node['primitives'][0]['targets']=[dict(POSITION=add(q-p),NORMAL=add(normals(q,f)-n)) for q in points[1:]]
    doc['animations']=[dict(name='probe',channels=[dict(sampler=0,target=dict(node=0,path='weights'))],
       samplers=[dict(input=add(times),output=add(np.eye(len(times))[:,1:].ravel()))])]
    return encode(doc,data)


def project_clip(key,camid,cam,stage,track,f,d,write,replay):
    loc=DEST/key/camid/stage
    record(loc/'stage.age3d.at',(STUDIO/'stage.age3d.at').read_bytes(),write)
    xyz=np.stack([world(cam,p) for p in track])
    blob=grey(xyz,f,d['times'])
    record(loc/'face.glb',blob,write)
    cfg=scene(cam)
    cfg['entities'][1]['clip']='probe'
    cfg['shots']=[dict(cfg['shots'][0],name='p'+t,time=min(float(at),float(d['times'][-1])-.00001))
                  for t,at in zip(d['tags'],d['times'])]
    view=run_view(seal(WORK),loc,'studio',cfg,write,replay)
    require(len({r['png'] for r in view['frames'].values()})==len(d['tags']),'Frozen sequence')
    return dict(view=view,model=sha256(blob).hexdigest())


def study(key,write,replay):
    frames,f,cams,d=read(key,True)
    from face_v159_source import subjects
    train=[s for s in subjects() if s!=key]
    others=[read(s,False) for s in train]
    require(key not in train and all(np.array_equal(f,g[1]) for g in others),'Subject or topology mix')
    prior=dictionary([g[3] for g in others])
    variants,stats=reconstruct(f,d,prior)
    tags=d['tags']
    selected=list(frames[tags[0]][1])
    require(len(selected)>=2 and all(set(group)==set(selected) for _,group in frames.values()),'Lost views')
    observations={camid:[observed(frames[tag][1][camid]) for tag in tags] for camid in selected}
    primary='400029' if '400029' in selected else selected[0]
    ref=observations[primary][0]
    require(ref['ok'],'Missing anchor frame')
    fixed=attach(d['actual'][0],f,cams[primary],ref['points'])
    cases={}
    for name in selected:
        cam=cams[name]
        views={n:project_clip(key,name,cam,n,variants[n],f,d,write,replay) for n in STAGES}
        rows=[]
        for i,tag in enumerate(tags):
            photo=frames[tag][1][name]
            meta=observations[name][i]
            values={n:score(track[i],cam,fixed,meta) for n,track in variants.items()}
            rows.append(dict(time=tag,path=photo.relative_to(ROOT).as_posix(),sha256=digest(photo),
                    points=values,detected=bool(meta['ok'])))
        intrinsic=cam[0]
        valid=[row for row in rows[1:] if row['detected']]
        require(valid,'No paired observations')
        summary={n:float(np.mean([row['points'][n]['total'] for row in valid])) for n in variants}
        cases[name]=dict(views=views,photographs=rows,summary=summary,count=len(valid),
            principal=[float(intrinsic[0,2]),float(intrinsic[1,2])])
    print(key,len(tags),{n:round(v['face']['mae'],4) for n,v in stats.items()},flush=True)
    return dict(tags=tags,primary=primary,controls=len(d['ids']),stable=len(d['stable']),training=train,rank=len(prior),
                held={n:int(m.sum()) for n,m in d['masks'].items()},stats=stats,cameras=cases,
                playback_seconds=d['times'].tolist())


def run(write=False,replay=False):
    from face_v159_source import subjects,SPEC
    keys=subjects()
    require(len(set(keys))==len(keys)>=2,'Need multiple subjects')
    data={k:study(k,write,replay) for k in keys}
    frames=sum(len(r['tags'])*len(r['cameras']) for r in data.values())
    save(DEST/'report.json',dict(renderer=digest(seal(WORK)),actors=data,inputs=digest(SPEC),
         photos=frames,frames=len(STAGES)*frames,cfg=SETUP,credit=CREDIT,license=LICENSE,url=URL,
         protocol='Per-subject neutral registration. No mirroring or interpolation of observations. '
         'Point errors in nominal mm; derivative residuals per published interval and squared interval. '
         'First camera sample anchors 14 landmarks; omit first timestamp from all photo scores.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
