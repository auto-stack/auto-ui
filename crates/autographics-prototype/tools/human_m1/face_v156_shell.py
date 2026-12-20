"""Native AU12 morph on the statistical mesh, kept separate from AGE's full head."""
from argparse import ArgumentParser
from copy import deepcopy

import numpy as np
from scipy.ndimage import gaussian_filter

from bake import WORK
from face_v6_finish import area_vector
from face_v9_surface_review import record
from face_v10 import save
from face_v10_motion import marks
from face_v152_capture import source, rig, run_view
from face_v152_runtime import seal
from face_v155_basis import load as geometry, reconstruct
from face_v155_identity import shell
from face_v156_motion import BANK, predict, load
from face_v156_motion import window, load_pairs, score
from face_v156_rig import sample, kernel, START, NODES, PITCH
from face_v156 import ACTORS,folder
from mv_measure import digest,read_json
from nose_portrait import encode
from nose_v5_mesh import parse,channel
from surface import normals, smooth
from verify import require


def safe_field(p,f,raw):
    """Smooth the sampled displacement, not the face. Then bound every blend, not just the apex."""
    ids=np.rint((p-START)/PITCH).astype(int)
    inside=((ids>=0)&(ids<np.array(NODES))).all(1)
    index=np.ravel_multi_index(ids[inside].T,NODES)
    mass=np.bincount(index,minlength=np.prod(NODES)).reshape(NODES)
    data=np.array([np.bincount(index,weights=v[inside],minlength=mass.size).reshape(NODES)
                   for v in raw.T])
    origin=area_vector(p,f)
    for sigma,gain in ((1.1,1.),(1.55,1.),(2.,1.),(2.6,1.),(3.2,1.),(4.,1.),
                       (4.,.8),(4.,.55),(4.,.35),(4.,.15)):
        blur=gaussian_filter(data,(0,sigma,sigma,sigma))
        weights=gaussian_filter(mass.astype(float),sigma)
        grid=blur/np.maximum(weights,.00001)[None]
        motion=sample(kernel(grid.transpose(1,2,3,0)),p)
        # The statistical patch can extend past the rear of the rig grid.
        # Clamped evaluation continues the boundary field without a hard cut.
        # AU12 has no jaw-opening driver. Fade out at the chin rather than
        # stretching the lower boundary of the open statistical patch.
        motion*=gain*smooth(-77.,-41.,p[:,1])[:,None]
        # Evaluate after quantization as stored in GLB.
        m=((p*.001).astype('<f4').astype(float))*1000.
        move=(motion*.001).astype('<f4').astype(float)*1000.
        a=area_vector(m,f)
        # Project the quadratic triangle area vector onto its rest normal.
        # Its minimum lies at an endpoint or at the stationary point.
        def ratio(weight):
            return np.sum(area_vector(m+weight*move,f)*a,axis=1)/np.sum(a*a,axis=1)
        end,half=ratio(1.),ratio(.5)
        quad=2.*(end-2.*half+1.)
        lin=end-1.-quad
        t=np.clip(-lin/(2.*np.where(abs(quad)>1.e-12,quad,1.)),0.,1.)
        minimum=np.minimum(np.minimum(1.,end),1.+t*(lin+t*quad))
        peak=np.maximum(np.maximum(1.,end),1.+t*(lin+t*quad))
        if minimum.min()>.42 and peak.max()<2.0 and np.isfinite(move).all():
            return move,dict(**({'gain':gain} if gain<1. else {}),sigma_mm=sigma*PITCH,min_projected_ratio=float(minimum.min()),
                             raw_flips=int(((origin*area_vector(p+raw,f)).sum(1)<=0).sum()),
                             max_mm=float(np.linalg.norm(move,axis=1).max()))
    raise ValueError('Motion could invert facial triangles')


def animated(p,f,move,k):
    doc,buf=parse(shell(.001*p,f,k))
    data=bytearray(buf)
    def add(arr):
        arr=np.asarray(arr,dtype='<f4')
        rows=arr.reshape(len(arr),-1)
        index=len(doc['accessors'])
        doc['accessors'].append(dict(bufferView=len(doc['bufferViews']),type='SCALAR' if arr.ndim==1 else 'VEC3',
            count=len(arr),componentType=5126,min=rows.min(0).tolist(),max=rows.max(0).tolist()))
        doc['bufferViews'].append(dict(buffer=0,byteOffset=len(data),byteLength=arr.nbytes))
        data.extend(arr.tobytes())
        return index
    node=doc['meshes'][0]
    tri=channel(doc,buf,2).reshape(-1,3)
    node['weights']=[0.]
    node['extras']=dict(targetNames=['au12'])
    node['primitives'][0]['targets']=[dict(POSITION=add(move*.001),
                                            NORMAL=add(normals(p+move,tri)-normals(p,tri)))]
    doc['animations']=[dict(name='probe',channels=[dict(sampler=0,target=dict(node=0,path='weights'))],
                             samplers=[dict(input=add([0.,.45,1.6,2.,3.25]),output=add([0.,0.,1.,1.,0.]))])]
    return encode(doc,data)


def run(write=False,replay=False):
    g,model=geometry(),load()
    held=load_pairs(WORK/'face-v6-donors','test')
    bounds=[]
    def filtered(p,f,raw):
        moved,info=safe_field(p,f,raw)
        bounds.append(info)
        return moved,info
    result=score(g,model,held,window(g['mean']),filtered)
    result['bounds']=dict(zip(held,bounds))
    print(result['summary'],flush=True)
    require(all(item['filtered']<item['scaled'] for item in result['summary'].values()),
            'Regularized motion lost its advantage over intensity controls')
    save(BANK/'filtered.json',result,write)
    cases={}
    for k in ACTORS:
        path=folder(k,'bare')
        stats=read_json(path/'model.json')['shape']
        p=reconstruct(g['mean'],g['modes'],stats['coefficients'])
        _,motion,_=predict(model,stats['drivers'])
        move,info=safe_field(p,g['faces'],motion)
        dest=BANK/k
        doc,buf=parse((path/(k+'.glb')).read_bytes())
        xyz=doc['meshes'][0]['primitives'][0]['attributes']['POSITION']
        center=channel(doc,buf,xyz)[marks()['tip']].tolist()
        files=source(WORK,k)
        cfg=rig(files,'studio',['front','angle35'])
        cfg['entities'][1]['position']=center
        for pose,time in (('half',1.025),('peak',1.6),('release',3.20)):
            for view in cfg['shots'][:2]:
                cfg['shots'].append(dict(deepcopy(view),time=time,name=pose+'_'+view['name']))
        record(dest/'stage.age3d.at',files['stage'].read_bytes(),write)
        record(dest/(k+'.glb'),animated(p,g['faces'],move,k),write)
        shots=run_view(seal(WORK),dest,'studio',cfg,write,replay)
        require(len({s['png'] for s in shots['frames'].values()})==8,'Frozen AU12 clip')
        cases[k]=dict(model=digest(dest/(k+'.glb')),motion=stats['motion'],view=shots,**info)
        print(k,info,flush=True)
    save(BANK/'actors.json',dict(actors=cases,count=16,renderer=digest(seal(WORK))),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flag=cli.add_mutually_exclusive_group()
    flag.add_argument('--write',action='store_true')
    flag.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
