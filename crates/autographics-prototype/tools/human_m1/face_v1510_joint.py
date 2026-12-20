"""Compile corrective poses to dense AGE targets with decoded position checks."""
from argparse import ArgumentParser
from hashlib import sha256
import numpy as np

from face_v6_model import rotate
from face_v9_surface_review import record
from face_v10 import save
from face_v159_transfer import geometry,correspondence
from face_v159_sequence import append,errors
from face_v1510_base import read,decode,subjects,DEST,ACTORS
from face_v1510_solve import solve,train
from face_v1510_tissue import Driver
from face_v1510_vision import SENSE
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel,repack
from surface import normals,normalize
from verify import require


def encode(blob,driver,weights,prior,posed):
    doc,data=parse(blob)
    mesh=doc['meshes'][0]
    prim=mesh['primitives'][0]
    clock=doc['animations'][0]['samplers'][1]
    patches={clock['output']:np.eye(len(posed),dtype='<f4').reshape(-1,1)}
    n=channel(doc,data,prim['attributes']['NORMAL']).astype(float)
    dm=np.stack([channel(doc,data,t['NORMAL']) for t in prim['targets']])
    require(len(dm)>=len(posed)==16,'Invalid corrective slots')
    for i,(src,dst,row) in enumerate(zip(prior,posed,weights,strict=True)):
        before=normals(src,driver.f)
        after=normals(dst,driver.f)
        ref=n+np.einsum('i,ijc->jc',row.astype(float),dm)
        current=ref.copy()
        use=(np.linalg.norm(before,axis=1)>.5)&(np.linalg.norm(after,axis=1)>.5)
        current[use]=rotate(before[use],after[use],normalize(ref[use]))
        target=prim['targets'][i]
        patches[target['POSITION']]=np.asarray((dst-driver.p)*.001,dtype='<f4')
        patches[target['NORMAL']]=np.asarray(current-n,dtype='<f4')
    # The old archive has 16-23 targets. Discard unused trailing buffers; their
    # views and accessors were appended after the native 13 by V15.9.
    for t in reversed(prim['targets'][16:]):
        for attr in ('NORMAL','POSITION'):
            require(t[attr]==len(doc['accessors'])-1 and
                    doc['accessors'][-1]['bufferView']==len(doc['bufferViews'])-1,'Unexpected morph layout')
            doc['accessors'].pop()
            doc['bufferViews'].pop()
    prim['targets']=prim['targets'][:16]
    mesh['weights']=[0.]*16
    mesh['extras']['targetNames']=['pose_'+str(i) for i in range(16)]
    doc['asset']['copyright']+=' V15.10 multi-view corrective playback. Local research.'
    return repack(doc,data,patches)


def quality(d,k,driver,poses):
    idx,w,goal,ids,masks=correspondence(d,k)
    def sample(q):
        return np.einsum('ij,ijk->ik',w,(q-driver.p)[idx])
    return errors(goal,np.stack([sample(q) for q in poses]),masks,d['times'])


def build(key,k,d,cams,write=False):
    path=DEST/key/k
    meta=read_json(path/'prior/model.json')
    src=path/'prior'/(k+'.glb')
    require(meta['model']==digest(src) and meta['frames']==d['tags'],'Baseline mismatch')
    prior=src.read_bytes()
    before,weights,times=decode(prior)
    observations=read_json(SENSE/(key+'.json'))
    driver=Driver(k,*geometry(k,'joint'))
    frames,log=solve(driver,before,d,*train(d,observations,cams))
    from face_v1510_tissue_repair import repair
    frames,safety=repair(driver,frames)
    if safety['changed']:log['repair']=safety
    result=encode(prior,driver,weights,before,frames)
    after,keys,ts=decode(result)
    diff=float(np.max(abs(after-frames)))
    require(np.array_equal(ts,times) and np.array_equal(keys,np.eye(16)) and diff<.00002,'Pose drift')
    score=quality(d,k,driver,after)
    p=path/'joint'
    record(p/(k+'.glb'),result,write)
    save(p/'model.json',dict(version='15.10',subject=meta['subject'],action=meta['action'],
       source=meta['model'],model=sha256(result).hexdigest(),frames=d['tags'],peak_diff_mm=diff,
       vision=digest(SENSE/(key+'.json')),driver=log,scores=score),write)
    print(key,k,'gap',np.round(np.array(log['params'])[:,0],1),'face',
          round(meta['scores']['face']['mae'],3),round(score['face']['mae'],3),flush=True)


def run(key,k,write):
    _,_,cams,d=read(key,False)
    build(key,k,d,cams,write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--keys',nargs='+')
    cli.add_argument('--actor',choices=ACTORS)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    for key in args.keys or subjects():
        for k in ([args.actor] if args.actor else ACTORS):
            run(key,k,args.write)
