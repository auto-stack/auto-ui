"""Additional paired ray checks at the mouth corners, chin and lower eyelid."""
from argparse import ArgumentParser

import numpy as np

from face_v8_calibration import raster
from face_v10 import save
from face_v10_motion import marks
from face_v12_projection import mesh
from face_v155 import folder as historical
from face_v155_basis import ANCHORS,KEYS,load,reconstruct
from face_v155_base import register,warp_depth
from face_v157 import ACTORS,ROOT,OLD,folder,PLAN
from face_v156_motion import BANK
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require


def pair(k,basis):
    prior,_=mesh((historical(k,'old')/(k+'.glb')).read_bytes(),k)
    prior-=prior[marks()['tip']]
    src=prior[[marks()[n] for n in KEYS],:2]
    target=BANK/k/(k+'.glb')
    require(digest(target)==read_json(BANK/'actors.json')['actors'][k]['model'],'Incorrect smile source')
    cases={}
    for mode in ['old','jaw','bare','bounded','dense','guard']:
        path=folder(k,mode)/(k+'.glb')
        require(digest(path)==read_json(path.with_name('model.json'))['sha256'],'Unexpected rig')
        blob=path.read_bytes()
        doc,buf=parse(blob)
        p,f=mesh(blob,k)
        require(doc['meshes'][0]['extras']['targetNames'][1]=='expression_01','Wrong endpoint')
        pr=doc['meshes'][0]['primitives'][0]
        smile=channel(doc,buf,pr['targets'][1]['POSITION']).astype(float)*1000.
        p-=p[marks()['tip']]
        # Keep the neutral origin for both frames.
        chart=raster(p,f,68)
        cases[mode]=np.stack([chart[:,:,2],raster(p+smile,f,68)[:,:,2]])
    doc,buf=parse(target.read_bytes())
    pr=doc['meshes'][0]['primitives'][0]
    p=channel(doc,buf,pr['attributes']['POSITION']).astype(float)*1000.
    delta=channel(doc,buf,pr['targets'][0]['POSITION']).astype(float)*1000.
    f=channel(doc,buf,pr['indices']).reshape(-1,3)
    xyz=reconstruct(basis['mean'],basis['modes'],read_json(OLD/'actors'/k/'identity.at')['coefficients'])
    require(np.max(abs(p-xyz))<.0001,'Unexpected neutral basis')
    xy=register(chart[:,:,:2].reshape(-1,2),src,xyz[ANCHORS,:2])
    ref=np.stack([warp_depth(raster(q*2.,f,160)[:,:,2]/2.,xy).reshape(chart.shape[:2])
                  for q in (p,p+delta)])
    use=np.isfinite(ref).all(axis=0)&np.isfinite(np.stack(list(cases.values()))).all(axis=(0,1))
    x,y=chart[:,:,0],chart[:,:,1]
    corners=np.zeros_like(use)
    for i in ('neg','pos'):
        a,b=prior[marks()['mouth_corner_'+i],:2]
        r2=(x-a)**2+(y-b)**2
        corners|=(r2>=9.)&(r2<=81.)
    masks=dict(corner=corners,chin=(abs(x)<15.)&(y>=-60.)&(y< -44.),
               lower=(abs(x)>=20.)&(abs(x)<=42.)&(y>=22.)&(y<=29.))
    masks.update(jaw=(abs(x)>=10.)&(abs(x)<=40.)&(y>=-55.)&(y< -28.),
                 mouth=(abs(x)<=27.)&(y>=-39.)&(y< -18.))
    require(digest(BANK/'regions.json')==PLAN['regions'],'Changed prior measurements')
    old=read_json(BANK/'regions.json')['actors'][k]
    report={}
    for area,m in masks.items():
        valid=m&use
        require(valid.sum()>=.9*m.sum(),'Incomplete rays '+area)
        out=report[area]=dict(rays=int(valid.sum()),requested=int(m.sum()))
        for key,t in cases.items():
            d=(t-ref)[:,valid]
            out[key]=dict(rest=float(np.abs(d[0]).mean()),peak=float(np.abs(d[1]).mean()),
                          motion=float(np.abs(d[1]-d[0]).mean()))
        if area in old:
            require(old[area]['rays']==out['rays'] and
                    all(abs(old[area]['bare'][n]-v)<1.e-8 for n,v in out['old'].items()),
                    'Changed baseline '+area)
    return report


def run(write=False):
    basis=load()
    data={k:pair(k,basis) for k in ACTORS}
    save(ROOT/'regions.json',dict(actors=data,protocol='V15.4 TPS, same neutral origin and rays in both '
        'frames. Diagnostic absolute depth and depth-change errors against the AU12 surface. '
        'Nominal mm. Excludes 3 mm around each corner guide. No optical flow or unseen identity.'),write)
    for k,case in data.items():
        for n,row in case.items():
            print(k,n,row['rays'],[[round(row[m][v],3) for m in ('old','jaw','bare','dense','guard')] for v in ('rest','peak','motion')])
    return data


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
