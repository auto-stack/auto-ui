"""Produce a local-only HTML review after comparing three AGE pairs with every held-out AU0."""
from argparse import ArgumentParser
import json
from pathlib import Path

from face_v9_surface_review import record
from face_v10 import save
from face_v13_real_eval import ACTORS, ROOT, VERSIONS, collection, old, paired, plan, seal
from face_v13_real_render import ENGINE, STUDIO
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
            and results['subjects'] == cfg['test'], 'Changed surface, split or renderer')
    development = read_json(ROOT / 'development.json')
    changes = read_json(ROOT / 'paired.json')
    payload = dict(test=results, development=development)
    require(development['subjects'] == cfg['development'] and development['source'] == digest(old.ROOT / 'inventory.json')
            and development['actors'] == results['actors'] and
            changes == {g: paired(cfg, report) for g, report in payload.items()}, 'Changed paired evaluation')
    payload['paired'] = changes
    require(len({s['scene'] for s in frames['items'].values()}) == 1, 'Unmatched AGE scenes')
    require(set(frames['items']) == set(members) | set(cfg['development']) | {v+'/'+a for v in VERSIONS for a in ACTORS},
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
             'results.json', 'development.json', 'paired.json']
    save(ROOT / 'evidence.json', {p: digest(ROOT / p) for p in paths}, write)
    print('Verified', len(members), 'independent people, 16 development people,', sum(len(row['images']) for row in frames['items'].values()),
          'AGE captures and their controls')


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    review(parser.parse_args().write)
