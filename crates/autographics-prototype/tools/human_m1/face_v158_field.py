"""Non-commercial held-motion diagnostic. Export only isolated, sampled poses in the test lab."""
from argparse import ArgumentParser
from hashlib import sha256

import numpy as np
from scipy.spatial.distance import cdist

from bake import WORK
from face_v6_finish import area_vector
from face_v6_model import rotate
from face_v8_contacts import evaluate
from face_v9_surface_check import identify,load as regions
from face_v9_surface_review import record
from face_v10 import save
from face_v10_check import readback
from face_v10_motion import marks
from face_v11 import TARGETS
from face_v152_capture import source as files,run_view
from face_v152_runtime import seal
from face_v153 import scene
from face_v158_drive import (OUT,BASIS,TAGS,SELECT,associate,setup,source,SPEC,ACTORS,REFERENCES,
                            rigid,load,read_json,parse,channel,repack)
from mv_measure import digest
from surface import smooth,normalize,normals
from verify import require


def field(q,controls,errors):
    # Extend one field in posed space across the outer and inner lip and
    # inserts. Keep cranium and rear surface out of the moving volume.
    x,y,z=q.T
    w=smooth(72.,43.,abs(x))*smooth(-78.,-54.,z)*smooth(-96.,-64.,y)*smooth(74.,45.,y)
    take=np.flatnonzero(w>0.)
    offset=np.zeros((len(take),3))
    for start in range(0,len(take),4096):
        block=slice(start,start+4096)
        weight=np.exp(-cdist(q[take[block]],controls,'sqeuclidean')/(2.*16.**2))
        offset[block]=(weight@errors)/(weight.sum(1,keepdims=True)+.025)
    norm=np.linalg.norm(offset,axis=1)
    step=6.*np.tanh(norm/6.)/np.maximum(norm,1.e-9)
    result=np.zeros_like(q)
    result[take]=offset*(step*w[take])[:,None]
    return result


def inspect(blob,k,indices):
    data=readback(blob,k,names=TARGETS)
    p,_,f,(times,_)=data
    a,d,tri,_=regions((WORK/'face-v9-lab/surface/after'/(k+'.glb')).read_bytes(),k)
    require(np.array_equal(f[:len(tri)],tri),'Unknown contact registration')
    out={}
    for name,tags in identify(a,d,tri):
        if name not in ('oral','orbital'):continue
        tags=np.r_[tags,np.full(1212,1 if name=='oral' else -1),np.full(len(p)-len(a)-1212,-1)].astype(int)
        poses=evaluate(data,name,tags,times[indices],use_track=True)['poses']
        out[name]=[dict(flips=row['flips'],counts=row['counts'],degenerate=row['degenerate']) for row in poses]
    return out


def correct(k,inputs):
    # No candidate scores are used for tuning. Freeze the uncorrected fit.
    fixed=read_json(OUT/'report.json')['actors'][k]
    blob=(OUT/k/'styled'/(k+'.glb')).read_bytes()
    require(sha256(blob).hexdigest()==fixed['styled']['model'],'Unregistered posed clip')
    base=inputs[BASIS][0]
    ids,stable,masks=setup(base)
    rot,idx,w,d=associate(k,base)
    valid=d<8.
    ids=ids[valid[ids]]
    doc,data=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    p,m,f,(time,weights)=readback(blob,k,names=TARGETS)
    p-=p[marks()['tip']]
    group=doc['animations'][0]['samplers'][1]
    reference=m[3]
    attr=pr['attributes']
    norm=channel(doc,data,attr['NORMAL']).astype(float)
    index=[0,4,7,10,13]
    updates={}
    poses={}
    body=readback(load(k,'bare'),k,names=TARGETS)[0].shape[0]
    blend=np.zeros_like(weights)
    for num,(tag,i) in enumerate(zip(TAGS,index)):
        target=inputs[tag][0]
        r,t=rigid(target[stable],base[stable])
        goal=(target@r+t-base)@rot
        slot=pr['targets'][num]
        pose=p+np.einsum('i,ijk->jk',weights[i],m)
        def track(q):
            return np.einsum('ij,ijk->ik',w,(q-p-reference)[idx])
        original=track(pose)
        control_points=np.einsum('ij,ijk->ik',w[ids],pose[idx[ids]])
        displacement=np.zeros_like(pose)
        displacement[:body]=field(pose[:body],control_points,(goal-original)[ids])
        move=((pose+displacement-p)*.001).astype('<f4')
        moved=p+move.astype(float)*1000.
        current=track(moved)
        values={}
        for name,mask in masks.items():
            mask=mask&valid
            values[name]=[float(np.linalg.norm((state-goal)[mask],axis=1).mean()) for state in (original,current)]
            require(abs(values[name][0]-fixed['styled']['table'][tag]['errors'][name]['driven'])<1.e-4,
                    'Mismatched held points')
        before=norm.copy()
        for j in np.flatnonzero(weights[i]):
            before+=weights[i,j]*channel(doc,data,pr['targets'][j]['NORMAL'])
        active=np.linalg.norm(displacement,axis=1)>1.e-6
        tris=f[active[f].any(axis=1)]
        if len(tris):
            a,b=area_vector(pose,tris),area_vector(moved,tris)
            require(((a*b).sum(1)>0).all(),'Surface reversal in correction '+k+tag+' '+str(sum((a*b).sum(1)<=0)))
            n0,n1=normals(pose,f),normals(moved,f)
            sel=active&(np.linalg.norm(n0,axis=1)>.5)&(np.linalg.norm(n1,axis=1)>.5)
            before[sel]=rotate(n0[sel],n1[sel],normalize(before[sel]))
        updates[slot['POSITION']]=move
        updates[slot['NORMAL']]=(before-norm).astype('<f4')
        blend[i,num]=1.
        poses[tag]=values
    updates[group['output']]=blend.reshape(-1,1).astype('<f4')
    doc['asset']['copyright']+=' Offline samples. Slots 0-4 are separate poses. Not a reusable rig.'
    result=repack(doc,data,updates)
    checks=inspect(result,k,index)
    require(all(not sum(t['flips'].values()) and not t['degenerate'] and
                not t['counts']['skin_skin'] and (region!='oral' or not sum(t['counts'].values()))
                for region,events in checks.items() for t in events),'Unsafe corrected expression')
    print(k,[(n,[sum(row['flips'].values()) for row in rows],[row['counts']['skin_skin'] for row in rows]) for n,rows in checks.items()],flush=True)
    print(k,{name:np.mean([poses[tag][name] for tag in TAGS[1:]],axis=0).round(4).tolist()
             for name in masks},flush=True)
    return result,dict(poses=poses,checks=checks)


def run(write=False,replay=False):
    inputs,_,_=source(read_json(SPEC))
    exe=seal(WORK)
    actors={}
    for k in ACTORS:
        blob,meta=correct(k,inputs)
        path=OUT/k/'corrected'
        record(path/(k+'.glb'),blob,write)
        record(path/'stage.age3d.at',files(WORK,k)['stage'].read_bytes(),write)
        cfg=read_json(OUT/k/'styled/studio.json')
        views=run_view(exe,path,'studio',cfg,write,replay)
        actors[k]=dict(meta,view=views,model=sha256(blob).hexdigest())
    save(OUT/'field.json',dict(actors=actors,frames=20,prior=digest(OUT/'report.json'),
         renderer=digest(exe),protocol='Isolated single-pose samples, not a certified animation rig. '
         'Local noncommercial evaluation. Multiface, Wuu et al., CC BY-NC 4.0.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    group=cli.add_mutually_exclusive_group()
    group.add_argument('--write',action='store_true')
    group.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
