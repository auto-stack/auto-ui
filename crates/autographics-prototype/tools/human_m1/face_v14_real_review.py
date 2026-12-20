"""Produce a local-only HTML review after comparing three AGE pairs with previously unseen HUTUBS heads."""
from argparse import ArgumentParser
import json
from pathlib import Path

from face_v9_surface_review import record
from face_v10 import save
from face_v14_real_eval import ACTORS, ROOT, VERSIONS, collection, paired, plan, seal
from face_v14_real_render import ENGINE, STUDIO
from mv_measure import digest, read_json
from verify import require

TEMPLATE = Path(__file__).with_suffix('.html')
NOTES = Path(__file__).with_suffix('.md')


def review(write=False):
    seal()
    cfg = plan()
    members = collection()
    results = read_json(ROOT / 'results.json')
    frames = read_json(ROOT / 'frames.json')
    require(results['actors'] == frames['actors'] == digest(ROOT / 'actors.json')
            and frames['engine'] == digest(ENGINE) == cfg['renderer']
            and frames['stage'] == digest(STUDIO / 'stage.age3d.at')
            and results['source'] == digest(ROOT / 'inventory.json')
            and set(results['subjects']) <= set(members), 'Changed surface, split or renderer')
    changes = read_json(ROOT / 'paired.json')
    quality = read_json(ROOT/'quality.json')
    require(results['quality']==digest(ROOT/'quality.json') and list(members)==[f'pp{i}' for i in cfg['test']]
            and changes==paired(cfg,results),'Changed paired evaluation')
    selected=[k for k in members if 'failure' not in quality[k]]
    require(selected==results['subjects'] and len(selected)>=12,'Unexpected subjects')
    diagnostic=read_json(ROOT/'sensitivity.json')
    require(diagnostic['source']==digest(ROOT/'results.json') and diagnostic['table']==digest(ROOT/'Anthropometry.csv')
            and diagnostic['code']==digest(Path(__file__).with_name('face_v14_real_diagnose.py')),
            'Stale diagnostic controls')
    payload=dict(test=results,paired=changes,quality=quality,diagnostic=diagnostic['results'],
                 iou={k:v['iou'] for k,v in frames['items'].items()})
    require(len({s['scene'] for s in frames['items'].values()}) == 1, 'Unmatched AGE scenes')
    require(set(frames['items']) == set(selected) | {v+'/'+a for v in VERSIONS for a in ACTORS},
            'Incomplete review')
    for k, row in frames['items'].items():
        require(set(row['images']) == {v+'.png' for v in cfg['angle_degrees']}, 'Missing view')
        for name, pin in row['images'].items():
            require(digest(ROOT / 'renders' / k / name) == pin, 'Changed frame')
    src = TEMPLATE.read_text(encoding='utf8')
    require(src.count('__REPORT__') == 1, 'Invalid template')
    html = src.replace('__REPORT__', json.dumps(payload, allow_nan=False, separators=(',', ':')))
    record(ROOT / 'index.html', html.encode('utf8'), write)
    record(ROOT / 'SOURCES.md', NOTES.read_bytes(), write)
    paths = ['index.html', 'SOURCES.md', 'actors.json', 'inventory.json', 'lock.json', 'frames.json',
             'results.json', 'quality.json', 'paired.json', 'sensitivity.json', 'Anthropometry.csv']
    save(ROOT / 'evidence.json', {p: digest(ROOT / p) for p in paths}, write)
    print('Verified', len(selected), 'independent people,', sum(len(row['images']) for row in frames['items'].values()),
          'AGE captures and their controls')


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    review(parser.parse_args().write)
