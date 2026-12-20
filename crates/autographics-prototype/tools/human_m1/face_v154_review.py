"""Build the local V15.4 review page. Refuse stale sources and scan regressions."""
from argparse import ArgumentParser
import json
from pathlib import Path

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_runtime import seal
from face_v154 import ROOT, ACTORS, NEW, OLD, folder, PLAN, capture
from face_v154_contour import run as contours
from face_v154_gate import run as scans
from face_v154_metrics import compare
from face_v154_portrait import SETUP
from mv_measure import digest, read_json
from verify import require


def decision(gate):
    require(gate['passed'] and not gate['failures'] and
            set(gate['groups'])=={'ast12','ast13','hutubs'}, 'Scan acceptance failed')
    result = {}
    for cohort, group in gate['groups'].items():
        require(len(group['errors'])==10 and len(group['subjects'])==16, 'Incomplete cohort')
        result[cohort] = {}
        for k in ACTORS:
            rows = [entry[k] for entry in group['errors'].values()]
            require(all(r['passed'] and r['delta']<=gate['mean_limit']+1.e-8
                        and r['max_delta']<=gate['individual_limit']+1.e-8 for r in rows),
                    'Scan limit exceeded')
            result[cohort][k] = dict(max_mean=max(v['delta'] for v in rows),
                 max_individual=max(v['max_delta'] for v in rows),
                 worse=sum(v['delta']>1.e-8 for v in rows))
    return result


def report():
    gate = scans({k:folder(k,'bare')/(k+'.glb') for k in ACTORS})
    limits = decision(gate)
    contour = contours()
    motion = read_json(ROOT/'stability/report.json')
    branch = read_json(ROOT/'stability/finish.json')
    require(digest(ROOT/'stability/report.json')==branch['previous'], 'Unpaired motion archive')
    actors = {}
    total = 0
    photo_count = 0
    renderer = digest(seal(WORK))
    for k in ACTORS:
        capture(k, OLD+NEW+('finish',), False, False)
        models = {}
        for m in (*OLD,*NEW,'finish'):
            base = folder(k,m)
            cfg = read_json(base/'capture.json')
            total += sum(len(g['frames']) for g in cfg['views'].values())
            models[m] = dict(pin=cfg['model'], size=(base/(k+'.glb')).stat().st_size)
        require(models['bare']['pin']==gate['models'][k]['v154'] and
                models['old']['pin']==gate['models'][k]['v153'], 'Unpaired gate')
        temporal = dict(motion['actors'][k], finish=branch['actors'][k])
        for name,row in temporal.items():
            require(row['model']==models['prior' if name=='baseline' else name]['pin']
                    and row['renderer']==renderer, 'Old sweep')
            for scale,frames in row['frames'].items():
                for tag,sha in frames.items():
                    require(sha==digest(ROOT/'stability'/k/name/scale/(tag+'.png')), 'Changed sweep')
        photo, comparisons = {}, {}
        for m in ('styled','finish'):
            extra = read_json(ROOT/'portrait'/('finish.json' if m=='finish' else 'report.json'))
            require(extra['config']==digest(SETUP) and extra['renderer']==renderer, 'Changed lighting plan')
            versions = extra['actors'][k]
            for mode, info in versions.items():
                if mode in photo:
                    require(photo[mode]==info, 'Shared portrait mismatch')
                    continue
                dest = ROOT/'portrait'/k/mode
                require(info['parent']==models[mode]['pin'] and digest(dest/(k+'.glb'))==info['model'],
                        'Unpaired portrait')
                photo[mode] = info
                for light,group in info['views'].items():
                    require(digest(dest/(light+'.age3d.at'))==group['world'], 'Lighting changed')
                    for tag,frame in group['frames'].items():
                        require(digest(dest/light/(tag+'.png'))==frame['png'], 'Changed portrait frame')
                        photo_count += 1
            path = ROOT/('finish-reference.json' if m=='finish' else 'reference.json')
            comparisons[m] = read_json(path)['actors'][k]
            require(json.loads(json.dumps(compare(k,extra,m)))==comparisons[m], 'Stale reference score')
        actors[k] = dict(models=models, yaw=PLAN[k]['yaw'], comparison=comparisons,
                         motion={s:v['windows'] for s,v in temporal.items()},
                         contour=contour['actors'][k]['mean_pp'])
    counts = dict(primary=total,portrait=photo_count,stability=motion['total']+branch['count'])
    require(counts==dict(primary=384,portrait=90,stability=416), 'Incomplete series')
    return dict(actors=actors,checks=limits,counts=counts,renderer=renderer,version='15.4',
                scan_record=digest(ROOT/'gate.json'),status='research_pending_visual_review')


def run(write=False):
    result = report()
    page = Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    raw = json.dumps(result,ensure_ascii=False,sort_keys=True,allow_nan=False,separators=(',',':'))
    save(ROOT/'review.json',result,write)
    record(ROOT/'index.html',page.replace('@@DATA@@',raw.replace('<',r'\u003c')).encode(),write)
    print(result['counts'], result['status'])


if __name__=='__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
