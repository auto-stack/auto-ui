"""Build two V11 portraits and the matched V10 controls. Verify existing work by default."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import numpy as np

from bake import WORK,call,atom
from face_v8_lights import scene_for
from face_v9_surface_review import record
from face_v10 import save,render
from face_v10_check import audit,readback
from face_v10_motion import NAMES
from face_v10_hair import bake as hair10
from face_v11_eye import bake as eyes
from face_v11_lip import bake as lips,EXTRA,BEATS
from face_v11_hair import bake as hair
from face_v11_skin import bake as skin
from face_v11_spectra import population
from mv_measure import read_json,digest
from nose_v5_mesh import parse,repack,channel
from verify import require

SPEC=Path(__file__).with_suffix('.at')
CONFIG=read_json(SPEC)
ACTORS=tuple(CONFIG['people'])
MODES=('old','geometry','features','bare','styled10','groom10','styled')
LIGHTS=('old','geometry','features','bare')
TARGETS=tuple(NAMES)+tuple(EXTRA)


def inputs(work,k):
    old=work/'face-v10-lab'
    path=old/'actors'/k
    base=CONFIG['people'][k]
    for file,sha in [(path/'base.glb',base['bare']),(path/(k+'.glb'),base['full']),
                     (path/'portrait.json',base['rig']),(old/'runtime/age-asset.exe',CONFIG['v10_renderer']),
                     (work/'face-v9-lab/surface/refs/adult-face.png',CONFIG['reference'])]:
        require(digest(file)==sha,'V10 baseline drift '+str(file))
    return path


def signed(blob,*,targets=len(NAMES)):
    """Hash the actual surface inputs, independent of GLB padding or accessor offsets."""
    import json
    d,b=parse(blob)
    pr=d['meshes'][0]['primitives'][0]
    def sha(parts):
        h=sha256()
        for row in parts:
            h.update(len(row).to_bytes(8,'little'))
            h.update(row)
        return h.hexdigest()
    def image(i):
        view=d['bufferViews'][i['bufferView']]
        offset=view['byteOffset']
        return b[offset:offset+view['byteLength']]
    def value(i):
        return channel(d,b,i).tobytes()
    a=pr['attributes']
    mat=[json.dumps([d.get(n) for n in ('materials','textures','samplers')],sort_keys=True).encode(),
         value(a['TEXCOORD_0']),value(a['COLOR_0']),*map(image,d['images'])]
    geo=[value(pr['indices'])]+[value(a[n]) for n in ('POSITION','NORMAL','JOINTS_0','WEIGHTS_0')]
    geo.extend(value(i) for t in pr['targets'][:targets] for i in (t['POSITION'],t['NORMAL']))
    return dict(geometry=sha(geo),material=sha(mat))


def swap_geometry(prior,current):
    """Use V10 images, UVs, vertex colours, flags, material, joints and timeline byte for byte."""
    old,a=parse(prior)
    new,b=parse(current)
    p,q=[d['meshes'][0]['primitives'][0] for d in (old,new)]
    require(np.array_equal(channel(old,a,p['indices']),channel(new,b,q['indices'])),
            'Geometry comparison requires identical connectivity')
    out={}
    for left,right in [(p['attributes'],q['attributes']),*zip(p['targets'],q['targets'])]:
        for n in ('POSITION','NORMAL'):
            require(channel(old,a,left[n]).shape==channel(new,b,right[n]).shape,'Unpaired topology')
            out[left[n]]=channel(new,b,right[n])
    result=repack(old,a,out)
    check=signed(result)
    require(check['material']==signed(prior)['material'] and check['geometry']==signed(current)['geometry'],
            'Material or geometry changed in isolation')
    return result


def confirm_track(before,after,k):
    *_,(time,w)=readback(before,k)
    *_,(new,z)=readback(after,k,names=TARGETS)
    n=len(time)
    require(np.array_equal(time,new[:n]) and np.array_equal(w,z[:n,:len(NAMES)]) and
            not z[:n,len(NAMES):].any() and np.allclose(new[n::2],list(BEATS.values())) and
            np.array_equal(z[n::2,len(NAMES):],np.eye(len(EXTRA))),'Mismatched action track')
    return dict(keys=len(new),end=float(new[-1]),morphs=list(TARGETS))


def build(work,k,root):
    prior=inputs(work,k)
    actors=root/'actors'/k
    recipe=dict(actor=k,config=digest(SPEC),assets={})
    def put(mode,blob):
        dest=actors/mode
        record(dest/(k+'.glb'),blob,True)
        record(dest/'stage.age3d.at',(prior/'stage.age3d.at').read_bytes(),True)
        recipe['assets'][mode]=dict(sha256=sha256(blob).hexdigest(),bytes=len(blob),**signed(blob))
        print(k,mode,len(blob),flush=True)
    old=(prior/'base.glb').read_bytes()
    put('old',old)
    staged,recipe['lip']=lips(old,k)
    features,recipe['eye']=eyes(staged,k)
    put('features',features)
    recipe['track']=confirm_track(old,features,k)
    put('geometry',swap_geometry(old,features))
    bare,recipe['skin']=skin(features,k,population(work/'face-v11-lab/spectra'))
    put('bare',bare)
    require(recipe['assets']['bare']['geometry']==recipe['assets']['features']['geometry'],
            'Skin pass moved the face')
    put('styled10',(prior/(k+'.glb')).read_bytes())
    control,_=hair10(bare,k)
    put('groom10',control)
    del control
    final,recipe['hair']=hair(bare,k)
    put('styled',final)
    save(actors/'build.json',recipe,True)


def camera(prior,mode):
    data=read_json(prior/'portrait.json')
    # All variants use the same original target, lights and times. Extra
    # lip channels have no V10 counterpart and are shown separately.
    if mode not in ('old','geometry','styled10'):
        data['shots'].extend(dict(data['shots'][0],name=n,time=t) for n,t in BEATS.items())
    return data


def illumination(work,exe,dest,k,light,write):
    cfg=scene_for(work/'face-v8-review',k,light)
    name='sun_'+light
    src=name+'.age3d.at'
    out=dest/name
    if write and not (dest/src).exists():
        atom(exe,dest,name,cfg)
    require(read_json(dest/(name+'.json'))==cfg,'Light drift')
    if write and not (out/'report.json').exists():
        call(exe,dest,'check',src,out,'--ssaa',2)
    data=read_json(out/'report.json')
    row,=data['shots']
    require(data['passed'] and data['ssaa']==2 and row['subjects'][k]>0 and
            not row['inspection']['failures'] and row['name']==light,'Invalid relighting')
    return dict(scene=digest(dest/src),png=digest(out/row['file']))


def capture(work,k,root,exe,step):
    prior=inputs(work,k)
    actors=root/'actors'/k
    manifest=read_json(actors/'build.json')
    require(manifest['config']==digest(SPEC),'Rig configuration changed')
    data=dict(renderer=digest(exe),cases={},lights={})
    write=step=='capture'
    for mode in MODES:
        dest=actors/mode
        source=dest/(k+'.glb')
        require(digest(source)==manifest['assets'][mode]['sha256'],'Stale '+mode)
        cfg=camera(prior,mode)
        rec=render(exe,dest,cfg,write)
        print(k,mode,len(rec['png']),rec['adapter'],flush=True)
        if mode=='styled10':
            require(rec['png']==read_json(prior/'capture.json')['png'],'V10 compatibility regression')
        if mode=='old':
            bare=read_json(prior.parents[1]/'bare'/k/'capture.json')['png']
            require(all(rec['png'][n]==v for n,v in bare.items()),'V10 bare regression')
        data['cases'][mode]=rec
        if mode in LIGHTS:
            data['lights'][mode]={light:illumination(work,exe,dest,k,light,write) for light in CONFIG['lights']}
        if step=='replay':
            with TemporaryDirectory(dir=root) as folder:
                tmp=Path(folder)/'frames'
                report=call(exe,dest,'check','portrait.age3d.at',tmp,'--ssaa',2)
                require(report['passed'] and rec['png']=={row['name']:digest(tmp/row['file'])
                        for row in report['shots']},'Replayed image mismatch')
    for light in CONFIG['lights']:
        require(len({row[light]['scene'] for row in data['lights'].values()})==1,'Lights changed')
    save(actors/'renders.json',data,write)


def contacts(work,k,root,run):
    folder=root/'actors'/k
    model=folder/'styled'/(k+'.glb')
    file=folder/'contacts.json'
    if run:
        ref=work/'face-v9-lab/surface/after'/(k+'.glb')
        report=audit(model.read_bytes(),k,ref.read_bytes(),names=TARGETS)
        report['source']=digest(model)
        save(file,report,True)
    data=read_json(file)
    require(data['source']==digest(model),'Stale contact data')
    for reg in ('orbital','oral'):
        item=data[reg]
        require(len(item['poses'])==59 and not any(item['peak_flips'].values()) and not item['degenerate']
                and not item['peak_counts']['skin_skin'],'Contact or topology regression '+k)
    require(not any(data['oral']['peak_counts'].values()),'Oral intersection '+k)
    require(all(0.<lo<=hi<.26 for lo,hi in data['closed_mm'].values()),'Lid closure regression')


def process(work,k,root,exe,step):
    if step in ('build','all'):
        build(work,k,root)
    if step in ('capture','all','replay','verify'):
        capture(work,k,root,exe,'capture' if step=='all' else step)
    if step in ('audit','all','verify'):
        contacts(work,k,root,step!='verify')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--step',choices=('build','capture','audit','verify','replay','all'),default='verify')
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--out',type=Path)
    cli.add_argument('--exe',type=Path)
    cli.add_argument('--actors',nargs='+',choices=ACTORS,default=ACTORS)
    args=cli.parse_args()
    base=args.work.resolve()
    root=(args.out or base/'face-v11-lab').resolve()
    exe=(args.exe or root/'runtime/age-asset.exe').resolve()
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs=[pool.submit(process,base,k,root,exe,args.step) for k in args.actors]
        for job in jobs:
            job.result()
