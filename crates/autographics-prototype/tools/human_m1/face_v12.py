"""Build F1/M1 with paired V11 controls and native AGE captures. Read-only by default."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import numpy as np

from bake import WORK,call,atom

from face_v9_surface_review import record
from face_v10 import save,render
from face_v10_check import readback
from face_v11 import contacts,illumination,signed,swap_geometry,TARGETS
from face_v11_hair import bake as hair11
from face_v12_eye import bake as eyes
from face_v12_hair import bake as hair
from face_v12_shape import bake as shape
from face_v12_projection import ACTORS,inputs,rig,PLAN,SPEC
from mv_measure import read_json,digest
from verify import require

MODES=('old','shape','geometry','bare','styled11','groom11','styled')
LIGHTS=('old','geometry','bare')
SUN=('left','right','grazing')


def angles(yaw):
    return sorted(set(PLAN['review_angles']+[yaw]))


def view(a):
    return {0:'front',45:'left',90:'profile'}.get(a,'angle'+str(a))


def camera(prior,k,yaw):
    data=read_json(prior/'bare/portrait.json')
    for a in angles(yaw):
        row=rig(k,a)
        if a in (0,45,90):
            row['name']=view(a)
            require(row in data['shots'],'Optical projection differs from AGE')
        else:
            data['shots'].append(row)
    return data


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
    bare,recipe['eye']=eyes(shaped,k)
    put('geometry',swap_geometry(old,bare))
    put('bare',bare)
    require(assets['geometry']['geometry']==assets['bare']['geometry'] and
            len({assets[m]['material'] for m in ('old','shape','geometry')})==1,'Invalid isolation')
    put('styled11',(prior/'styled'/(k+'.glb')).read_bytes())
    put('groom11',hair11(bare,k)[0])
    styled,recipe['hair']=hair(bare,k)
    put('styled',styled)
    t,w=readback(old,k,names=TARGETS)[-1]
    new,weights=readback(styled,k,names=TARGETS)[-1]
    require(np.array_equal(t,new) and np.array_equal(w,weights),'V11 timing drift')
    recipe['track']=dict(keys=len(t),end=float(t[-1]),morphs=list(TARGETS))
    save(folder/'build.json',recipe,True)


def capture(work,k,root,exe,step):
    prior=inputs(work,k)
    run_capture(work,k,root,exe,step,prior,SPEC,PLAN['age12_sha256'],MODES,LIGHTS,'styled11',
                lambda manifest:camera(prior,k,manifest['shape']['yaw']['yaw']))


def run_capture(work,k,root,exe,step,prior,spec,renderer,modes,lights,styled,make_rig):
    """Paired actor captures shared by fixed portrait studies since V12."""
    actors=root/'actors'/k
    manifest=read_json(actors/'build.json')
    require(manifest['config']==digest(spec),'Rig configuration changed')
    data=dict(renderer=digest(exe),cases={},lights={})
    require(data['renderer']==renderer,'Renderer mismatch')
    write=step=='capture'
    for mode in modes:
        dest=actors/mode
        source=dest/(k+'.glb')
        require(digest(source)==manifest['assets'][mode]['sha256'],'Stale '+mode)
        cfg=make_rig(manifest)
        # AGE writes a pending marker before rendering. Resume an interrupted
        # run without ever replacing a finished capture or failed checks.
        if write:
            for src,out in [('portrait','frames')]+[('sun_'+s,'sun_'+s) for s in SUN]:
                pending=dest/out/'report.json'
                if pending.exists() and read_json(pending)==dict(passed=False,status='pending'):
                    extra=['--masks','subjects'] if out=='frames' else []
                    call(exe,dest,'check',src+'.age3d.at',dest/out,'--ssaa',2,*extra)
        rec=render(exe,dest,cfg,write,masks=True)
        print(k,mode,len(rec['png']),rec['adapter'],flush=True)
        report=read_json(dest/'frames/report.json')
        rec['masks']={r['name']:digest(dest/'frames'/r['subject_masks'][k]) for r in report['shots']}
        if mode in (styled,'old'):
            legacy=read_json(prior/('bare' if mode=='old' else 'styled')/'capture.json')['png']
            require(all(rec['png'][n]==v for n,v in legacy.items()),'Legacy compatibility regression')
        data['cases'][mode]=rec
        if mode in lights:
            data['lights'][mode]={light:illumination(work,exe,dest,k,light,write) for light in SUN}
        if step=='replay':
            with TemporaryDirectory(dir=root) as folder:
                tmp=Path(folder)/'frames'
                report=call(exe,dest,'check','portrait.age3d.at',tmp,'--ssaa',2)
                require(report['passed'] and rec['png']=={row['name']:digest(tmp/row['file'])
                        for row in report['shots']},'Replayed image mismatch')
    require(len({r['world'] for r in data['cases'].values()})==1,'Changed rig')
    for light in SUN:
        require(len({row[light]['scene'] for row in data['lights'].values()})==1,'Lights changed')
    save(actors/'renders.json',data,write)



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
    root=(args.out or base/'face-v12-lab').resolve()
    exe=(args.exe or root/'runtime/age-asset.exe').resolve()
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs=[pool.submit(process,base,k,root,exe,args.step) for k in args.actors]
        for job in jobs:
            job.result()
