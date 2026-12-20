"""V15.7 AGE portrait variants. Same material, same light, hairless and relit controls."""
from argparse import ArgumentParser
from hashlib import sha256

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v12_runtime import atlas
from face_v152_capture import source,run_view
from face_v152_runtime import seal,LIGHTS
from face_v153 import scene,old_groom,validate_prefix
from face_v154 import PLAN as REFERENCES
from face_v157_jaw import ROOT,OLD,ACTORS,PLAN,config,bake as jaw
from face_v157_smile import bake as smile
from face_v157_eye import bake as fixation,optics
from face_v157_lights import PILOT
from mv_measure import digest,read_json
from verify import require

HISTORY=dict(old='skin',prior='color')
NEW=('jaw','smile','neutral','matched','bare','styled','bounded')
MODES=tuple(HISTORY)+NEW
EXTRA=('dense','hero','guard')
RELIGHT=('bare','styled')


def folder(k,mode):
    require(k in ACTORS and mode in MODES+EXTRA,'Unknown head')
    if mode in HISTORY:
        return OLD/'actors'/k/HISTORY[mode]
    return ROOT/'actors'/k/mode


def previous(k,mode):
    filename=folder(k,mode)/(k+'.glb')
    require(digest(filename)==PLAN[k][HISTORY[mode]],'Changed V15.6 actor')
    return filename.read_bytes()


def generate(k,r=None):
    original=previous(k,'old')
    prior=previous(k,'prior')
    if r is not None:
        require(set(r)=={'version','actor','sources','jaw','smile','fixation','optics'}
                and r['version']=='15.7' and r['actor']==k
                and r['sources']=={n:PLAN[k][n] for n in ('skin','color','surface')},'Unexpected recipe')
    def value(key):
        return r[key] if r is not None else None
    lower,geometry=jaw(original,k,value('jaw'))
    yield 'jaw',lower,geometry
    animated,expression=smile(lower,k,value('smile'))
    yield 'smile',animated,expression
    neutral,eyes=fixation(animated,k,value('fixation'))
    require(atlas(neutral)==atlas(original),'Changed skin or eye material')
    yield 'neutral',neutral,eyes
    matched=old_groom(prior,neutral)
    validate_prefix(neutral,matched)
    require(atlas(matched)==atlas(prior),'Changed matched atlas')
    yield 'matched',matched,{}
    bare,light=optics(neutral,k,value('optics'))
    yield 'bare',bare,light
    styled,params=optics(matched,k,value('optics'))
    validate_prefix(bare,styled)
    require(params==light,'Inconsistent eye optics')
    yield 'styled',styled,params


def build(k,write):
    def put(mode,blob,stats):
        dest=folder(k,mode)
        record(dest/(k+'.glb'),blob,write)
        save(dest/'model.json',dict(sha256=sha256(blob).hexdigest(),bytes=len(blob),stats=stats),write)
        print(k,mode,len(blob),flush=True)
    info={}
    for mode,blob,stats in generate(k):
        put(mode,blob,stats)
        info[mode]=stats
    recipe=dict(version='15.7',actor=k,sources={n:PLAN[k][n] for n in ('skin','color','surface')},
                jaw=info['jaw']['controls'],smile=info['smile']['controls'],
                fixation=info['neutral']['controls'],optics=info['bare']['controls'])
    save(ROOT/'actors'/k/'identity.at',recipe,write)
    # Alternative when distributed cross-person limits take precedence over
    # the fitted jaw. Preserve the original chin and lower outline.
    base,shape=jaw(previous(k,'old'),k,config(k,True))
    animated,expression=smile(base,k)
    model,eyes=fixation(animated,k)
    put('bounded',model,dict(jaw=shape,smile=expression,eyes=eyes))


def capture(k,modes,write,replay):
    exe=seal(WORK)
    files=source(WORK,k)
    yaw=REFERENCES[k]['yaw']
    for mode in modes:
        dest=folder(k,mode)
        pin=digest(dest/(k+'.glb'))
        require(pin==read_json(dest/'model.json')['sha256'],'Changed model')
        if mode in HISTORY:
            require(pin==PLAN[k][HISTORY[mode]],'Changed historical model')
        commit=write and mode not in HISTORY
        record(dest/'stage.age3d.at',files['stage'].read_bytes(),commit)
        views={}
        ref=read_json(folder(k,'prior')/'capture.json')
        for light in LIGHTS:
            view=run_view(exe,dest,light,scene(files,k,light,yaw),commit,replay)
            prior=ref['views'][light]
            require(all(prior[n]==view[n] for n in ('world','backend','adapter')),'Different studio')
            if mode in RELIGHT:
                peer='neutral' if mode=='bare' else 'matched'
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
    require(cfg['source']==PLAN[k]['color'] and cfg['renderer']==digest(exe),'Unknown light calibration')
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
    cli.add_argument('--actor',choices=ACTORS)
    cli.add_argument('--step',choices=('all','build','capture','relight'),default='all')
    cli.add_argument('--modes',choices=MODES,nargs='+',default=MODES)
    group=cli.add_mutually_exclusive_group()
    group.add_argument('--write',action='store_true')
    group.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    actors=[args.actor] if args.actor else ACTORS
    if args.step in ('all','build'):
        for k in actors:
            build(k,args.write)
    for k in actors:
        if args.step in ('all','capture'):
            capture(k,args.modes,args.write,args.replay)
        if args.step in ('all','relight'):
            relight(k,args.write,args.replay)
