"""Fit a four-light AGE rig to fixed low-frequency frontal portrait samples."""
from argparse import ArgumentParser
from copy import deepcopy
from pathlib import Path

import numpy as np
from scipy.optimize import lsq_linear

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import source,run_view
from face_v152_runtime import seal
from face_v153 import scene
from face_v154 import PLAN as REFS, ROOT as SHEETS
from face_v154_metrics import PHOTO
from face_v154_glint import CENTERS
from face_v157_jaw import OLD,ROOT,ACTORS,PLAN
from mv_measure import digest,read_json,rgb
from verify import require

LIGHTS=('studio','left','right')
# Left and right strip, top-front key, low bounce. The same four positions
# for every shot. The only fitted parameters are four nonnegative energies.
POSITIONS=[[-2.1,2.14,.24],[2.1,2.14,.24],[-.32,2.52,1.93],[.32,.67,1.81]]
INTENSITY=np.array([27.,27.,16.,6.])
PILOT=ROOT/'illumination'


def setup(src,energy):
    require(len(energy)==4 and np.isfinite(energy).all() and min(energy)>=0.
            and np.all(np.array(energy)<=INTENSITY*2.5),'Unsafe light energy')
    env=deepcopy(src)
    env['lights']=[dict(position=p,color=[1.,.975,.954],energy=float(e),distance=5.1)
                   for p,e in zip(POSITIONS,energy)]
    return env


def samples(image,center,spacing):
    cols=[]
    # Broad patches, in frontal IPD units. Exclude lips and specular pupils.
    for yy,xx in [(-.67,[.17,.52]),(-.5,[.21,.64]),(.22,[.46,.70,.85]),
                  (.44,[.42,.62,.82]),(.65,[.49,.71]),(.86,[.49]),(1.16,[.12])]:
        for x in xx:
            for side in (-1,1):
                a,b=np.rint(np.array(center)+np.array([side*x,yy])*spacing).astype(int)
                h=round(.062*spacing)
                patch=image[b-h:b+h+1,a-h:a+h+1]
                require(patch.shape==(2*h+1,2*h+1,3),'Patch overflow')
                cols.append(np.median(patch@[.2126,.7152,.0722]))
    return np.array(cols)


def frontal(k,img):
    x,y=CENTERS[k]
    return samples(img,(512,y),1024-2*x)


def solve(probes,target):
    require(probes.shape==(5,28) and target.shape==(28,) and np.isfinite(probes).all()
            and np.isfinite(target).all(),'Invalid light probes')
    # Approximate the local inverse tone curve before superposition. The
    # measured errors are always recomputed from actual AGE framebuffers.
    power=2.2
    base=(probes[0]/150.)**power
    mat=((probes[1:]/150.)**power-base).T
    ref=(target/150.)**power-base
    coeff=np.zeros(4)
    for _ in range(4):
        w=1./np.sqrt(1.+((mat@coeff-ref)/.25)**2)
        a=np.vstack([w[:,None]*mat,.11*np.eye(4)])
        b=np.r_[w*ref,np.zeros(4)]
        coeff=lsq_linear(a,b,bounds=(0.,2.45)).x
    return np.round(INTENSITY*coeff,5).tolist()


def fit(k,write,replay):
    files=source(WORK,k)
    folder=PILOT/k
    src=OLD/'actors'/k/'color'/(k+'.glb')
    require(digest(src)==PLAN[k]['color'],'Changed calibration head')
    record(folder/(k+'.glb'),src.read_bytes(),write)
    record(folder/'stage.age3d.at',files['stage'].read_bytes(),write)
    base=scene(files,k,'studio',REFS[k]['yaw'])
    base['shots']=[base['shots'][0]]
    require(base['shots'][0]['name']=='front','Expected neutral camera')
    probes=[]
    frames={}
    for i,row in enumerate(np.vstack([np.zeros(4),np.diag(INTENSITY)])):
        tag='probe'+str(i)
        env=setup(base['environment'],row)
        info=run_view(seal(WORK),folder,tag,dict(base,environment=env),write,replay)
        frames[tag]=info
        probes.append(frontal(k,rgb(folder/tag/'front.png')))
    sheet=SHEETS/'refs'/(k+'.png')
    require(digest(sheet)==REFS[k]['sheet'],'Unknown portrait')
    images=rgb(sheet)
    result={}
    for name,i in zip(LIGHTS,[0,2,3]):
        y,x=divmod(i,2)
        values=samples(images[627*y:627*y+627,627*x:627*x+627],PHOTO[k][i],124)
        power=solve(np.stack(probes),values)
        result[name]=dict(target=values.tolist(),environment=setup(base['environment'],power))
        print(k,name,power,flush=True)
    # Lock before loading any V15.7 model. The oblique frame never enters the fit.
    save(folder/'lights.at',dict(actor=k,source=PLAN[k]['color'],renderer=digest(seal(WORK)),
         frames=frames,lights=result,reference=REFS[k]['sheet']),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    group=cli.add_mutually_exclusive_group()
    group.add_argument('--write',action='store_true')
    group.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    for k in ACTORS:
        fit(k,args.write,args.replay)
