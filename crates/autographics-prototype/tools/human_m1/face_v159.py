"""Rebuild pinned V15.9 heads from local Atom recipes, without using validation subjects."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v12_runtime import atlas
from face_v153 import old_groom,validate_prefix
from face_v158 import verify_geometry
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require

PLAN=read_json(Path(__file__).with_suffix('.at'))
ROOT=WORK/'face-v15-9-lab'
OLD=WORK/'face-v15-8-lab'
ACTORS=('f1','m1')
HISTORY=dict(old='bare',prior='styled')
NEW=('neutral','matched','bare','fiber','styled')
MODES=tuple(HISTORY)+NEW


def folder(k,n):
    require(k in ACTORS and n in MODES,'Invalid actor or mode')
    if n in HISTORY:
        return OLD/'actors'/k/HISTORY[n]
    return ROOT/'actors'/k/n


def load(k,n):
    path=folder(k,n)
    blob=(path/(k+'.glb')).read_bytes()
    pin=sha256(blob).hexdigest()
    require(pin==read_json(path/'model.json')['sha256'],'Changed GLB')
    if n in HISTORY:
        require(pin==PLAN[k][HISTORY[n]],'Changed baseline')
    return blob


def geometry(k,params=None):
    from face_v159_tissue import bake
    original=load(k,'old')
    head,tissue=bake(original,k,params)
    require(atlas(original)==atlas(head),'Changed skin or cornea atlas')
    return head,tissue


def outputs(k,neutral,skin_cfg=None,hair_cfg=None):
    from face_v159_groom import skin,hair
    bare,dermis=skin(neutral,k,skin_cfg)
    verify_geometry(neutral,bare)
    yield 'bare',bare,dermis
    styled,groom=hair(bare,k,hair_cfg)
    validate_prefix(bare,styled)
    yield 'styled',styled,groom
    fiber,control=hair(neutral,k,groom['controls'])
    validate_prefix(neutral,fiber)
    verify_geometry(fiber,styled)
    yield 'fiber',fiber,control


def build(k,step,write):
    def put(n,blob,stats):
        path=folder(k,n)
        record(path/(k+'.glb'),blob,write)
        save(path/'model.json',dict(sha256=sha256(blob).hexdigest(),bytes=len(blob),stats=stats),write)
        print(k,n,len(blob),flush=True)
    if step=='geometry':
        neutral,tissue=geometry(k)
        put('neutral',neutral,tissue)
        old=load(k,'prior')
        matched=old_groom(old,neutral)
        validate_prefix(neutral,matched)
        require(atlas(old)==atlas(matched),'Changed historical groom')
        put('matched',matched,{})
    if step=='appearance':
        for n,blob,stats in outputs(k,load(k,'neutral')):
            put(n,blob,stats)
        def cfg(n):return read_json(folder(k,n)/'model.json')['stats']['controls']
        save(ROOT/'actors'/k/'identity.at',dict(version='15.9',actor=k,source=PLAN[k]['bare'],
             tissue=cfg('neutral'),skin=cfg('bare'),hair=cfg('styled')),write)


def reconstitute(r):
    k=r.get('actor')
    require(set(r)=={'version','source','actor','skin','hair','tissue'} and k in ACTORS
            and r['source']==PLAN[k]['bare'] and r['version']=='15.9','Bad V15.9 preset')
    neutral,_=geometry(k,r['tissue'])
    for mode,blob,_ in outputs(k,neutral,r['skin'],r['hair']):
        if mode in ('bare','styled'): yield mode,blob


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--step',choices=('geometry','appearance','all','verify'),default='all')
    cli.add_argument('--recipe',type=Path)
    cli.add_argument('--out',type=Path)
    args=cli.parse_args()
    if args.recipe or args.out:
        if not(args.recipe and args.out) or args.write:
            cli.error('Use --recipe and --out together without --write')
        r=read_json(args.recipe)
        for mode,blob in reconstitute(r):
            record(args.out/(r['actor']+'-'+mode+'.glb'),blob,True)
    elif args.step=='verify':
        for k in ACTORS:
            for mode,blob in reconstitute(read_json(ROOT/'actors'/k/'identity.at')):
                require(blob==load(k,mode),'Reconstruction failed')
                print(k,mode,'byte replay OK',flush=True)
    else:
        for step in ('geometry','appearance'):
            if args.step in ('all',step):
                for k in ACTORS: build(k,step,args.write)
