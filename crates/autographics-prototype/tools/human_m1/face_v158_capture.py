"""Matched lighting, facial and hair controls on the frozen V15.7 scenes."""
from argparse import ArgumentParser

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import source,run_view
from face_v152_runtime import seal,LIGHTS
from face_v153 import scene
from face_v154 import PLAN as REFERENCES
from face_v157_lights import PILOT
from face_v157 import PLAN as LIGHT_PLAN
from face_v158 import ROOT,OLD,ACTORS,PLAN,MODES,HISTORY,folder as model
from mv_measure import digest,read_json
from verify import require

RELIGHT=('old','prior','bare','styled','matched','fiber')


def folder(k,n):
    require(k in ACTORS and n in MODES,'Invalid frame family')
    return ROOT/'actors'/k/n


def stage(k,n,write):
    path=folder(k,n)
    if n in HISTORY:
        for name in (k+'.glb','model.json'):
            record(path/name,(model(k,n)/name).read_bytes(),write)
    return path


def capture(k,modes,write,replay):
    exe=seal(WORK)
    files=source(WORK,k)
    yaw=REFERENCES[k]['yaw']
    for mode in modes:
        dest=stage(k,mode,write)
        pin=digest(dest/(k+'.glb'))
        require(pin==read_json(dest/'model.json')['sha256'],'Changed model')
        if mode in HISTORY:
            require(pin==PLAN[k][HISTORY[mode]],'Changed historical model')
        commit=write
        record(dest/'stage.age3d.at',files['stage'].read_bytes(),commit)
        views={}
        ref=read_json(OLD/'actors'/k/'styled'/'capture.json')
        for light in LIGHTS:
            view=run_view(exe,dest,light,scene(files,k,light,yaw),commit,replay)
            prior=ref['views'][light]
            require(all(prior[n]==view[n] for n in ('world','backend','adapter')),'Different studio')
            if mode in HISTORY:
                for tag,shot in view['frames'].items():
                    peer=model(k,mode)/light/(tag+'.png')
                    if peer.is_file():
                        require(digest(peer)==shot['png'],'Historical frame drift')
            if mode in ('bare','fiber'):
                peer='neutral' if mode=='bare' else 'styled'
                masks=read_json(folder(k,peer)/'capture.json')['views'][light]['frames']
                require(all(masks[n]['mask']==v['mask'] for n,v in view['frames'].items()),'Optics moved silhouette')
            views[light]=view
        save(dest/'capture.json',dict(renderer=digest(exe),model=pin,views=views),commit)
        print('AGE',k,mode,sum(len(v['frames']) for v in views.values()),flush=True)


def relight(k,write,replay):
    exe=seal(WORK)
    files=source(WORK,k)
    spec=PILOT/k/'lights.at'
    cfg=read_json(spec)
    require(cfg['source']==LIGHT_PLAN[k]['color'] and cfg['renderer']==digest(exe),'Unknown light calibration')
    for mode in RELIGHT:
        dest=folder(k,mode)
        fixed=read_json(dest/'capture.json')
        require(digest(dest/(k+'.glb'))==fixed['model'],'Modified portrait')
        views={}
        for light,entry in cfg['lights'].items():
            stage=scene(files,k,light,REFERENCES[k]['yaw'])
            stage['environment']=entry['environment']
            views[light]=view=run_view(exe,dest,'fit_'+light,stage,write,replay)
            old=fixed['views'][light]
            require(view['adapter']==old['adapter'] and view['backend']==old['backend'] and
                    all(shot['mask']==old['frames'][key]['mask'] for key,shot in view['frames'].items()),
                    'Lighting changed camera or silhouette')
        save(dest/'lighting.json',dict(renderer=digest(exe),model=fixed['model'],calibration=digest(spec),views=views),write)
        print('Relight',k,mode,sum(len(v['frames']) for v in views.values()),flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--step',choices=('all','capture','relight'),default='all')
    cli.add_argument('--modes',choices=MODES,nargs='+',default=('styled',)+tuple(n for n in MODES if n!='styled'))
    group=cli.add_mutually_exclusive_group()
    group.add_argument('--write',action='store_true')
    group.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    if args.step in ('capture','all'):
        for mode in args.modes:
            for k in ACTORS:
                capture(k,[mode],args.write,args.replay)
    if args.step in ('relight','all'):
        for k in ACTORS:
            relight(k,args.write,args.replay)
