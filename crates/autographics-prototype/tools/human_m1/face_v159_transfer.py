"""Isolated cross-rig study. Compile the measured motion into reusable local coefficient
curves and an AGE clip, retaining the actor's own identity, textures and 13 targets.
"""
from argparse import ArgumentParser
from hashlib import sha256
from io import BytesIO

import numpy as np
from scipy.spatial import cKDTree

from bake import WORK
from face_v6_model import surface_component,rotate
from face_v6_stats import rigid
from face_v9_surface_review import record
from face_v10 import save
from face_v10_motion import marks
from face_v11 import TARGETS
from face_v12_projection import mesh
from face_v152_capture import source,run_view
from face_v152_runtime import seal
from face_v153 import scene
from face_v154 import PLAN as REFS
from face_v157_jaw import OLD as V156,PLAN as CHART
from face_v158_drive import solve,SELECT
from face_v158_field import field as previous_field
from face_v158_paired import CREDIT,LICENSE,URL
from face_v159 import ROOT,ACTORS,load
from face_v159_basis import Basis,SETUP,compress,derivatives
from face_v159_sequence import read,errors,TIP,append
from face_v159_source import subjects,SPEC
from face_v159_tissue import couple
from mv_measure import read_json,digest
from nose_v5_mesh import parse,channel,repack
from nose_portrait import encode
from surface import normals,normalize
from verify import require

DEST=ROOT/'transfer'
MODES=('prior','joint')


def register(k,base):
    path=V156/'actors'/k/'skin'/(k+'.glb')
    require(digest(path)==CHART[k]['skin'],'Registration changed')
    p,f=mesh(path.read_bytes(),k)
    p-=p[marks()['tip']]
    skin=surface_component(p,f,520)[0]
    src=np.flatnonzero(skin&(abs(p[:,0])<73)&(p[:,1]>-78)&(p[:,1]<102)&(p[:,2]>-74))
    tree=cKDTree(p[src])
    ref=base-base[TIP]
    r=np.diag([1.,-1.,-1.])
    t=np.zeros(3)
    zone=(abs(ref[:,0])<58)&(abs(ref[:,1])<69)&(ref[:,2]<52)
    for _ in range(16):
        dist,idx=tree.query(ref@r+t)
        take=zone&(dist<np.percentile(dist[zone],87))
        require(take.sum()>500,'Insufficient overlap')
        r,t=rigid(ref[take],p[src[idx[take]]])
    dist,idx=tree.query(ref@r+t,k=6)
    wt=1./(dist**2+1.2)
    return r,src[idx],wt/wt.sum(1,keepdims=True),dist[:,0]<8.


def macro(deltas,controls,times,continuous):
    raw=np.zeros((len(times),len(TARGETS)))
    a=deltas[SELECT].reshape(len(SELECT),-1).T
    for i,row in enumerate(controls):
        raw[i,SELECT]=solve(a,row.ravel())
    if continuous:
        _,d2=derivatives(times)
        # Smooth first and apply the shared eyelid budget last. Each output
        # weight lies within the native rig range, including turnarounds.
        raw=np.clip(np.linalg.solve(np.eye(len(raw))+.055*d2.T@d2,raw),0.,1.)
        cols=[z for z in SELECT if z!=3]
        raw[:,cols]/=np.maximum(1.,raw[:,cols].sum(1,keepdims=True))
    return couple(raw).astype('<f4')


def correspondence(d,k):
    rot,idx,w,valid=register(k,d['base'])
    goal=(d['aligned']-d['base'])@rot
    ids=d['ids'][valid[d['ids']]]
    masks={name:take&valid for name,take in d['masks'].items()}
    require(len(ids)>55 and all(take.sum()>10 and not take[ids].any() for take in masks.values()),
            'Unreliable registration')
    return idx,w,goal,ids,masks


def geometry(k,mode):
    blob=load(k,'old' if mode=='prior' else 'bare')
    p,f=mesh(blob,k)
    p-=p[marks()['tip']]
    d,b=parse(blob)
    prim=d['meshes'][0]['primitives'][0]
    require(d['meshes'][0]['extras']['targetNames']==list(TARGETS),'Target order changed')
    moves=np.stack([channel(d,b,t['POSITION']) for t in prim['targets']]).astype(float)*1000.
    return p,f,moves


def trajectory(k,d,mode):
    idx,w,goal,ids,masks=correspondence(d,k)
    p,f,moves=geometry(k,mode)
    times=d['times']
    def pick(samples):
        return np.einsum('ij,ijk->ik',w,samples[idx])
    # Never feed held motion to the fit.
    targets=goal[:,ids]
    delta=np.stack([pick(m)[ids] for m in moves])
    weights=macro(delta,targets,times,mode=='joint')
    predicted=weights@np.stack([pick(m).reshape(-1) for m in moves])
    predicted=predicted.reshape(goal.shape)
    residual=targets-predicted[:,ids]
    if mode=='prior':
        # Original V15.8 single-frame radial compensation with no curve fit.
        corrections=[]
        for coeff,err in zip(weights,residual):
            pose=p+np.einsum('i,ijk->jk',coeff,moves)
            corrections.append(previous_field(pose,pick(pose)[ids],err))
        series=np.stack(corrections)
        # Keep 15 temporal components to leave 13 of AGE's 28 slots for the native rig.
        flat=series.reshape(len(times),-1)
        val,axes=np.linalg.eigh(flat@flat.T)
        rank=min(15,len(times))
        curve=axes[:,-rank:].copy()
        for row in curve.T:
            if row[np.argmax(abs(row))]<0: row*=-1.
        modes=(curve.T@flat).reshape(rank,len(p),3)
        coeffs=None
        stats=dict(rank=rank,energy=float(val[-rank:].sum()/max(val.sum(),1.e-9)))
        instant=series
    else:
        neutral_skin=surface_component(p,f,520)[0]
        basis=Basis(p,neutral_skin)
        design=basis.design(p)
        a=pick(design)[ids]
        coeffs=basis.fit(a,residual,times)
        instant=basis.fit(a,residual,times,temporal=False)
        curve,field,stats=compress(coeffs)
        modes=np.stack([design@row for row in field])
        from face_v159_rigid import project
        modes,stats['rigid']=project(k,p,f,moves,weights,curve,modes)
        active=pick(design)
        series=np.stack([active@row for row in coeffs])
        instant=np.stack([active@row for row in instant])
    if mode=='prior':
        series=np.stack([pick(s) for s in series])
        instant=series
    modes=(modes*.001).astype('<f4')
    curve=curve.astype('<f4')
    sampled=np.stack([pick(v.astype(float)*1000.) for v in modes])
    compressed=np.einsum('it,tjk->ijk',curve,sampled)
    scores={n:errors(goal,state,masks,times) for n,state in [
        ('static',np.zeros_like(goal)),('macro',predicted),('instant',predicted+instant),
        ('full',predicted+series),('compressed',predicted+compressed)]}
    stats['max_compression_mm']=float(np.linalg.norm(series-compressed,axis=2).max())
    meta=dict(stats=stats,controls=len(ids),held={name:int(take.sum()) for name,take in masks.items()},scores=scores)
    return weights,curve,modes,coeffs,meta


def compile_clip(k,mode,weights,curve,modes,times):
    # Append spatial targets without touching the native target layout.
    require(curve.shape==(len(times),len(modes)) and len(modes)+13<=28 and len(times)==len(weights),
            'AGE clip arity')
    # Hair is static and would push the dense morph data over AGE's 128 MiB limit.
    blob=load(k,'old' if mode=='prior' else 'bare')
    doc,buf=parse(blob)
    node=doc['meshes'][0]
    pr=node['primitives'][0]
    head,f=mesh(load(k,'old' if mode=='prior' else 'bare'),k)
    full=channel(doc,buf,pr['attributes']['POSITION'])
    n=channel(doc,buf,pr['attributes']['NORMAL'])[:len(head)].astype(float)
    before=normals(head,f)
    timeline,shape=doc['animations'][0]['samplers']
    identity=np.tile(np.array([0.,0.,0.,1.],dtype='<f4'),(len(times),1))
    joined=np.column_stack([weights,curve]).astype('<f4')
    require(timeline['input']==shape['input'] and np.isfinite(joined).all(),'Invalid curve')
    doc,buf=parse(repack(doc,buf,{timeline['input']:np.asarray(times,dtype='<f4')[:,None],
         timeline['output']:identity,shape['output']:joined.reshape(-1,1)}))
    node=doc['meshes'][0]
    pr=node['primitives'][0]
    data=bytearray(buf)
    for i,delta in enumerate(modes):
        # Use local normal differentials, not the normals of a large
        # isolated principal component at full strength.
        after=normals(head+delta.astype(float)*100.,f)
        active=(np.linalg.norm(delta,axis=1)>1.e-9)&(np.linalg.norm(before,axis=1)>.5)&(np.linalg.norm(after,axis=1)>.5)
        dn=np.zeros_like(full)
        dn[:len(head)][active]=10.*(rotate(before[active],after[active],normalize(n[active]))-n[active])
        dp=np.zeros_like(full)
        dp[:len(head)]=delta
        pr['targets'].append(dict(POSITION=append(doc,data,dp),NORMAL=append(doc,data,dn)))
        node['extras']['targetNames'].append('local_'+str(i+1))
        node['weights'].append(0.)
    for item in doc['nodes']:
        if item.get('mesh')==0 and 'weights' in item:
            item['weights']=[0.]*len(node['weights'])
    doc['asset']['copyright']+=' V15.9 isolated noncommercial clip. '+CREDIT+' '+LICENSE
    return encode(doc,data)


def process(key,k,d,mode,write):
    path=DEST/key/k/mode
    weights,curve,modes,coeffs,report=trajectory(k,d,mode)
    blob=compile_clip(k,mode,weights,curve,modes,d['times'])
    record(path/(k+'.glb'),blob,write)
    archive=BytesIO()
    np.savez_compressed(archive,times=d['times'],native=weights,local=curve,
                        coefficients=coeffs if coeffs is not None else np.empty((0,)))
    record(path/'curves.npz',archive.getvalue(),write)
    save(path/'model.json',dict(report,model=sha256(blob).hexdigest(),size=len(blob),
         curves=sha256(archive.getvalue()).hexdigest(),curve_bytes=len(archive.getvalue()),
         basis=SETUP,frames=d['tags'],input=digest(SPEC)),write)
    print(key,k,mode,report['stats'],{n:round(block['face']['mae'],4)
          for n,block in report['scores'].items()},flush=True)


def render(key,k,mode,write,replay):
    path=DEST/key/k/mode
    info=read_json(path/'model.json')
    require(info['model']==digest(path/(k+'.glb')) and info['input']==digest(SPEC),'Wrong clip')
    files=source(WORK,k)
    record(path/'stage.age3d.at',files['stage'].read_bytes(),write)
    cfg=scene(files,k,'studio',REFS[k]['yaw'])
    camera=cfg['shots'][0]
    cfg['shots']=[dict(camera,name='p'+tag,time=min(i*.1,(len(info['frames'])-1)*.1-.00001)) for i,tag in enumerate(info['frames'])]
    view=run_view(seal(WORK),path,'studio',cfg,write,replay)
    require(len({r['png'] for r in view['frames'].values()})==len(info['frames']),'Frozen track')
    save(path/'capture.json',dict(view=view,model=info['model'],renderer=digest(seal(WORK))),write)
    print('AGE',key,k,mode,len(view['frames']),flush=True)


def run(step,write=False,replay=False,modes=('joint','prior')):
    for mode in modes:
        for key in subjects():
            if step in ('all','build'): d=read(key,False)[3]
            for k in ACTORS:
                if step in ('all','build'): process(key,k,d,mode,write)
                if step in ('all','capture'): render(key,k,mode,write,replay)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--step',choices=['build','capture','all'],default='all')
    cli.add_argument('--modes',choices=MODES,nargs='+',default=('joint','prior'))
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
