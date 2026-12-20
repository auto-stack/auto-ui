"""V15.5 matched AGE renders on the immutable V15.4 cameras."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11_skin import read_texture, texture
from face_v12_runtime import atlas
from face_v152_capture import source, run_view
from face_v152_runtime import seal, LIGHTS
from face_v153 import scene, old_groom, validate_prefix, ACTORS
from face_v154 import ROOT as OLD_ROOT, PLAN as REFERENCES
from face_v154_eye import CONFIG as ORIGINAL, BOX, optical_tile
from face_v155_basis import ROOT, HSR, CREDIT, LICENSE
from face_v155_base import PLAN, bake as shape
from face_v155_lid import bake as eyelids
from face_v155_hair import bake as hair, fiber
from mv_measure import read_json,digest
from nose_v5_mesh import parse, channel, repack
from verify import require

HISTORY = dict(old='bare', prior='styled')
NEW = ('wide','base','bare','control','matched','styled','optics')
MODES = tuple(HISTORY)+NEW
EYE = Path(__file__).with_name('face_v155_optics.at')


def folder(k, mode):
    require(k in ACTORS and mode in MODES,'Unknown portrait')
    if mode in HISTORY:
        return OLD_ROOT/'actors'/k/HISTORY[mode]
    return ROOT/'actors'/k/mode


def optics(blob,k):
    # Secondary material-only control. Never touch the primary comparison.
    prior = read_json(ORIGINAL)[k]
    params = dict(prior,**read_json(EYE)[k])
    doc,buf = parse(blob)
    orm = read_texture(doc,buf,0)
    x,y,r,b = BOX
    require(np.array_equal(orm[y:b,x:r],optical_tile(prior)), 'Eye atlas changed')
    orm[y:b,x:r] = optical_tile(params)
    return repack(doc,texture(doc,buf,0,orm),{}),params


def build(k, write):
    def put(mode, blob, **meta):
        dest=folder(k,mode)
        record(dest/(k+'.glb'),blob,write)
        save(dest/'model.json',dict(sha256=sha256(blob).hexdigest(),bytes=len(blob),**meta),write)
        print(k,mode,len(blob),flush=True)
    def previous(mode):
        path=folder(k,mode)/(k+'.glb')
        require(digest(path)==PLAN[k][HISTORY[mode]],'Wrong V15.4 input')
        return path.read_bytes()
    original=previous('old')
    prior=previous('prior')
    for mode,cfg in [('wide',PLAN['wide'][k]),('base',PLAN[k])]:
        base,info=shape(original,k,cfg)
        require(atlas(base)==atlas(original),'Changed base atlas')
        put(mode,base,shape=info)
        if mode=='wide':
            full,wide_lids=eyelids(base,k)
            record(folder(k,mode)/'with-lids.glb',full,write)
            del full
    bare,stats=eyelids(base,k)
    require(atlas(bare)==atlas(original),'Changed lid material')
    put('bare',bare,shape=info,eyelid=stats)
    doc,buf=parse(old_groom(prior,bare))
    doc['asset']['copyright'] += ' '+CREDIT+' '+LICENSE+' '+HSR
    control=repack(doc,buf,{})
    validate_prefix(bare,control)
    put('control',control,old_hair=PLAN[k]['styled'])
    matched,details=hair(bare,k,material='matched')
    validate_prefix(bare,matched)
    require(atlas(prior)==atlas(matched)==atlas(control),'Changed hair control atlas')
    put('matched',matched,hair=details)
    styled=fiber(matched,k)
    validate_prefix(bare,styled)
    put('styled',styled,hair=dict(details,material='fiber'),shape=info,eyelid=stats)
    shade,params=optics(styled,k)
    put('optics',shade,material=params)
    # A minimal replay recipe for this actor, separate from the shared basis.
    recipe=dict(version='15.5',actor=k,basis=PLAN['basis'],controls=dict(
        info['controls'],coefficients=info['coefficients']),eyes=stats['controls'],
        hair=details['config'],material='fiber')
    save(ROOT/'actors'/k/'identity.at',recipe,write)


def capture(k,modes,write,replay):
    exe = seal(WORK)
    files = source(WORK, k)
    yaw = read_json(files['measurement'])['calibration']['yaw']
    require(yaw==REFERENCES[k]['yaw'],'Incorrect angle')
    for mode in modes:
        dest=folder(k,mode)
        pin=digest(dest/(k+'.glb'))
        require(pin==read_json(dest/'model.json')['sha256'],'Changed model')
        if mode in HISTORY:
            require(pin==PLAN[k][HISTORY[mode]],'Changed V15.4 control')
        commit=write and mode not in HISTORY
        record(dest/'stage.age3d.at',files['stage'].read_bytes(),commit)
        views={}
        for light in LIGHTS:
            view=run_view(exe,dest,light,scene(files,k,light,yaw),commit,replay)
            prior=read_json(folder(k,'prior')/'capture.json')['views'][light]
            require(all(prior[n]==view[n] for n in ('world','backend','adapter')),'Unmatched scene')
            if mode in ('styled','optics'):
                peer=read_json(folder(k,'matched')/'capture.json')['views'][light]
                for tag,recorded in view['frames'].items():
                    require(peer['frames'][tag]['mask']==recorded['mask'],'Silhouette drift')
            views[light]=view
        save(dest/'capture.json',dict(renderer=digest(exe),model=pin,views=views),commit)
        print('AGE',k,mode,sum(len(v['frames']) for v in views.values()),flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--actor',choices=ACTORS)
    cli.add_argument('--modes',nargs='+',choices=MODES,default=MODES)
    cli.add_argument('--step',choices=('all','build','capture'),default='all')
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    actors=[args.actor] if args.actor else ACTORS
    if args.step!='capture':
        for k in actors:
            build(k,args.write)
    if args.step!='build':
        for k in actors:
            capture(k,args.modes,args.write,args.replay)
