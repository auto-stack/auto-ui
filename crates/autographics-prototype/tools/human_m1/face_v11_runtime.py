"""Two V11 AF9 tiers and AGE playback with animated close and distant shots."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from copy import deepcopy
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK,atom,call
from face_v9_size import pack,unpack
from face_v10 import save
from face_v10_check import audit,readback
from face_v10_runtime import KEYS,scene,stats,verify_result
from face_v11 import ACTORS,TARGETS,BEATS
from face_v11_hair import bake
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require


def face_rows(bare,variant):
    """Check the entire shared surface, animation, skinning and material prefix."""
    d,b=parse(bare)
    doc,buf=parse(variant)
    source=d['meshes'][0]['primitives'][0]
    styled=doc['meshes'][0]['primitives'][0]
    require(len(source['targets'])==len(styled['targets'])==len(TARGETS),'Wrong target count')
    streams=[(source['attributes'],styled['attributes']),
             ({'indices':source['indices']},{'indices':styled['indices']}),
             *zip(source['targets'],styled['targets'])]
    for slot,(left,right) in enumerate(streams):
        require(left.keys()==right.keys(),'Inconsistent attribute set')
        for name,i in left.items():
            x,y=channel(d,b,i),channel(doc,buf,right[name])
            require(len(y)>len(x) and np.array_equal(x,y[:len(x)]),'Face rows changed '+name)
            if slot>=2:
                require(not y[len(x):].any(),'Facial motion leaked onto scalp')
    require(d['animations']==doc['animations'],'Animation graph changed')
    for clip in d['animations']:
        for sampler in clip['samplers']:
            for key in ('input','output'):
                i=sampler[key]
                require(np.array_equal(channel(d,b,i),channel(doc,buf,i)),'Sampler drift')


def models(source,k):
    manifest=read_json(source/'build.json')
    def get(mode):
        glb=source/mode/(k+'.glb')
        require(digest(glb)==manifest['assets'][mode]['sha256'],'Stale '+mode+' input')
        return glb.read_bytes()
    full=get('styled')
    bare=get('bare')
    # The old coarse face introduces intersections at the lip seal. Keep the
    # entire facial refinement in both tiers and simplify only the groom.
    low,_=bake(bare,k,level='medium')
    levels=[stats(full),stats(low)]
    require(all(x['targets']==list(TARGETS) for x in levels)
            and levels[0]['triangles']>levels[1]['triangles'],'Wrong V11 layout')
    def images(blob):
        d,b=parse(blob)
        for entry in d['images']:
            view=d['bufferViews'][entry['bufferView']]
            j=view['byteOffset']
            yield sha256(b[j:j+view['byteLength']]).digest()
    require(list(images(full))==list(images(low)),'LOD atlas mismatch')
    face_rows(bare,full)
    face_rows(bare,low)
    return (full,low),levels


def contacts(work,out,k,write):
    high=out/'full.glb'
    low=out/'medium.glb'
    times,keys=readback(low.read_bytes(),k,names=TARGETS)[3]
    other,weights=readback(high.read_bytes(),k,names=TARGETS)[3]
    require(np.array_equal(times,other) and np.array_equal(keys,weights),'Medium rig changed')
    sample=np.sort(np.r_[times,.5*(times[:-1]+times[1:])])
    require(len(sample)==59 and len(TARGETS)==13,'Incomplete V11 clip')
    ref=work/'face-v9-lab/surface/after'/(k+'.glb')
    result=audit(low.read_bytes(),k,ref.read_bytes(),names=TARGETS)
    primary=read_json(out.parents[1]/'actors'/k/'contacts.json')
    require(primary.pop('source')==digest(high) and result==primary,'Contact mismatch between tiers')
    result.update(full=digest(high),medium=digest(low),times=len(sample),targets=TARGETS)
    for name in ('oral','orbital'):
        report=result[name]
        rows=report['poses']
        require(len(rows)==len(sample),'Incomplete medium audit')
        report.update(flipped=max(sum(r['flips'].values()) for r in rows),
                      pairs=max(r['total'] for r in rows),skin_crossings=report['peak_counts']['skin_skin'])
        require(not (report['skin_crossings'] or report['flipped'] or report['degenerate'])
                and (name!='oral' or report['pairs']==0),'Reduced mesh motion regression')
    save(out/'contacts.json',result,write)


def build(work,lab,exe,k):
    source=lab/'actors'/k
    out=lab/'runtime'/k
    (full,low),levels=models(source,k)
    out.mkdir(exist_ok=False,parents=True)
    for name,blob,info in zip(KEYS,(full,low),levels):
        (out/(name+'.glb')).write_bytes(blob)
        packed=pack(blob)
        require(unpack(packed)==blob,'Independent AF9 decode mismatch')
        (out/(name+'.af9')).write_bytes(packed)
        info.update(af9_bytes=len(packed),af9_sha256=sha256(packed).hexdigest())
    patch=pack(low,full)
    require(unpack(patch,full)==low,'Delta AF9 decode mismatch')
    (out/'medium-patch.af9').write_bytes(patch)
    stage='stage.age3d.at'
    (out/stage).write_bytes((source/'styled'/stage).read_bytes())
    rig,center=scene(work,k,10)
    # Keep the V10 distances, orientations, hysteresis and two initial
    # expressions. Exercise all four additional V11 actions during switches.
    for shot,t in zip(rig['shots'][2:],BEATS.values()):
        shot['time']=t
    band=dict(source='medium.af9',distance=2.,hysteresis=.08,center=center)
    modes=dict(full=dict(source='full.glb'),medium=dict(source='medium.glb'),
               auto=dict(source='full.af9',lod=band),
               patch=dict(source='full.af9',lod=dict(band,source='medium-patch.af9',base='full.af9')))
    for name,asset in modes.items():
        doc=deepcopy(rig)
        doc['entities'][1]['asset']=asset
        atom(exe,out,name,doc)
        result=call(exe,out,'check',name+'.age3d.at',out/name,'--ssaa',2)
        require(result['passed'] and result['ssaa']==2,'AGE check failed')
        print(k,name,result['backend'],len(result['shots']),flush=True)
    call(exe,out,'bundle','auto.age3d.at','bundle')
    call(exe,out,'atomize','patch.age3d.at','source')
    verify_result(work,exe,k,out,levels,write=True)
    contacts(work,out,k,True)


def check(work,lab,exe,k,replay):
    out=lab/'runtime'/k
    source=lab/'actors'/k
    (high,low),levels=models(source,k)
    for name,blob,info in zip(KEYS,(high,low),levels):
        require(info['sha256']==digest(out/(name+'.glb')),'Stale '+name+' runtime')
        require(unpack((out/(name+'.af9')).read_bytes())==blob,'Invalid '+name+' payload')
    require(unpack((out/'medium-patch.af9').read_bytes(),high)==low,'Invalid patch payload')
    verify_result(work,exe,k,out,replay=replay)
    contacts(work,out,k,False)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--lab',type=Path)
    cli.add_argument('--exe',type=Path)
    cli.add_argument('--actors',nargs='+',choices=ACTORS,default=ACTORS)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    work=args.work.resolve()
    lab=(args.lab or work/'face-v11-lab').resolve()
    exe=(args.exe or lab/'runtime/age-asset.exe').resolve()
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs=[pool.submit(build,work,lab,exe,k) if args.write else
              pool.submit(check,work,lab,exe,k,args.replay) for k in args.actors]
        for job in jobs:
            job.result()
