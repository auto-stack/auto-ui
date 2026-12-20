"""Create the local six-view index after both numerical and AGE capture audits."""
from argparse import ArgumentParser
import json
from pathlib import Path
from bake import WORK
from face_v9_surface_review import record
from face_v15 import PLAN, SPEC
from face_v15_appearance import summarize
from mv_measure import read_json, digest
from verify import require


def page(work):
    root = work/'face-v15-lab'
    cameras = read_json(root/'cameras.json')
    depth = read_json(root/'depth.json')
    require(digest(root/'depth.json') == cameras['depth_sha256']
            and digest(root/'appearance/report.json') == cameras['controls_sha256']
            and depth['config_sha256'] == digest(SPEC)
            and cameras['renderer'] == PLAN['renderer_sha256'], 'Inconsistent study inputs')
    expected = [(p, k) for p in PLAN['cases'] for k in depth['cases'][p]['views']]
    require([(r['pose'], r['key']) for r in cameras['views']] == expected and len(expected) == 6,
            'Incomplete view list')
    for row in cameras['views']:
        pose, key = row['pose'], row['key']
        scan = work/'face-v14-lab/calibration'/pose/key/'clay.png'
        require(digest(root/row['photo']) == row['photo_sha256']
                and digest(scan) == row['scan']['frame_sha256'], 'Missing photo or scan')
        for stage, info in row['stages'].items():
            path = (root/'appearance'/pose/('bare' if stage == 'v10' else 'clay')
                    if stage.startswith('v10') else root/'camera'/pose/stage)
            require(digest(path/(key+'.png')) == info['frame_sha256'], 'Changed '+stage)
        row['means'] = summarize([row])
    data = dict(views=cameras['views'], faces=depth['cases'], look=cameras['cases'])
    payload = json.dumps(data, allow_nan=False, separators=(',', ':')).replace('<', r'\u003c')
    return Path(__file__).with_suffix('.html').read_text(encoding='utf8').replace('@@DATA@@', payload)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    dest = args.work/'face-v15-lab/index.html'
    record(dest, page(args.work).encode(), args.write)
    print(dest)
