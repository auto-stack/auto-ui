"""V15.8 neutral micro-pan with original V15.7 and V15.8 assembled heads."""
from argparse import ArgumentParser
import json
from pathlib import Path
from face_v9_surface_review import record
from bake import WORK
from face_v10 import save
from face_v157_delivery import verify_change
from face_v153 import validate_prefix
from face_v153_stability import RENDERER, SCENE, VIEWS, validate_report, fine_detail
from face_v14_hair_review import COUNT, STEP, sweep
from face_v152_capture import source
from face_v154_stability import render, check_center
from mv_measure import digest, read_json, rgb
from verify import require

ROOT=WORK/'face-v15-8-lab'
OLD=WORK/'face-v15-7-lab'
STAGES=('baseline','styled')
PINS=dict(f1='a483f488a322674428d3a971d049654bdb020be1b805078d6b845965184e29cb',
          m1='3016a71f6233da3c9cb95c6edfac8f7d84e172bd46a3fd37ad57c20279427cd7')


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
        require(digest(model)==PINS[k],'Changed V15.7 model')
    return measure_pan(k,mode,exe,rig,stage,model,dest,write,replay)


def measure_pan(k,mode,exe,rig,stage,model,dest,write,replay):
    if write:
        dest.mkdir(parents=True, exist_ok=True)
    receipt = dest/'receipt.json'
    sha = digest(model)
    if receipt.is_file():
        require(read_json(receipt)['model'] == sha, 'Input changed after the sweep')
    if replay or (write and not receipt.exists()):
        render(exe, rig, stage, model, dest, k, sha, write)
    capture = sweep(exe, dest, k, rig, False, False)
    validate_report(capture, k)
    devices = set()
    for sampling in capture['frames']:
        log = read_json(dest/sampling/'report.json')
        require(all(s['file'] == s['name']+'.png' and s['subjects'][k] > 0 and
                    not s['inspection']['failures'] for s in log['shots']), 'Invalid subject')
        devices.add((log['adapter'], log['backend']))
    require(len(devices) == 1, 'AA device drift')
    adapter, backend = devices.pop()
    for view in VIEWS:
        center = rgb(dest/'aa'/f'{view}_{COUNT//2:02}.png')
        for name, region in capture['windows'].items():
            if (name in ('edge', 'part')) == (view == 'front'):
                a, b, c, d = region['box']
                region['fine_sd'] = fine_detail(center[b:d, a:c])
    data = dict(model=sha, actor=k, name=mode, renderer=RENDERER, stage=digest(stage),
                adapter=adapter, backend=backend, **capture)
    check_center(model, data)
    save(receipt, data, write)
    print(k, mode, {n: round(r['rmse'], 3) for n, r in data['windows'].items()}, flush=True)
    return data


def run(stage=None,write=False,replay=False):
    if stage:
        for k in SCENE:
            evaluate(k,stage,write,replay)
        return
    rows={k:{m:evaluate(k,m,write,replay) for m in STAGES} for k in SCENE}
    for k in SCENE:
        # V15.7 had neutral side shots on the sparse animation asset.
        # Assert that only the smile endpoint differs on its final version.
        previous=OLD/'actors'/k
        hero=previous/'hero'/(k+'.glb')
        require(digest(hero)==read_json(hero.with_name('model.json'))['sha256'],'V15.7 final head drift')
        verify_change((previous/'styled'/(k+'.glb')).read_bytes(),hero.read_bytes())
        actor=ROOT/'actors'/k
        validate_prefix((actor/'bare'/(k+'.glb')).read_bytes(),(actor/'styled'/(k+'.glb')).read_bytes())
    devices={(item['backend'],item['adapter'],item['stage']) for d in rows.values() for item in d.values()}
    require(len(devices)==1,'Device drift')
    save(ROOT/'stability/report.json',dict(version='15.8',actors=rows,count=COUNT,step_px=STEP,
         total=len(SCENE)*len(VIEWS)*COUNT*len(STAGES)*2,
         protocol='V15.7 styled and V15.8 styled. Fixed V14 windows and camera phases. '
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
