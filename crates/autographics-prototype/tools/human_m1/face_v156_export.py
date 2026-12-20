"""Offline recipe replay. Local research GLBs only. Never overwrite an existing export."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

from face_v9_surface_review import record
from face_v10 import save
from face_v156 import ROOT, ACTORS, PLAN, shape, eyelids, optics, hair, folder
from face_v156_skin import bake as skin
from face_v156_motion import BANK
from mv_measure import read_json,digest
from verify import require

FIELDS={'actor','version','basis','motion','coefficients','controls','eyes','hair','material'}


def rebuild(r):
    k=r.get('actor')
    finish='skin' in r
    require(k in ACTORS and r.get('version')=='15.6' and r.get('material')=='fiber' and
            set(r)==(FIELDS|{'skin','optics'} if finish else FIELDS),'Unsupported V15.6 recipe')
    require(r['basis']==PLAN['basis'] and r['motion']==digest(BANK/'au12.npz'),'Unknown basis')
    source=(folder(k,'old')/(k+'.glb')).read_bytes()
    base,_=shape(source,k,r['controls'],r['coefficients'])
    bare,_=eyelids(base,k,r['eyes'])
    if finish:
        bare,_=optics(bare,k,r['optics'])
        bare,_=skin(bare,k,r['skin'])
    if not finish:
        modes=('bare','styled')
    elif 'linear' in r['skin']:
        modes=('skin','color')
    else:
        modes=('dermis','portrait') if r['skin']['scatter']==0 else ('clean','finish')
    yield modes[0],bare
    yield modes[1],hair(bare,k,r['hair'],material='fiber')[0]


def verify(write=False):
    for k in ACTORS:
        dest=ROOT/'actors'/k
        r=read_json(dest/'identity.at')
        for name,mode in [('appearance','finish'),('portrait','portrait'),('color','color')]:
            finish=read_json(folder(k,mode)/'model.json')
            save(dest/(name+'.at'),dict(r,skin=finish['skin']['controls'],
                 optics=finish['eye']['controls']),write)
        for file in ['identity.at','color.at']:
            for mode,blob in rebuild(read_json(dest/file)):
                target=folder(k,mode)/(k+'.glb')
                require(sha256(blob).hexdigest()==digest(target),'Recipe drift '+str(target))
                print(k,file,mode,len(blob),flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true',help='Register the two appearance recipes')
    cli.add_argument('--recipe',type=Path)
    cli.add_argument('--out',type=Path)
    args=cli.parse_args()
    if args.recipe is None and args.out is None:
        verify(args.write)
    elif args.recipe and args.out and not args.write:
        recipe=read_json(args.recipe)
        for name,blob in rebuild(recipe):
            record(args.out/(recipe['actor']+'-'+name+'.glb'),blob,True)
    else:
        cli.error('Use --recipe and --out together, without --write')
