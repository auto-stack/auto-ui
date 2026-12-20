"""AGE V15.8 offline head construction and importable identity recipes."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np

from face_v9_surface_review import record
from face_v10 import save
from face_v12_runtime import atlas
from face_v153 import old_groom,validate_prefix
from face_v158_joint import ROOT,OLD,PLAN,ACTORS,bake as joint
from face_v158_oral import bake as expression,tint,config_for
from face_v158_skin import bake as skin
from face_v158_hair import bake as groom
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require

HISTORY={'old':'dense','prior':'hero'}
BARE=('joint','neutral','bare','guard')
HAIR=('matched','fiber','styled')
MODES=tuple(HISTORY)+BARE+HAIR


def folder(k,n):
    require(k in ACTORS and n in MODES,'Invalid head')
    if n in HISTORY:
        return OLD/'actors'/k/HISTORY[n]
    return ROOT/'actors'/k/n


def load(k,n):
    dest=folder(k,n)
    blob=(dest/(k+'.glb')).read_bytes()
    pin=sha256(blob).hexdigest()
    require(pin==read_json(dest/'model.json')['sha256'],'Model mismatch')
    if n in HISTORY:
        require(pin==PLAN[k][HISTORY[n]],'Historical actor drift')
    return blob


def shape(k,r=None):
    original=load(k,'old')
    def get(n):
        return None if r is None else r[n]
    base,geo=joint(original,k,get('joint'),get('coefficients'))
    yield 'joint',base,geo
    neutral,oral=expression(base,k,get('oral'))
    require(atlas(original)==atlas(neutral),'Changed original atlas')
    yield 'neutral',neutral,oral
    coloured,teeth=tint(neutral,k,get('color'))
    bare,pattern=skin(coloured,k,get('skin'))
    yield 'bare',bare,dict(tint=teeth,skin=pattern)
    if r is None:
        path=OLD/'actors'/k/'guard'/(k+'.glb')
        require(digest(path)==PLAN[k]['guard'],'Historical guard drift')
        guarded,ctrl=expression(path.read_bytes(),k,dict(config_for(k,'geometry',None),lip=0.))
        yield 'guard',guarded,ctrl


def hair(k,bare,neutral,params=None):
    old=load(k,'prior')
    matched=old_groom(old,neutral)
    validate_prefix(neutral,matched)
    require(atlas(old)==atlas(matched),'Changed same material group')
    yield 'matched',matched,{}
    fibre,info=groom(neutral,k,params,material='fiber')
    validate_prefix(neutral,fibre)
    yield 'fiber',fibre,info
    styled,stats=groom(bare,k,info['controls'],material='fiber')
    validate_prefix(bare,styled)
    require(info==stats,'Inconsistent hair')
    verify_geometry(fibre,styled)
    yield 'styled',styled,stats


def verify_geometry(a,b):
    d,x=parse(a)
    e,y=parse(b)
    skip=d['meshes'][0]['primitives'][0]['attributes']['COLOR_0']
    require(d['meshes']==e['meshes'] and d['animations']==e['animations'] and
            len(d['accessors'])==len(e['accessors']) and
            all(np.array_equal(channel(d,x,i),channel(e,y,i)) for i in range(len(d['accessors'])) if i!=skip),
            'Material altered geometry')


def build(k,stage,write):
    def put(n,blob,stats):
        path=folder(k,n)
        record(path/(k+'.glb'),blob,write)
        save(path/'model.json',dict(sha256=sha256(blob).hexdigest(),bytes=len(blob),stats=stats),write)
        print(k,n,len(blob),flush=True)
    if stage=='shape':
        for n,blob,stats in shape(k):
            put(n,blob,stats)
        verify_geometry(load(k,'neutral'),load(k,'bare'))
    if stage=='hair':
        for n,blob,stats in hair(k,load(k,'bare'),load(k,'neutral')):
            put(n,blob,stats)
        def data(n):
            return read_json(folder(k,n)/'model.json')['stats']
        recipe=dict(actor=k,version='15.8',source=PLAN[k]['dense'],joint=data('joint')['controls'],
                    coefficients=data('joint')['coefficients'],oral=data('neutral')['controls'],
                    skin=data('bare')['skin']['controls'],color=data('bare')['tint']['controls'],
                    hair=data('styled')['controls'])
        save(ROOT/'actors'/k/'identity.at',recipe,write)


def rebuild(r):
    k=r.get('actor')
    require(set(r)=={'actor','version','source','joint','coefficients','oral','color','skin','hair'}
            and k in ACTORS and r['version']=='15.8' and r['source']==PLAN[k]['dense'],'Invalid identity')
    for n,blob,info in shape(k,r):
        if n=='bare':
            yield 'bare',blob
            yield 'styled',groom(blob,k,r['hair'],material='fiber')[0]


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--step',choices=('shape','hair','all','verify'),default='all')
    cli.add_argument('--recipe',type=Path)
    cli.add_argument('--out',type=Path)
    args=cli.parse_args()
    if args.recipe or args.out:
        if not(args.recipe and args.out) or args.write:
            cli.error('Supply both --recipe and --out without --write')
        r=read_json(args.recipe)
        for mode,blob in rebuild(r):
            record(args.out/(r['actor']+'-'+mode+'.glb'),blob,True)
    elif args.step=='verify':
        for k in ACTORS:
            for mode,blob in rebuild(read_json(ROOT/'actors'/k/'identity.at')):
                require(blob==load(k,mode),'Recipe drift')
                print(k,mode,'byte replay OK',flush=True)
    else:
        for step in ('shape','hair'):
            if args.step in (step,'all'):
                for k in ACTORS: build(k,step,args.write)
