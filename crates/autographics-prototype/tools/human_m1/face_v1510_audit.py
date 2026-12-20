"""Replay recorded AGE scenes and verify all controlled comparisons."""
from argparse import ArgumentParser
from bake import WORK
from face_v152_capture import run_view
from face_v152_runtime import seal
from face_v1510 import ROOT,ACTORS
from face_v1510_source import subjects
from mv_measure import digest,read_json
from verify import require


def location(key,k,mode):
    base=ROOT/'transfer'/key/k
    if mode in ('old','bare'):return base/('prior' if mode=='old' else 'joint')
    require(mode in ('prior','joint','matched'),'Invalid visual comparison')
    return ROOT/'playback'/key/k/mode


def verify(key,k,mode,replay=False):
    exe=seal(WORK)
    p=location(key,k,mode)
    log=read_json(p/'capture.json')
    group='prior' if mode in ('old','prior') else 'joint'
    info=read_json(ROOT/'transfer'/key/k/group/'model.json')
    require(log['renderer']==digest(exe) and log['input']==info['model'] and
            log['model']==digest(p/(k+'.glb')) and log['head_channels_identical'],'Changed rig')
    scene=read_json(p/'studio.json')
    baseline=read_json(location(key,k,'prior')/'studio.json')
    if mode not in ('prior','joint'):baseline['shots']=baseline['shots'][:16]
    require(scene==baseline,'Changed camera, time or lighting')
    tags=info['frames']
    names=[q+tag for q in (('p','h') if mode in ('prior','joint') else ('p',)) for tag in tags]
    require([s['name'] for s in scene['shots']]==names and len(tags)==16,'Changed sample grid')
    view=run_view(exe,p,'studio',scene,False,replay)
    require(log['view']==view and len(set(r['png'] for r in view['frames'].values()))==len(names),
            'Repeated endpoint or changed render')
    return len(names)


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--replay',action='store_true')
    parser.add_argument('--modes',nargs='+',default=['prior','old','joint','matched','bare'])
    opt=parser.parse_args()
    for mode in opt.modes:
        for key in subjects():
            for k in ACTORS:
                print(mode,key,k,verify(key,k,mode,opt.replay),flush=True)
