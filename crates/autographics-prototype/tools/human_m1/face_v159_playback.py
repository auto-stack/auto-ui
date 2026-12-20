"""Pack the editable head and a separate skinned groom in one AGE GLB.

The groom has no expression offsets. Split its vertex range, retaining both
joint influences and the static atlas. This avoids dense zero morph arrays.
"""
from argparse import ArgumentParser
from hashlib import sha256
import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import source,run_view
from face_v152_runtime import seal
from face_v153 import scene
from face_v154 import PLAN as REFS
from face_v159 import ROOT,ACTORS,load
from face_v159_sequence import append
from face_v159_source import subjects
from face_v159_transfer import DEST as CURVES, MODES
from mv_measure import read_json,digest
from nose_v5_mesh import parse,channel,repack
from nose_portrait import encode
from verify import require

DEST=ROOT/'playback'


def compile_clip(k,mode,blob):
    doc,data=parse(load(k,'prior' if mode=='prior' else 'styled'))
    src,b=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    bare=src['meshes'][0]['primitives'][0]
    shape=src['animations'][0]['samplers']
    require(shape==doc['animations'][0]['samplers'] and len(doc['meshes'])==1,'Rig schema')
    patches={i:channel(src,b,i) for m in shape for i in [m['input'],m['output']]}
    n=src['accessors'][bare['attributes']['POSITION']]['count']
    tail={}
    for name,i in pr['attributes'].items():
        values=channel(doc,data,i)
        patches[i]=values[:n]
        tail[i]=values[n:]
        require(np.array_equal(patches[i],channel(src,b,bare['attributes'][name])),'Base '+name)
    for a,t in zip(pr['targets'],bare['targets']):
        for name,i in a.items():
            values=channel(doc,data,i)
            patches[i]=values[:n]
            require(not values[n:].any() and np.array_equal(patches[i],channel(src,b,t[name])),
                    'Nonzero groom or changed head '+name)
    index=pr['indices']
    tri=channel(doc,data,index).reshape(-1,3)
    first=tri[:,0]<n
    require(np.all((tri<n)==first[:,None]),'Triangle shared between head and hair')
    patches[index]=tri[first].reshape(-1,1)
    tail[index]=(tri[~first]-n).astype('<u4').reshape(-1,1)
    require(np.array_equal(patches[index].ravel(),channel(src,b,bare['indices']).ravel()),'Head triangles')
    doc['asset']['copyright']=src['asset']['copyright']
    doc,buf=parse(repack(doc,data,patches))
    buf=bytearray(buf)
    node=doc['meshes'][0]
    pr=node['primitives'][0]
    for t in bare['targets'][len(pr['targets']):]:
        pr['targets'].append({k:append(doc,buf,channel(src,b,i)) for k,i in t.items()})
    node['weights']=src['meshes'][0]['weights']
    node['extras']=src['meshes'][0]['extras']
    def push(i):
        arr=tail[i]
        desc=dict(doc['accessors'][i])
        view=dict(doc['bufferViews'][desc['bufferView']])
        require(desc.get('byteOffset',0)==0 and 'byteStride' not in view,'Packed channels only')
        view.update(byteOffset=len(buf),byteLength=arr.nbytes)
        buf.extend(arr.tobytes())
        buf.extend(bytes((-len(buf))%4))
        desc.update(bufferView=len(doc['bufferViews']),count=len(arr))
        if 'min' in desc:desc.update(min=arr.min(0).tolist(),max=arr.max(0).tolist())
        doc['bufferViews'].append(view)
        doc['accessors'].append(desc)
        return len(doc['accessors'])-1
    hair=dict(material=pr['material'],indices=push(index),attributes={k:push(i) for k,i in pr['attributes'].items()})
    doc['meshes'].append(dict(name='groom',primitives=[hair]))
    doc['scenes'][0]['nodes'].append(len(doc['nodes']))
    doc['nodes'].append(dict(mesh=1,skin=doc['nodes'][0]['skin'],name='groom'))
    out=encode(doc,buf)
    require(len(out)<128*1024*1024,'Clip over budget')
    return out,audit(out,blob)


def audit(out,blob):
    doc,data=parse(out)
    src,b=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    bare=src['meshes'][0]['primitives'][0]
    require(doc['animations']==src['animations'] and len(doc['meshes'])==2 and
            doc['meshes'][0]['weights']==src['meshes'][0]['weights'] and
            doc['meshes'][0]['extras']==src['meshes'][0]['extras'],'Animation metadata')
    def identical(i,j):
        require(np.array_equal(channel(doc,data,i),channel(src,b,j)),'Changed channel')
    for s in src['animations'][0]['samplers']:
        for i in (s['input'],s['output']):identical(i,i)
    for a,t in zip([pr['attributes']]+pr['targets'],[bare['attributes']]+bare['targets'],strict=True):
        for name,i in a.items():identical(i,t[name])
    identical(pr['indices'],bare['indices'])
    return dict(channels=len(pr['targets']),head_channels_identical=True)


def take(key,k,mode,write,replay):
    old=CURVES/key/k/mode
    base=DEST/key/k/mode
    name=k+'.glb'
    info=read_json(old/'model.json')
    blob=(old/name).read_bytes()
    require(sha256(blob).hexdigest()==info['model'],'Changed editable clip')
    if replay:
        out=(base/name).read_bytes()
        stats=audit(out,blob)
    else:
        out,stats=compile_clip(k,mode,blob)
        record(base/name,out,write)
    record(base/'stage.age3d.at',(old/'stage.age3d.at').read_bytes(),write)
    cfg=scene(source(WORK,k),k,'studio',REFS[k]['yaw'])
    camera=cfg['shots'][0]
    cfg['shots']=[dict(camera,name='p'+tag,time=min(i*.1,(len(info['frames'])-1)*.1-.00001))
                  for i,tag in enumerate(info['frames'])]
    view=run_view(seal(WORK),base,'studio',cfg,write,replay)
    require(len({r['png'] for r in view['frames'].values()})==len(info['frames']),'Frozen track')
    report=dict(model=sha256(out).hexdigest(),input=info['model'],size=len(out),view=view,
                renderer=digest(seal(WORK)),**stats)
    save(base/'capture.json',report,write)
    print(key,k,mode,len(out),stats,flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    for key in subjects():
        for k in ACTORS:
            for mode in MODES:
                take(key,k,mode,args.write,args.replay)
