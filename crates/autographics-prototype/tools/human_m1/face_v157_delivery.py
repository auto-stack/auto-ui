"""Transfer the dense smile and export the two alternatives from compact local recipes."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11 import audit,TARGETS
from face_v152_capture import source,run_view
from face_v152_runtime import seal
from face_v153 import scene,old_groom,validate_prefix
from face_v157 import (ACTORS,ROOT,PLAN,EXTRA,REFERENCES,folder,previous,jaw,
                       fixation,optics,config)
from face_v157_lights import PILOT
from face_v157_smile_dense import bake as dense, PLAN as MOTION, measure
from nose_v5_mesh import parse,channel
from mv_measure import digest,read_json
from verify import require


def load(k,mode):
    path=folder(k,mode)
    blob=(path/(k+'.glb')).read_bytes()
    require(sha256(blob).hexdigest()==read_json(path/'model.json')['sha256'],'Wrong head')
    return blob


def rebuild(recipe):
    k=recipe.get('actor')
    require(k in ACTORS and set(recipe)=={'version','actor','sources','jaw','smile','fixation','optics','method'}
            and recipe['version']=='15.7' and recipe['method'] in ('dense','guard')
            and recipe['sources']=={n:PLAN[k][n] for n in ('skin','color','surface')},'Invalid preset')
    limited=recipe['method']=='guard'
    require(limited==recipe['jaw'].get('guard',False),'Unexpected jaw mode')
    base,shape=jaw(previous(k,'old'),k,recipe['jaw'])
    moving,action=dense(base,k,recipe['smile'])
    neutral,eyes=fixation(moving,k,recipe['fixation'])
    info=dict(shape=shape,smile=action,eyes=eyes)
    if limited:
        require(recipe['optics'] is None,'Keep reference material on guard')
        yield 'guard',neutral,info
    else:
        bare,optic=optics(neutral,k,recipe['optics'])
        info['optics']=optic
        yield 'dense',bare,info
        full,_=optics(old_groom(previous(k,'prior'),neutral),k,recipe['optics'])
        validate_prefix(bare,full)
        yield 'hero',full,info


def verify_change(source,target):
    # A neutral or optical change must invalidate reuse of the main review.
    a,x=parse(source)
    b,y=parse(target)
    require(a['meshes']==b['meshes'] and a['animations']==b['animations']
            and a['materials']==b['materials'],'Structure drift')
    allowed=set(a['meshes'][0]['primitives'][0]['targets'][1].values())
    diff={i for i in range(len(a['accessors'])) if not np.array_equal(channel(a,x,i),channel(b,y,i))}
    require(diff==allowed,'Expected only smile position and normal changes')
    for left,right in zip(a['images'],b['images']):
        def tile(doc,data,img):
            view=doc['bufferViews'][img['bufferView']]
            start=view.get('byteOffset',0)
            return data[start:start+view['byteLength']]
        require(tile(a,x,left)==tile(b,y,right),'Unexpected texture drift')


def build(k,write):
    path=ROOT/'actors'/k
    first=read_json(path/'identity.at')
    for variant in ('guard','dense'):
        recipe=dict(first,method=variant,smile=MOTION[k])
        if variant=='guard':
            recipe.update(jaw=dict(config(k,True),guard=True),optics=None)
        save(path/(variant+'.at'),recipe,write)
        for name,blob,stats in rebuild(read_json(path/(variant+'.at'))):
            if name!='guard':
                verify_change(load(k,'bare' if name=='dense' else 'styled'),blob)
            dest=folder(k,name)
            record(dest/(k+'.glb'),blob,write)
            save(dest/'model.json',dict(bytes=len(blob),sha256=sha256(blob).hexdigest(),stats=stats),write)
            print(k,name,len(blob),stats['smile']['min_projected'],flush=True)
    result=measure(k,{n:load(k,n) for n in ('old','jaw','bare','dense','guard')})
    save(path/'vectors.json',result,write)
    print(k,{n:round(v['error'],4) for n,v in result['models'].items()},flush=True)


def capture(k,write,replay):
    files=source(WORK,k)
    exe=seal(WORK)
    stages=read_json(PILOT/k/'lights.at')['lights']
    for name in EXTRA:
        dest=folder(k,name)
        model=digest(dest/(k+'.glb'))
        require(model==read_json(dest/'model.json')['sha256'],'Bad model')
        record(dest/'stage.age3d.at',files['stage'].read_bytes(),write)
        views={}
        for light in (['studio','fit_studio'] if name!='guard' else ['studio']):
            cfg=scene(files,k,'studio',REFERENCES[k]['yaw'])
            cfg['shots']=[r for r in cfg['shots'] if r['name'] in ('front','angle35','profile','smile','blink','open')]
            if light=='fit_studio':
                cfg['environment']=stages['studio']['environment']
            views[light]=view=run_view(exe,dest,light,cfg,write,replay)
            if name!='guard':
                peer=folder(k,'bare' if name=='dense' else 'styled')
                for tag,frame in view['frames'].items():
                    if tag!='smile':
                        require(frame['png']==digest(peer/light/(tag+'.png')),'Unrelated pose drift '+tag)
        save(dest/'capture.json',dict(renderer=digest(exe),model=model,views=views),write)
        print(k,name,sum(len(v['frames']) for v in views.values()),flush=True)


def contacts(k,write):
    for mode in ('hero','guard'):
        path=folder(k,mode)/'contacts.json'
        model=load(k,mode)
        if write:
            data=audit(model,k,(WORK/'face-v9-lab/surface/after'/(k+'.glb')).read_bytes(),names=TARGETS)
            data['source']=sha256(model).hexdigest()
            save(path,data,True)
        result=read_json(path)
        require(result['source']==sha256(model).hexdigest(),'Stale contact test')
        for region in ('oral','orbital'):
            r=result[region]
            require(len(r['poses'])==59 and not any(r['peak_flips'].values()) and not r['degenerate']
                    and not r['peak_counts']['skin_skin'],'Surface failure')
        require(not any(result['oral']['peak_counts'].values()),'Oral collision')
        print(k,mode,'59 poses OK',flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--recipe',type=Path)
    cli.add_argument('--out',type=Path)
    cli.add_argument('--step',choices=['build','capture','contacts','all'],default='all')
    group=cli.add_mutually_exclusive_group()
    group.add_argument('--write',action='store_true')
    group.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    if args.recipe or args.out:
        if not (args.recipe and args.out) or args.write or args.replay:
            cli.error('Use --recipe and --out together without other actions')
        r=read_json(args.recipe)
        for n,blob,_ in rebuild(r):
            record(args.out/(r['actor']+'-'+n+'.glb'),blob,True)
    else:
        for step in ('build','capture','contacts'):
            if args.step in (step,'all'):
                for k in ACTORS:
                    if step=='build': build(k,args.write)
                    if step=='capture': capture(k,args.write,args.replay)
                    if step=='contacts': contacts(k,args.write)
