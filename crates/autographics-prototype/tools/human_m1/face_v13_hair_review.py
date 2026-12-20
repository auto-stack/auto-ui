"""Run the same eight cameras on a fixed V12 skull with both V13 hair levels."""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory
from time import sleep
import json
import numpy as np
from scipy.ndimage import uniform_filter

from bake import WORK,call,shot
from face_v9_surface_review import record
from face_v10 import render,save
from face_v11_runtime import face_rows
from face_v12_hair_review import PART,VIEWS,measure
from face_v12_projection import PLAN
from face_v12_runtime import atlas
from face_v13_hair import bake
from mv_measure import digest,read_json,rgb
from verify import require


BASE={
    'f1':('255193955879254e126e8511230168290f933437b965429d13cf3085ac9b0616',
          '07a3317d74656ade0bd3d54e69f3cc7cda3585eded8bf6ddc0576c9df0d329f6',
          '79dba6604165f3bb5278e88714370e1bc2daeda2bb902ce099a6bb14b01bce9b'),
    'm1':('0f8dbfbcaec19ea2d6859359453ceb3e56d580df5b08e043ae3682e170dd1ec6',
          '38768d0df4e2d9d5746a85df8da570faa7adeaa2a110965c9e3aa23605ecc484',
          'bf89bbe88fac28dee8976eebb781713c7420d3174a0365fe433fe879f29ecee2')
}
# Manual tip of upper helix on each V12 side portrait. The reference point
# never depends on the new head, eye texture, hairline or contour.
EAR={'f1':(502,493),'m1':(540,474)}


def controls(work,k):
    lab=work/'face-v12-lab'
    exe=lab/'runtime/age-asset.exe'
    folder=lab/'actors'/k
    rig=folder/'bare/portrait.json'
    stage=folder/'bare/stage.age3d.at'
    bare=folder/'bare'/(k+'.glb')
    styled=folder/'styled'/(k+'.glb')
    require((digest(bare),digest(styled),digest(rig))==BASE[k],'V12 inputs changed')
    require(digest(exe)==PLAN['age12_sha256'] and digest(stage)==PLAN['stage_sha256'],'V12 studio drift')
    cfg=read_json(rig)
    cfg['shots']=[s for s in cfg['shots'] if s['name'] in VIEWS]
    require(len(cfg['shots'])==len(VIEWS),'Missing V12 camera')
    return exe,folder,stage.read_bytes(),bare.read_bytes(),cfg


def retry_incomplete(fn,path):
    """Retry only an empty-stderr AGE check still marked pending by the engine."""
    for attempt in range(3):
        try:
            return fn()
        except RuntimeError as error:
            msg=str(error)
            if (attempt==2 or not msg.startswith("age-asset ('check',") or not msg.rstrip().endswith("):")
                or not path.is_file() or read_json(path)!=dict(status='pending',passed=False)):
                raise
            sleep(2.+attempt)


def capture(exe,out,k,blob,stage,cfg,write,replay):
    record(out/(k+'.glb'),blob,write)
    record(out/'stage.age3d.at',stage,write)
    report=out/'frames/report.json'
    def current():
        if write and report.is_file() and read_json(report)==dict(status='pending',passed=False):
            call(exe,out,'check','portrait.age3d.at',out/'frames','--ssaa',2)
        return render(exe,out,cfg,write)
    observed=retry_incomplete(current,report)
    if replay:
        with TemporaryDirectory(dir=out) as folder:
            tmp=Path(folder)/'frames'
            fresh=retry_incomplete(lambda:call(exe,out,'check','portrait.age3d.at',tmp,'--ssaa',2),tmp/'report.json')
            require(fresh['passed'] and {row['name']:digest(tmp/row['file']) for row in fresh['shots']}==
                    observed['png'],'Unrepeatable AGE frames')
    return observed


def ear(a,b,k):
    """Densest hair boundary in a fixed 33-column band above the ear."""
    x,y=EAR[k]
    require(a.shape==b.shape==(1024,1024,3),'Need native 1024 side shot')
    delta=b.astype(float)[:,:,0]-a.astype(float)[:,:,0]
    cropped=delta[y-130:y,x-16:x+17]
    coverage=[]
    for cutoff in (30,45,60):
        near=uniform_filter((cropped>cutoff).astype(float),size=(5,5),mode='nearest')
        dense=near>=.60
        require(dense.any(axis=0).all(),'Ear band contains no hair coverage')
        gap=np.argmax(dense[::-1],axis=0)
        coverage.append(float(np.median(gap)))
    pinna=delta[y:y+94,x-20:x+20]
    return dict(x=x,y=y,gap_px=coverage,ear_pixels=int((pinna>30).sum()))


def examine(work,k,write,replay):
    exe,base,stage,bare,cfg=controls(work,k)
    aim=next(s for s in cfg['shots'] if s['name']=='side')
    for name,a in [('opposite',-90.),('rear',123.)]:
        cfg['shots'].append(dict(shot(name,a,0,np.array(aim['target']),1.35,aim['fov']),subjects=[k]))
    root=work/'face-v13-lab/hair'/k
    results=dict(renderer=digest(exe),source=BASE[k][0],part_x=PART[k])
    maps=[]
    for m in ('bare','styled','full','medium'):
        if m in ('full','medium'):
            model,stats=bake(bare,k,level=m)
            maps.append(atlas(model))
        else:
            model=(base/m/(k+'.glb')).read_bytes()
            stats=read_json(base/'build.json')['hair'] if m=='styled' else {}
        if m!='bare':
            face_rows(bare,model)
        out=root/m
        rec=capture(exe,out,k,model,stage,cfg,write,replay)
        if m in ('bare','styled'):
            old=read_json(base/m/'capture.json')
            require(old['source']==rec['source'] and old['renderer']==rec['renderer'] and
                    all(old['png'][s]==rec['png'][s] for s in VIEWS),'V12 split camera mismatch')
        row=dict(capture=rec,mesh=stats)
        if m=='bare':
            side=rgb(out/'frames/side.png')
            left=rgb(out/'frames/left.png')
        else:
            row.update(measure(out/'frames',left,PART[k]))
            row.update(ear=ear(rgb(out/'frames/side.png'),side,k))
            print(k,m,row['part_px'],row['ear'],flush=True)
        results[m]=row
    require(maps[0]==maps[1] and len({results[m]['capture']['world']
            for m in ('bare','styled','full','medium')})==1,'Hair atlas or camera drift')
    results['maps']=maps[0]
    return results


def review(work,write,replay):
    out=work/'face-v13-lab/hair'
    results={k:examine(work,k,write,replay) for k in BASE}
    save(out/'measurements.json',results,write)
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    html=template.replace('__DATA__',json.dumps(results,allow_nan=False))
    record(out/'index.html',html.encode(),write)


def options():
    cli=ArgumentParser()
    cli.add_argument('--work',type=Path,default=WORK)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    return cli.parse_args()


if __name__=='__main__':
    args=options()
    review(args.work.resolve(),args.write,args.replay)
