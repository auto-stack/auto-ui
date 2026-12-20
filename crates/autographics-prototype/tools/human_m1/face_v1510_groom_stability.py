"""V15.10 neutral micro-pan with original V15.9 and V15.10 assembled heads."""
from argparse import ArgumentParser
import json
from pathlib import Path
from face_v9_surface_review import record
from bake import WORK
from face_v10 import save
from face_v158_hair_stability import measure_pan
from face_v153 import validate_prefix
from face_v153_stability import RENDERER, SCENE, VIEWS
from face_v14_hair_review import COUNT, STEP
from face_v152_capture import source
from mv_measure import digest, read_json
from verify import require

ROOT=WORK/'face-v15-10-lab'
OLD=WORK/'face-v15-9-lab'
STAGES=('baseline','styled')
PINS=dict(f1='fb9feedff2dcfb50ac804b8106ac2fdcf088578601eaf1a5f59a0b5422220df1',
          m1='77683d631ff29026bffff17115383403ff26ed6daf41a8526f670d27558525ee')


def evaluate(k,mode,write=False,replay=False):
    require(k in PINS and mode in STAGES,'Invalid comparison')
    exe=WORK/'face-v15-2-lab/runtime/age-asset.exe'
    files=source(WORK,k)
    rig=read_json(files['portrait'])
    rig['shots']=[s for s in rig['shots'] if s['name'] in VIEWS]
    stage=files['stage']
    dest=ROOT/'stability'/k/mode
    model=(OLD if mode=='baseline' else ROOT)/'actors'/k/'styled'/(k+'.glb')
    require(digest(exe)==RENDERER and digest(model)==read_json(model.parent/'capture.json')['model']
            and digest(stage)==digest(model.parent/'stage.age3d.at'),'Capture changed')
    if mode=='baseline':
        require(digest(model)==PINS[k],'Changed V15.9 model')
    return measure_pan(k,mode,exe,rig,stage,model,dest,write,replay)


def run(stage=None,write=False,replay=False):
    if stage:
        for k in SCENE:
            evaluate(k,stage,write,replay)
        return
    rows={k:{m:evaluate(k,m,write,replay) for m in STAGES} for k in SCENE}
    for k in SCENE:
        prev=OLD/'stability/report.json'
        require(digest(prev)=='c98e38c23ff6919742d3f6ca1bcf9b7ec5b2c8bc66543b2dfd98e390fda304e8' and
                rows[k]['baseline']['frames']==read_json(prev)['actors'][k]['styled']['frames'],
                'V15.9 micro-pan baseline mismatch')
        actor=ROOT/'actors'/k
        validate_prefix((actor/'bare'/(k+'.glb')).read_bytes(),(actor/'styled'/(k+'.glb')).read_bytes())
    devices={(item['backend'],item['adapter'],item['stage']) for d in rows.values() for item in d.values()}
    require(len(devices)==1,'Device drift')
    save(ROOT/'stability/report.json',dict(version='15.10',actors=rows,count=COUNT,step_px=STEP,
         total=len(SCENE)*len(VIEWS)*COUNT*len(STAGES)*2,
         protocol='V15.9 styled and V15.10 styled. Fixed V14 windows and camera phases. '
         'Successive native minus SSAA2 residuals, not hair dynamics.'),write)

    data={k:{m:item['windows'] for m,item in group.items()} for k,group in rows.items()}
    body=json.dumps(data,allow_nan=False,sort_keys=True,separators=(',',':')).replace('<',r'\u003c')
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    record(ROOT/'stability/index.html',template.replace('@@DATA@@',body).encode('utf8'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--stage',choices=STAGES)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
