"""Verify source, split, replay, and contact receipts for the V15.11 local viewer."""
from argparse import ArgumentParser
import json
from pathlib import Path
import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_runtime import seal
from face_v1511 import ACTORS,ROOT,OLD,PLAN,MODES,folder
from face_v1511_audit import verify as check_motion
from face_v1511_capture import RELIGHT,REFERENCES
from face_v1511_compare import aggregate,DEST as READINGS
from face_v1510_source import subjects,SPEC
from face_v1510_solve import CFG
from face_v1511_balance import CFG as BALANCE
from face_v1511_play import location
from face_v1510_vision import FRONT,TEST,SECOND,SENSE
from mv_measure import read_json,digest
from verify import require


def confirm(path,view):
    for name,row in view['frames'].items():
        require(row['png']==digest(path/(name+'.png')),'Changed frame '+str(path))
    return len(view['frames'])


def compact(row):
    pts=row['anchors']
    return dict(metrics=row['metrics'],x=pts[0][0],y=pts[0][1],width=row['face'],
                eye=np.mean(pts[1:3],axis=0).tolist(),mouth=np.mean(pts[3:],axis=0).tolist(),
                path='../face-v15-10-lab/'+row['path'],outside=row['outside'])


def source(key,notes):
    ref=read_json(SENSE/(key+'.json'))
    views={}
    for cam in (FRONT,SECOND,TEST):
        shots=ref['views'][cam]
        require([r['tag'] for r in shots]==ref['tags'] and all(
            r['sha']==digest(OLD/r['path']) for r in shots),'Wrong input frames')
        if cam!=SECOND:views['front' if cam==FRONT else 'high']=[compact(r) for r in shots]
    return dict(views=views,tags=ref['tags'],label=notes['label'],events=notes['events'],
                subject=ref['subject'],action=ref['action'])


def compare(key,k,real,summary,counts):
    for mode in ('prior','joint','matched','old','bare'):
        counts['animation']+=check_motion(key,k,mode)
    baseline,model=[read_json(location(key,k,n)/'model.json') for n in ('old','bare')]
    require(model['source']==baseline['model'] and real['tags']==model['frames']==baseline['frames']
            and model['driver']['config']==BALANCE and model['driver']['vision']==digest(SENSE/(key+'.json'))
            and model['driver']['mask']==[j not in CFG['held_frames'] for j in range(16)],
            'Different baseline or fit split')
    curves={}
    for mode in ('prior','joint','matched'):
        d=read_json(READINGS/key/k/(mode+'.json'))
        views=curves[mode]={}
        log=read_json(location(key,k,mode)/'capture.json')['view']['frames']
        for angle,v in d['views'].items():
            prefix='h' if angle=='high' else 'p'
            require([r['tag'] for r in v['frames']]==real['tags'] and
                    all(log[prefix+r['tag']]['png']==r['sha'] for r in v['frames']),
                    'Mismatched optical measurement')
            views[angle]=[r['metrics'] for r in v['frames']]
    return dict(summary=summary,curves=curves,geometry=[
         dict(mouth=m['scores']['mouth']['mae'],**{n:m['scores']['face'][n] for n in ('mae','velocity','acceleration')}) for m in (baseline,model)],
         controls=model['driver']['params'],hash=model['model'])


def verify():
    exe=digest(seal(WORK))
    scan=read_json(ROOT/'regression.json')
    require(scan['bare']['passed'] and scan['previous']==digest(OLD/'regression.json')==PLAN['regression']
            and digest(OLD/'review.json')==PLAN['review'],'Baseline regression')
    source_report=read_json(OLD/'source/report.json')
    notes=read_json(OLD/'source/curves.json')
    require(source_report['photos']==240 and source_report['poses']==80 and
            source_report['spec']==notes['manifest'],'Source checks missing')
    real={s:source(s,notes['clips'][s]) for s in subjects()}
    summary=aggregate()['cases']
    motion=read_json(ROOT/'motion/report.json')
    contour=read_json(ROOT/'contour.json')['actors']
    hair=read_json(ROOT/'stability/report.json')
    scores=read_json(ROOT/'scores.json')
    require(motion['renderer']==exe and scores['previous']==PLAN['scores'],'Changed studio')
    counts=dict(studio=0,relit=0,motion=0,animation=0,jitter=hair['total'])
    actors={}
    for k in ACTORS:
        for mode in MODES:
            base=folder(k,mode)
            for prefix in (['capture','lighting'] if mode in RELIGHT else ['capture']):
                data=read_json(base/(prefix+'.json'))
                require(data['renderer']==exe and digest(base/(k+'.glb'))==data['model'],'Wrong asset')
                for light,view in data['views'].items():
                    counts['studio' if prefix=='capture' else 'relit']+=confirm(
                        base/(('fit_' if prefix=='lighting' else '')+light),view)
        for mode,r in motion['actors'][k].items():
            require(digest(folder(k,mode)/(k+'.glb'))==r['model'],'Changed native animation')
            counts['motion']+=confirm(ROOT/'motion'/k/mode/'motion',r['view'])
        require(contour[k]['mean_pp']['v1510']==contour[k]['mean_pp']['v1511'] and
                scan['bare']['models'][k]['v1511']==digest(folder(k,'bare')/(k+'.glb')),'Changed head')
        dental=read_json(ROOT/'dental/appearance.json')['actors'][k]['samples']
        for pose,measure in dental.items():
            for mode in ('old','neutral'):
                require(measure['png'][mode]==digest(folder(k,mode)/'studio'/(pose+'.png')),
                        'Changed dental reference')
        actors[k]=dict(dental=dental,yaw=REFERENCES[k]['yaw'],scores=scores['actors'][k]['scores'],
             recipe=(ROOT/'actors'/k/'identity.at').stat().st_size,
             hair={n:v['windows'] for n,v in hair['actors'][k].items()},
             clips={key:compare(key,k,case,summary[k][key],counts) for key,case in real.items()})
    require(counts==dict(studio=336,relit=264,motion=144,animation=1120,jitter=208),'Frame count mismatch')
    return dict(version='15.11',real=real,actors=actors,frames=counts,manifest=source_report['spec'],
                renderer=exe,source_count=240,status='local_research_only')


def render(data,write):
    fields=json.dumps(data,allow_nan=False,separators=(',',':')).replace('<',r'\u003c')
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    record(ROOT/'index.html',template.replace('@@DATA@@',fields).encode('utf8'),write)


def run(write=False):
    data=verify()
    save(ROOT/'review.json',data,write)
    render(data,write)
    print(data['frames'],sum(data['frames'].values()))


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
