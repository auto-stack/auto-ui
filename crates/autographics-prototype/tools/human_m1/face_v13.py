"""Build F1/M1 with paired V12 controls and native AGE captures. Read-only by default."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256
from pathlib import Path
import numpy as np

from bake import WORK

from face_v9_surface_review import record
from face_v10 import save
from face_v10_check import readback
from face_v11 import contacts,signed,swap_geometry,TARGETS
from face_v12_hair import bake as hair12
from face_v13_eye import bake as eyes
from face_v13_hair import bake as hair
from face_v13_skin import bake as skin
from face_v13_shape import bake as shape
from face_v12 import run_capture,view,angles
from face_v12_projection import ACTORS,SPEC as PRIOR
from mv_measure import read_json,digest
from verify import require

MODES=('old','shape','geometry','eyes','bare','styled12','groom12','styled')
LIGHTS=('old','geometry','eyes','bare')
SUN=('left','right','grazing')


SPEC=Path(__file__).with_suffix('.at')
PLAN=read_json(SPEC)


def inputs(work,k):
    base=work/'face-v12-lab'
    prior=base/'actors'/k
    item=PLAN['actors'][k]
    for file,expected in [(prior/(m+'/'+k+'.glb'),item[m]) for m in ('bare','styled')]+[
            (prior/'bare/portrait.json',item['rig']),(prior/'bare/stage.age3d.at',PLAN['stage_sha256']),
            (prior/'measurement.json',item['measurement']),(prior/'renders.json',item['renders']),
            (base/'runtime/age-asset.exe',PLAN['age13_sha256']),(PRIOR,PLAN['prior_config']),
            (work/'face-v9-lab/surface/refs/adult-face.png',PLAN['plate'])]:
        require(digest(file)==expected,'V12 input changed '+str(file))
    return prior


def build(work,k,root):
    prior=inputs(work,k)
    folder=root/'actors'/k
    recipe=dict(actor=k,config=digest(SPEC),assets={})
    assets=recipe['assets']
    def put(mode,blob):
        dest=folder/mode
        record(dest/(k+'.glb'),blob,True)
        record(dest/'stage.age3d.at',(prior/'bare/stage.age3d.at').read_bytes(),True)
        assets[mode]=dict(sha256=sha256(blob).hexdigest(),bytes=len(blob),**signed(blob,targets=len(TARGETS)))
        print(k,mode,len(blob),flush=True)
    old=(prior/'bare'/(k+'.glb')).read_bytes()
    put('old',old)
    shaped,recipe['shape']=shape(work,k,old)
    put('shape',shaped)
    ocular,recipe['eye']=eyes(shaped,k)
    put('eyes',ocular)
    bare,recipe['skin']=skin(ocular,k)
    put('geometry',swap_geometry(old,bare))
    put('bare',bare)
    require(len({assets[m]['geometry'] for m in ('geometry','eyes','bare')})==1 and
            len({assets[m]['material'] for m in ('old','shape','geometry')})==1,'Invalid isolation')
    put('styled12',(prior/'styled'/(k+'.glb')).read_bytes())
    put('groom12',hair12(bare,k)[0])
    styled,recipe['hair']=hair(bare,k)
    put('styled',styled)
    t,w=readback(old,k,names=TARGETS)[-1]
    new,weights=readback(styled,k,names=TARGETS)[-1]
    require(np.array_equal(t,new) and np.array_equal(w,weights),'V12 timing drift')
    recipe['track']=dict(keys=len(t),end=float(t[-1]),morphs=list(TARGETS))
    save(folder/'build.json',recipe,True)


def capture(work,k,root,exe,step):
    prior=inputs(work,k)
    rig=read_json(prior/'bare/portrait.json')
    run_capture(work,k,root,exe,step,prior,SPEC,PLAN['age13_sha256'],MODES,LIGHTS,'styled12',lambda _:rig)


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
    root=(args.out or base/'face-v13-lab').resolve()
    exe=(args.exe or root/'runtime/age-asset.exe').resolve()
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs=[pool.submit(process,base,k,root,exe,args.step) for k in args.actors]
        for job in jobs:
            job.result()
