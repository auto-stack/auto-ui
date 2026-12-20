"""AGE V10 native .af9 + world LOD integration: compare six frames to explicit GLBs.

The medium mesh preserves the identity, vertex weights, animated oral inserts
and eye chart. The distance switch always uses the full animation and maps.
"""
from argparse import ArgumentParser
from copy import deepcopy
from hashlib import sha256
from pathlib import Path
import math
import shutil
from tempfile import TemporaryDirectory

import numpy as np

from bake import WORK,call,atom,write_json
from face_v6_views import pair
from face_v8_base import Head
from face_v8_topology import Grid,edge_audit
from face_v9_size import pack,unpack
from mv_measure import read_json,digest,rgb
from nose_v5_mesh import parse,channel,repack
from verify import require

# Two passes inside the dead band approach from opposite directions.
DISTANCES=[1.35,2.08,2.28,1.92,1.72,2.38]
LEVELS=[0,0,1,1,0,1]
NAMES=['near','out_band','far','in_band','return','away']
KEYS=['full','medium']


def reduce_head(blob,key,work):
    """Reduce the registered surface before adding the medium groom.

    Reuse the V7 triangle order. Preserve all appended lower teeth and
    all V10 morph channels; remove only known surface refinements.
    """
    v8=work/'face-v8-review'
    old=read_json(v8/'shape.json')[key]
    original=read_json(work/'face-v9-lab/surface/surface.json')['cases'][key]['stats']
    actor,folder=pair(v8,key)
    head=Head(folder/(key+'.glb'),actor)
    grid=Grid(head)
    doc,buf=parse(blob)
    mesh,=doc['meshes']
    prim,=mesh['primitives']
    names=mesh['extras']['targetNames']
    read=lambda k:channel(doc,buf,k)
    attrs=prim['attributes']
    rows=len(read(attrs['POSITION']))
    f=read(prim['indices']).reshape(-1,3).astype(int)
    n=len(head.p)
    first=n+len(grid.edges)
    last=old['full_rows']
    start=original['vertices']
    require(doc['nodes'][0]['name']==actor and len(names)==len(prim['targets'])>=4 and
            n==old['original_rows'] and first<last<start<rows,'Expected registered V10 pre-hair model')
    v8_source=pair(v8,key,True)[1]/(key+'.glb')
    require(digest(v8_source)==old['glb_sha256'],'V8 reference hash')
    doc0,b0=parse(v8_source.read_bytes())
    prior=doc0['meshes'][0]['primitives'][0]
    for name in ('JOINTS_0','WEIGHTS_0'):
        require(np.array_equal(read(attrs[name])[:last],channel(doc0,b0,prior['attributes'][name])),
                'V8 skin layout mismatch')
    ribbons=channel(doc0,b0,prior['indices']).reshape(-1,3)[len(grid.faces):].astype(int)
    require(np.array_equal(f[((f>=first)&(f<last)).all(1)],ribbons),'Lash layout mismatch')
    added=f[(f>=start).all(1)]
    require(len(added)>0 and len(added)+original['triangles']==len(f)
            and added.min()==start and added.max()==rows-1,'Expected isolated V10 oral inserts')
    selected=np.r_[0:n,first:last,start:rows]
    indices=np.vstack([head.f,ribbons-first+n,added-start+n+last-first]).astype('<u4')
    streams={prim['indices']:indices.reshape(-1,1)}
    for idx in [*attrs.values(),*(i for t in prim['targets'] for i in t.values())]:
        require(len(read(idx))==rows,'Vertex count drift')
        streams[idx]=read(idx)[selected]
    xyz=read(attrs['POSITION'])[:n]
    _,rev=np.unique(xyz,axis=0,return_inverse=True)
    require(edge_audit(rev.ravel()[head.f])==old['old'],'Changed welded mesh connectivity')
    doc['asset']['copyright']+=' AGE V10 medium detail. Original animations and V10 oral geometry retained.'
    return repack(doc,buf,streams)


def stats(blob):
    d,b=parse(blob)
    m=d['meshes'][0]
    pr=m['primitives'][0]
    return dict(sha256=sha256(blob).hexdigest(),bytes=len(blob),
                vertices=len(channel(d,b,pr['attributes']['POSITION'])),
                triangles=len(channel(d,b,pr['indices']))//3,targets=m['extras']['targetNames'])


def models(work,key,folder):
    if folder:
        from face_v10_hair import bake
        high=(folder/(key+'.glb')).read_bytes()
        raw=(folder/'base.glb').read_bytes()
        reduced=reduce_head(raw,key,work)
        low,_=bake(reduced,key,level='medium')
    else:
        before=work/'face-v9-lab/size/standalone/native'
        high,low=[unpack((before/(key+'-'+n+'.af9')).read_bytes()) for n in ('full','lod')]
    levels=[stats(high),stats(low)]
    require(levels[0]['targets']==levels[1]['targets'] and
            levels[0]['triangles']>levels[1]['triangles'],'LOD animation mismatch')
    return (high,low),levels


def scene(work,key,version):
    def eye(center,d,a):
        return (np.array(center)+d*np.array([math.sin(a),0.,math.cos(a)])).tolist()
    rig=read_json(work/'face-v8-review/after'/(key+'_whole.json'))
    center=rig['shots'][0]['target']
    times=[0.,3.,5.25,6.50,2.40,6.80] if version==10 else [0.,3.,1.8,0.,2.4,3.]
    angles=[0.,.40,.52,.22,0.,-.41]
    rig['shots']=[dict(name=name,eye=eye(center,d,a),target=center,fov=14.,time=t,subjects=[key])
                  for name,d,t,a in zip(NAMES,DISTANCES,times,angles)]
    return rig,center


def build(work,exe,key,out,folder):
    require(not out.exists(),'Use a fresh output directory')
    (full,low),levels=models(work,key,folder)
    out.mkdir(exist_ok=False,parents=True)
    stage=work/'face-v8-review/after/stage.age3d.at'
    shutil.copyfile(stage,out/stage.name)
    for name,blob,info in zip(KEYS,[full,low],levels):
        (out/(name+'.glb')).write_bytes(blob)
        compressed=pack(blob)
        require(unpack(compressed)==blob,'Failed offline byte recovery')
        (out/(name+'.af9')).write_bytes(compressed)
        info['af9_bytes']=len(compressed)
        info['af9_sha256']=sha256(compressed).hexdigest()
    # Independent standalone files and an optional patch sharing the full asset.
    patch=pack(low,full)
    require(unpack(patch,full)==low,'Invalid delta')
    (out/'medium-patch.af9').write_bytes(patch)
    rig,center=scene(work,key,10 if folder else 9)
    band=dict(source='medium.af9',distance=2.,hysteresis=.08,center=center)
    versions=dict(full=dict(source='full.glb'),medium=dict(source='medium.glb'),
                  auto=dict(source='full.af9',lod=band),
                  patch=dict(source='full.af9',lod=dict(band,source='medium-patch.af9',base='full.af9')))
    for name,asset in versions.items():
        doc=deepcopy(rig)
        doc['entities'][1]['asset']=asset
        atom(exe,out,name,doc)
        src=name+'.age3d.at'
        stats=call(exe,out,'validate',src)['stats']
        result=call(exe,out,'check',src,out/name,'--ssaa',2)
        require(result['passed'] and result['stats']==stats,'AGE world changed')
        print(key,name,result['adapter'],result['backend'],stats['unique_triangles'],stats['lod_triangles'],flush=True)
    call(exe,out,'bundle','auto.age3d.at','bundle')
    call(exe,out,'atomize','patch.age3d.at','source')
    verify_result(work,exe,key,out,levels,True)


def verify_result(work,exe,key,out,levels=None,write=False,replay=False):
    path=out/'runtime.json'
    if not write:
        prior=read_json(path)
        key=prior['actor']
        levels=prior['levels']
    for name,level in zip(KEYS,levels):
        require(digest(out/(name+'.glb'))==level['sha256'] and
                digest(out/(name+'.af9'))==level['af9_sha256'],'Packed asset changed')
    shots={}
    for name in ['full','medium','auto','patch']:
        scene=name+'.age3d.at'
        report=read_json(out/name/'report.json')
        live=call(exe,out,'validate',scene)
        require(report['passed'] and report['stats']==live['stats'] and
                [r['name'] for r in report['shots']]==NAMES,'Invalid shots')
        if replay:
            with TemporaryDirectory() as temp:
                new=call(exe,out,'check',scene,Path(temp)/'repeat','--ssaa',2,'--baseline',name)
                require(new['passed'] and all(s['inspection']['baseline_mae']==0 for s in new['shots']),
                        'Replay changed')
        shots[name]=report
    require(all(shots[key]['stats']['model_texture_bytes']==shots['full']['stats']['model_texture_bytes']
                for key in shots),'Textures not shared')
    rows=[]
    for idx,name in enumerate(NAMES):
        level=LEVELS[idx]
        filename=name+'.png'
        ref=rgb(out/KEYS[level]/filename)
        delta=np.abs(ref.astype(float)-rgb(out/KEYS[1-level]/filename))
        for mode in ('auto','patch'):
            sel,=shots[mode]['shots'][idx]['lod'][key]
            require(sel['level']==level and sel['triangles']==levels[level]['triangles'] and
                    sel['vertices']==levels[level]['vertices'],'Wrong selected mesh')
            require(np.array_equal(ref,rgb(out/mode/filename)),'Selected frame differs from explicit GLB')
        rows.append(dict(name=name,distance=DISTANCES[idx],level=level,triangles=sel['triangles'],
                         selected_mae=0.,full_vs_medium_mae=float(delta.mean()),
                         sha256=digest(out/'auto'/filename)))
    for folder,names in [('bundle',['full.af9','medium.af9']),('source',['full.af9','medium-patch.af9'])]:
        require(all(digest(out/folder/f)==digest(out/f) for f in names)
                and not list((out/folder).rglob('*.glb')),'Unexpected bundle closure')
    result=dict(actor=key,renderer=digest(exe),levels=levels,shots=rows,
                patch_bytes=(out/'medium-patch.af9').stat().st_size,
                textures=shots['auto']['stats']['model_texture_bytes'],
                packed_bytes=shots['auto']['stats']['packed_bytes'],
                patch_world_bytes=shots['patch']['stats']['packed_bytes'],
                adapter=shots['auto']['adapter'],backend=shots['auto']['backend'])
    if write:
        write_json(path,result)
    require(result==read_json(path),'Runtime report drift')
    print(path,[s['level'] for s in rows],max(s['selected_mae'] for s in rows),flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--exe',type=Path)
    cli.add_argument('--input',type=Path,help='V10 folder with base.glb and groomed f1.glb or m1.glb')
    cli.add_argument('--actor',choices=('f1','m1'),default='f1',help='Source actor when writing. Verification uses the recorded actor.')
    cli.add_argument('--out',required=True,type=Path)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    work=args.work.resolve()
    exe=(args.exe or work/'face-v10-lab/runtime/age-asset.exe').resolve()
    if args.write:
        build(work,exe,args.actor,args.out.resolve(),args.input)
    else:
        verify_result(work,exe,args.actor,args.out.resolve(),replay=args.replay)
