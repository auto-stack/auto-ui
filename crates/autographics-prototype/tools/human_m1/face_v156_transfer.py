"""How much of the conditioned XYZ surface survives transfer to the rig?"""
from argparse import ArgumentParser

import numpy as np

from face_v8_calibration import raster
from face_v10 import save
from face_v10_motion import marks
from face_v12_projection import mesh
from face_v156 import ROOT, OLD_ROOT, ACTORS, folder
from face_v155 import folder as original
from face_v155_basis import ANCHORS, KEYS, load, reconstruct
from face_v155_base import register, warp_depth
from mv_measure import digest, read_json
from verify import require


def transfer(k,m):
    dest=OLD_ROOT/'actors'/k
    recipe=read_json(dest/'identity.at')
    xyz=reconstruct(m['mean'],m['modes'],recipe['controls']['coefficients'])
    target=raster(xyz*2.,m['faces'],160)[:,:,2]/2.
    surfaces={}
    pins={}
    for mode in ('old','wide','base','bare'):
        path=folder(k,mode)/(k+'.glb')
        pins[mode]=digest(path)
        p,f=mesh(path.read_bytes(),k)
        p-=p[marks()['tip']]
        if mode=='old':
            prior,_=mesh((original(k,'old')/(k+'.glb')).read_bytes(),k)
            prior-=prior[marks()['tip']]
            guides=prior[[marks()[name] for name in KEYS],:2]
        chart=raster(p,f,68)
        surfaces[mode]=chart[:,:,2]
    xy=chart[:,:,:2].reshape(-1,2)
    target=warp_depth(target,register(xy,guides,xyz[ANCHORS,:2])).reshape(chart.shape[:2])
    use=np.isfinite(target)&np.isfinite(np.stack(list(surfaces.values()))).all(axis=0)
    x=abs(chart[:,:,0])
    y=chart[:,:,1]
    groups=dict(cheek=(x>=24)&(x<=48)&(y>=-28)&(y<15),
                orbit=(x>=14)&(x<=48)&(y>=15)&(y<=42),
                alar=(x>=9)&(x<24)&(y>=-15)&(y<=9),
                jaw=(x>=10)&(x<=40)&(y>=-55)&(y< -28))
    scores={}
    for name,mask in groups.items():
        valid=mask&use
        require(valid.sum()>.9*mask.sum(),'Insufficient coverage '+name)
        scores[name]=dict(n=int(valid.sum()),**{key:float(np.mean(abs(depth[valid]-target[valid])))
                                                for key,depth in surfaces.items()})
    old=read_json(OLD_ROOT/'basis/transfer.json')['actors'][k]['score']
    for label in scores:
        require(abs(scores[label]['old']-old[label]['bare'])<1.e-8,'Lost depth baseline')
    return dict(score=scores,models=pins,recipe=digest(dest/'identity.at'))


def run(write=False):
    m=load()
    actors={k:transfer(k,m) for k in ACTORS}
    save(ROOT/'basis/transfer.json',dict(actors=actors, protocol='Nose-relative absolute depth residual '
         'to the fitted AST surface in nominal mm. Fixed V15.4 TPS. Diagnostic, not validation.'),write)
    for k,item in actors.items():
        print(k,{name:[round(row[mode],3) for mode in ('old','wide','base','bare')]
                 for name,row in item['score'].items()})
    return actors


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
