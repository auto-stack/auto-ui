"""Fit or replay a registered, animated AGE head using a compact Atom identity."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK,write_json
from face_v6_finish import area_vector
from face_v6_model import rotate
from face_v8_contacts import TARGETS
from face_v9_field import CONFIG, centres, controls, fit, warp
from face_v9_inputs import ACTORS, mapped
from mv_measure import digest, read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import normals
from verify import require

NOTICE=(' AGE Face V9. Registered identity deformation from HSRD-100 by Digital Reality Lab '
        'https://huggingface.co/datasets/digitalrealitylab/HSRD-100, CC BY 4.0 '
        'https://creativecommons.org/licenses/by/4.0/. Local research adaptation. ')


def array(v):
    return np.asarray(v,dtype='<f4')


def check_recipe(rec,base):
    c=read_json(CONFIG)
    require(rec['version']==9 and rec['config_sha256']==digest(CONFIG) and
            rec['base_sha256']==sha256(base).hexdigest(),'Wrong model or identity source')
    require(rec['actor']==c['cases'].get(rec['pose'])==ACTORS.get(rec['pose'])
            and rec['actor'] in CENTRES,'Unregistered subject')
    for name,limit in [('rotation_rad',.8),('translation_mm',12.)]:
        v=np.array(rec[name])
        require(v.shape==(3,) and v.dtype.kind in 'if' and np.linalg.norm(v)<limit,'Invalid pose')
    return c


def geometry(rec,base):
    d,b=parse(base)
    m=d['meshes'][0]
    pr=m['primitives'][0]
    read=lambda a:channel(d,b,a).astype(float)
    require(m['extras']['targetNames']==TARGETS and d['nodes'][0]['name']==rec['actor'],
            'Expected registered V8 model')
    q=read(pr['attributes']['POSITION'])*1000.-np.array(CENTRES[rec['actor']])*1000.
    p=mapped(rec,q)
    faces=channel(d,b,pr['indices']).reshape(-1,3)
    ball=(read(pr['targets'][2]['POSITION'])!=0.).any(1)
    return d,b,pr,q,p,faces,ball


def solve(base,folder):
    src=read_json(folder/'anchors.json')
    grid=np.load(folder/'scan.npy',allow_pickle=False)
    rec=dict(version=9,config_sha256=digest(CONFIG),base_sha256=src['glb_sha256'],
             anchors_sha256=digest(folder/'anchors.json'),grid_sha256=digest(folder/'scan.npy'),
             **{k:src[k] for k in ('actor','pose','rotation_rad','translation_mm','inventory_sha256')})
    c=check_recipe(rec,base)
    _,_,_,_,p,f,ball=geometry(rec,base)
    rec['field']=fit(p,f,centres(p,ball),src['points'],grid,c)
    return rec


def bake(base,rec,*,surface=None):
    """Standalone reconstruct. No access to scan, images, detection model or evaluation files."""
    c=check_recipe(rec,base)
    xy,z=controls(rec['field'],c)
    d,b,pr,q,p,f,ball=geometry(rec,base)
    eyes=centres(p,ball)
    if surface is not None:
        # Additional support loops share the V8 coordinate system. Use the
        # original rigid socket centres, never fit spheres to the new cornea.
        n=len(q)
        d,b,pr,q,p,f,ball=geometry(rec,surface)
        require(len(q)>n and d['images'][0]['name']=='v9_regional_skin_cornea',
                'Expected V9 topology layer')
    origin=np.array(CENTRES[rec['actor']])*1000.
    attr=pr['attributes']
    read=lambda a:channel(d,b,a).astype(float)
    out={}
    def transfer(v):
        pos=mapped(rec,v)
        delta=warp(pos,eyes,xy,z,c)-pos
        return v+(mapped(rec,delta,True)-mapped(rec,np.zeros_like(delta),True))
    dest=transfer(q)
    require(np.isfinite(dest).all() and np.linalg.norm(dest-q,axis=1).max()<21.,'Out of range')
    # Keep split UV normals coherent and retain authored pore detail. Compute
    # the normal rotation separately on every extreme expression.
    _,ids,rev=np.unique(q,axis=0,return_index=True,return_inverse=True)
    rev=rev.ravel()
    tri=rev[f]
    def corrected(src,dst,old):
        n0=normals(src[ids],tri)
        n1=normals(dst[ids],tri)
        adj=rotate(n0[rev],n1[rev],old)
        keep=np.all(src==dst,axis=1)
        adj[keep]=old[keep]
        require(np.allclose(np.linalg.norm(adj,axis=1),1.,atol=.0001),'Invalid normal')
        return adj
    normal=read(attr['NORMAL'])
    new=corrected(q,dest,normal)
    out[attr['POSITION']]=array((dest+origin)*.001)
    out[attr['NORMAL']]=array(new)
    for i,target in enumerate(pr['targets']):
        dp=read(target['POSITION'])
        dn=read(target['NORMAL'])
        if i==2:
            # Gaze is a pure rigid globe motion with the original pivot offset.
            continue
        src=q+1000.*dp
        dst=transfer(src)
        dn2=corrected(src,dst,normal+dn)-new
        delta=dst-dest
        delta[(dp==0.).all(1)]=0.
        out[target['POSITION']]=array(delta*.001)
        out[target['NORMAL']]=array(dn2)
    d['asset']['copyright']+=NOTICE+rec['pose']
    blob=repack(d,b,out)
    _,_,_,after,moved,faces,mask=geometry(rec,blob)
    require(np.array_equal(faces,f) and np.array_equal(mask,ball),'Changed rig or connectivity')
    src,dst=area_vector(q,f),area_vector(after,f)
    ratio=np.linalg.norm(dst,axis=1)/np.linalg.norm(src,axis=1)
    require(np.all(np.sum(src*dst,axis=1)>0.) and ratio.min()>.35 and ratio.max()<2.6,
            'Foldover or excessive local stretch')
    drift=0.
    for sign in (-1.,1.):
        offset=(after-q)[ball&(q[:,0]*sign>0.)]
        drift=max(drift,float(np.linalg.norm(offset-offset.mean(0),axis=1).max()))
    require(drift<.0003 and np.array_equal(q[q[:,1]<-150.],after[q[:,1]<-150.]),
            'Globe warp or torso moved')
    return blob,dict(v8=p,v9=moved,faces=f),dict(area_ratio=[float(ratio.min()),float(ratio.max())],
            max_shift_mm=float(np.linalg.norm(q-after,axis=1).max()),globe_drift_mm=drift)


def run(work,out,write):
    for pose,key in ACTORS.items():
        folder=work/'face-v9-lab'/'registered'/pose
        src=work/'face-v8-review'/'after'/(key+'.glb')
        base=src.read_bytes()
        rec=solve(base,folder)
        blob,arrays,metrics=bake(base,rec)
        root=out/pose
        if write:
            root.mkdir(exist_ok=True,parents=True)
            write_json(root/'identity.at',rec)
            with (root/(key+'.glb')).open('xb') as h:
                h.write(blob)
            with (root/'face.npz').open('xb') as h:
                np.savez(h,**arrays)
        require(rec==read_json(root/'identity.at') and blob==(root/(key+'.glb')).read_bytes(),
                'Identity reconstruction mismatch')
        with np.load(root/'face.npz',allow_pickle=False) as archived:
            require(all(np.array_equal(archived[k],a) for k,a in arrays.items()),'Changed camera geometry')
        print(pose,key,len(blob),'Atom bytes',(root/'identity.at').stat().st_size,metrics,flush=True)


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--work',type=Path,default=WORK)
    parser.add_argument('--out',type=Path)
    parser.add_argument('--write',action='store_true')
    parser.add_argument('--replay',nargs=3,type=Path,metavar=('BASE_GLB','IDENTITY_AT','NEW_GLB'))
    args=parser.parse_args()
    if args.replay:
        src,recipe,target=args.replay
        blob,_,_=bake(src.read_bytes(),read_json(recipe))
        with target.open('xb') as h:
            h.write(blob)
    else:
        run(args.work.resolve(),args.out or args.work/'face-v9-lab'/'fit',args.write)
