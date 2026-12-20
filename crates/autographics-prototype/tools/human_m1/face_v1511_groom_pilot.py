"""Short AGE capture to diagnose reconstructed materials before locking controls."""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory
from shutil import copyfile
from hashlib import sha256

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import source,run_view
from face_v152_runtime import seal
from face_v153 import scene
from face_v154 import PLAN as REFS
from face_v154_metrics import sample,OBLIQUE
from face_v154_glint import CENTERS
from face_v157_lights import PILOT
from face_v158_hair_stability import measure_pan
from face_v1511_groom import hair,skin
from mv_measure import digest,read_json,rgb

ROOT=WORK/'face-v15-11-lab'
OLD=WORK/'face-v15-10-lab'


def shoot(k,title,full=False):
    dest=ROOT/('pilot-groom-'+title)/k
    dest.mkdir(parents=True,exist_ok=False)
    files=source(WORK,k)
    exe=seal(WORK)
    bare,s=skin((OLD/'actors'/k/'bare'/(k+'.glb')).read_bytes(),k)
    model,h=hair(bare,k)
    print(k,s,h['roots'],flush=True)
    shot={}
    x,y=CENTERS[k]
    yaw=REFS[k]['yaw']
    cfg=read_json(PILOT/k/'lights.at')['lights']
    with TemporaryDirectory(dir=dest) as tmp:
        d=Path(tmp)
        (d/(k+'.glb')).write_bytes(model)
        copyfile(files['stage'],d/'stage.age3d.at')
        for name in ('studio','fit_studio','left','fit_left','right','fit_right') if full else ('studio','fit_studio'):
            light=name.removeprefix('fit_')
            rig=scene(files,k,light,yaw)
            rig['shots']=[r for r in rig['shots'] if r['name'] in ('front','side','angle'+str(yaw))]
            if name.startswith('fit_'):
                rig['environment']=cfg[light]['environment']
            view=run_view(exe,d,name,rig,True,False)
            shot[name]=view
            for tag,item in view['frames'].items():
                record(dest/name/(tag+'.png'),(d/name/(tag+'.png')).read_bytes(),True)
                if tag=='side':continue
                turn=tag!='front'
                values=sample(rgb(d/name/(tag+'.png')),OBLIQUE[k] if turn else (512,y),1024-2*x,turn)
                print(k,name,tag,[(n,round(values[n]['mean'],2),round(values[n]['detail'],2)) for n in ('hair','cheek','orbit')],flush=True)
        info=dict(views=shot,renderer=digest(exe),model=sha256(model).hexdigest(),hair=h,skin=s)
        save(d/'capture.json',info,True)
        save(dest/'capture.json',info,True)
        rig=read_json(files['portrait'])
        rig['shots']=[r for r in rig['shots'] if r['name'] in ('front','side')]
        measure_pan(k,'pilot',exe,rig,files['stage'],d/(k+'.glb'),dest/'pan',True,False)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('name',choices=('a','b','c','d','e','f','g','h'))
    cli.add_argument('--full',action='store_true')
    cli.add_argument('--actors',choices=('m1','f1'),nargs='+',default=('f1','m1'))
    args=cli.parse_args()
    for k in args.actors:shoot(k,args.name,args.full)
