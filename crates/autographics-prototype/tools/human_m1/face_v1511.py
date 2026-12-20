"""Rebuild pinned V15.11 heads from local Atom recipes, without using validation subjects."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v153 import validate_prefix,old_groom
from face_v158 import verify_geometry
from mv_measure import digest,read_json
from verify import require

PLAN=read_json(Path(__file__).with_suffix('.at'))
ROOT=WORK/'face-v15-11-lab'
OLD=WORK/'face-v15-10-lab'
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


def geometry(k,check=None):
    import numpy as np
    from face_v1511_dental import calibrate
    from face_v1510_tissue import Driver
    from face_v159_transfer import geometry as chart
    from nose_v5_mesh import parse,channel,repack
    from face_v6_model import rotate
    from surface import normals,normalize
    blob=load(k,'old')
    p,f,m=chart(k,'joint')
    driver=Driver(k,p,f,m)
    samples=np.concatenate((p[None],p+m))
    out,stats=calibrate(driver,samples)
    doc,buf=parse(blob)
    prim=doc['meshes'][0]['primitives'][0]
    patches={}
    normals0=None
    attr=prim['attributes']
    teeth=driver.teeth
    pos0=channel(doc,buf,attr['POSITION'])
    n0=channel(doc,buf,attr['NORMAL'])
    for i,streams in enumerate([attr]+prim['targets']):
        points=channel(doc,buf,streams['POSITION']).copy()
        n=channel(doc,buf,streams['NORMAL']).copy()
        before,after=normals(samples[i],f)[teeth],normals(out[i],f)[teeth]
        posed=np.array(n if i==0 else n0+n,dtype=float)
        ok=(np.linalg.norm(before,axis=1)>.5)&(np.linalg.norm(after,axis=1)>.5)
        posed[teeth[ok]]=rotate(before[ok],after[ok],normalize(posed[teeth[ok]]))
        if i==0:
            points[teeth]=pos0[teeth]+(out[0,teeth]-p[teeth])*.001
            normals0=posed
            n[teeth]=posed[teeth]
        else:
            points[teeth]=(out[i,teeth]-out[0,teeth])*.001
            n[teeth]=posed[teeth]-normals0[teeth]
        patches[streams['POSITION']]=points
        patches[streams['NORMAL']]=n
    result=repack(doc,buf,patches)
    if check is not None:require(sha256(result).hexdigest()==check,'Different dental settings')
    return result,stats


def outputs(k,neutral,skin_cfg=None,hair_cfg=None):
    from face_v1511_groom import skin,hair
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
        neutral,stats=geometry(k)
        put('neutral',neutral,stats)
        matched=old_groom(load(k,'prior'),neutral)
        validate_prefix(neutral,matched)
        put('matched',matched,{})
    if step=='appearance':
        for n,blob,stats in outputs(k,load(k,'neutral')):
            put(n,blob,stats)
        def cfg(n):return read_json(folder(k,n)/'model.json')['stats']['controls']
        save(ROOT/'actors'/k/'identity.at',dict(version='15.11',actor=k,source=PLAN[k]['bare'],
             dental=digest(folder(k,'neutral')/(k+'.glb')),skin=cfg('bare'),hair=cfg('styled')),write)


def reconstitute(r):
    k=r.get('actor')
    require(set(r)=={'version','source','actor','skin','hair','dental'} and k in ACTORS
            and r['source']==PLAN[k]['bare'] and r['version']=='15.11','Bad V15.11 preset')
    neutral,_=geometry(k,r['dental'])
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
