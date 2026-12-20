"""Rebuild from a small actor recipe and inspect the fitted XYZ shell in AGE."""
from argparse import ArgumentParser
from hashlib import sha256

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v10_motion import marks
from face_v12_projection import mesh
from face_v152_capture import source, rig, run_view
from face_v152_runtime import seal
from face_v155 import ROOT, ACTORS, folder, shape, eyelids, hair, PLAN
from face_v155_basis import load, reconstruct, CREDIT, LICENSE
from mv_measure import digest, read_json
from nose_portrait import encode
from nose_v5_mesh import parse, channel
from surface import normals
from verify import require


def rebuild(recipe,neutral):
    """Replay GLB from preset + shared basis + pinned AGE rig. No scan or picture reader."""
    k = recipe['actor']
    require(recipe['version']=='15.5' and recipe['basis']==PLAN['basis'] and
            recipe['material']=='fiber', 'Unsupported rig recipe')
    base,_=shape(neutral,k,recipe['controls'])
    bare,_=eyelids(base,k,recipe['eyes'])
    styled,_=hair(bare,k,recipe['hair'],material='fiber')
    return base,bare,styled


def shell(p,faces,k):
    """A static open facial surface. It has no eyes, scalp, rig or texture inserts."""
    f=faces.copy()
    n=normals(p,f)
    front=(p[:,2]>-.018)&(abs(p[:,0])<.025)
    if n[front,2].mean()<0:
        f=f[:,::-1]
        n=-n
    arrays=[p.astype('<f4'),n.astype('<f4'),f.astype('<u4').ravel()]
    doc=dict(asset=dict(version='2.0',copyright=CREDIT+' '+LICENSE+' AGE statistical reconstruction.'),
             scene=0,scenes=[dict(nodes=[0])],nodes=[dict(mesh=0,name=k)],
             materials=[dict(name='Neutral clay', doubleSided=True, pbrMetallicRoughness=dict(
                 baseColorFactor=[.42,.42,.42,1.],metallicFactor=0.,roughnessFactor=.76))],
             meshes=[dict(primitives=[dict(attributes=dict(POSITION=0,NORMAL=1),indices=2,material=0)])],
             buffers=[{}],bufferViews=[],accessors=[])
    data=bytearray()
    for i,arr in enumerate(arrays):
        doc['bufferViews'].append(dict(buffer=0,byteOffset=len(data),byteLength=arr.nbytes))
        doc['accessors'].append(dict(bufferView=i,componentType=5125 if i==2 else 5126,
                                     count=len(arr),type='SCALAR' if i==2 else 'VEC3'))
        data.extend(arr.tobytes())
    doc['accessors'][0].update(min=arrays[0].min(0).tolist(),max=arrays[0].max(0).tolist())
    return encode(doc,data)


def run(write=False,replay=False):
    m=load()
    archive={}
    for k in ACTORS:
        path=ROOT/'actors'/k/'identity.at'
        recipe=read_json(path)
        neutral=(folder(k,'old')/(k+'.glb')).read_bytes()
        for mode,blob in zip(('base','bare','styled'),rebuild(recipe,neutral)):
            require(sha256(blob).hexdigest()==digest(folder(k,mode)/(k+'.glb')), 'Cannot replay '+mode)
        old,buf=parse(neutral)
        attr=old['meshes'][0]['primitives'][0]['attributes']
        center=channel(old,buf,attr['POSITION'])[marks()['tip']].astype(float)
        coeff=np.asarray(recipe['controls']['coefficients'])
        files=source(WORK,k)
        cfg=rig(files,'studio',['front','angle35','profile'])
        del cfg['entities'][1]['clip']
        variants={}
        for name,c in [('mean',np.zeros_like(coeff)),('fitted',coeff)]:
            xyz=reconstruct(m['mean'],m['modes'],c)
            # Center at the original nose tip and offset the front mask to
            # actor world coordinates without changing the historical camera.
            blob=shell(xyz*.001,m['faces'],k)
            cfg['entities'][1]['position']=center.tolist()
            dest=ROOT/'basis'/k/name
            record(dest/(k+'.glb'),blob,write)
            record(dest/'stage.age3d.at',files['stage'].read_bytes(),write)
            group=run_view(seal(WORK),dest,'studio',cfg,write,replay)
            variants[name]=dict(pin=sha256(blob).hexdigest(),view=group)
        require(variants['mean']['view']['world']==variants['fitted']['view']['world'],
                'Unmatched statistical shell')
        src,_=mesh(neutral,k)
        q,_=mesh((folder(k,'base')/(k+'.glb')).read_bytes(),k)
        impact={}
        for n,override in [('hsrd_off',dict(scan=0.)),('mean',dict(coefficients=[0.]*len(coeff)))]:
            ablated,_=shape(neutral,k,dict(recipe['controls'],**override))
            v,_=mesh(ablated,k)
            delta=np.linalg.norm(q-v,axis=1)
            require(delta.max()>.001,'Inactive scan contribution')
            impact[n]=dict(max_mm=float(delta.max()),vertices_over_10um=int((delta>.01).sum()),
                           rms_mm=float(np.sqrt(np.mean(delta[np.any(src!=q,1)]**2))))
        archive[k]=dict(preset=digest(path),bytes=path.stat().st_size,variants=variants,impact=impact)
        print(k,impact,flush=True)
    save(ROOT/'basis/actors.json',dict(actors=archive,count=12,renderer=digest(seal(WORK))),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    opt=cli.add_mutually_exclusive_group()
    opt.add_argument('--write',action='store_true')
    opt.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
