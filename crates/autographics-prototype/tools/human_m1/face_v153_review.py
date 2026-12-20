"""Assemble a local review with immutable stage, scan and reference evidence."""
from argparse import ArgumentParser
import json
from pathlib import Path

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v12_projection import PLAN
from face_v152_runtime import seal
from face_v153 import LAB, MODES, ACTORS
from mv_measure import digest, read_json
from verify import require


def summary(work):
    root = work/LAB
    exe = digest(seal(work))
    sources = ['panels', 'contact/report', 'stability/report', 'contact-guard/report',
               'contact-guard/root-distance']
    records = {name: read_json(root/(name+'.json')) for name in sources}
    report = dict(version='15.3', renderer=exe, subjects={}, guard=True,
                  hashes={name: digest(root/(name+'.json')) for name in sources})
    require(digest(work/'face-v9-lab/surface/refs/adult-face.png') == PLAN['plate_sha256'],
            'Reference changed')
    for k in ACTORS:
        folder = root/'actors'/k
        row = read_json(folder/'measurement.json')
        models = row['models']
        row['lash'] = records['contact/report']['actors'][k]
        row['stability'] = {tag: v['windows'] for tag, v in records['stability/report']['actors'][k].items()}
        row['extra'] = records['contact-guard/report']['actors'][k]
        row['distance'] = records['contact-guard/root-distance']['actors'][k]
        row['final'] = {}
        for stage in ('bare', 'control', 'styled'):
            unit = root/'final'/k/stage
            meta = read_json(unit/'model.json')
            data = read_json(unit/'capture.json')
            require(digest(unit/(k+'.glb')) == data['model'] == meta['sha256']
                    and meta['parent'] == models[stage] and data['renderer'] == exe, 'Final asset drift')
            for light, group in data['views'].items():
                for tag, frame in group['frames'].items():
                    require(digest(unit/light/(tag+'.png')) == frame['png'], 'Changed lash assembly')
            row['final'][stage] = meta
        require(row['final']['bare']['sha256'] == row['extra']['sources']['guard'], 'Guard mismatch')
        for stage in ('old', 'bare'):
            require(models[stage] == row['lash'][stage]['frames']['v2']['source']
                    == records['panels']['models'][stage+'/'+k], 'Different contact and head evidence')
        for stage, item in records['stability/report']['actors'][k].items():
            require(models['prior' if stage == 'baseline' else stage] == item['model'],
                    'Different micro-motion input')
        row['sizes'] = {}
        manifest = {}
        for stage in MODES:
            unit = folder/stage
            path = unit/(k+'.glb')
            meta = read_json(unit/'capture.json')
            pin = digest(path)
            require(meta['renderer'] == exe and meta['model'] == pin == models[stage]
                    == read_json(unit/'model.json')['sha256'], 'Changed AGE configuration')
            row['sizes'][stage] = path.stat().st_size
            manifest[stage] = digest(unit/'capture.json')
            for light, group in meta['views'].items():
                for tag, frame in group['frames'].items():
                    require(digest(unit/light/(tag+'.png')) == frame['png'], 'Changed screenshot')
        for stage in ('old', 'bare', 'guard'):
            path = root/'contact-guard'/k if stage == 'guard' else root/'contact'/k/stage
            info = row['extra'] if stage == 'guard' else row['lash'][stage]
            for tag, pin in info['frames']['v2']['png'].items():
                require(digest(path/'v2/frames'/(tag+'.png')) == pin, 'Changed eyelid evidence')
        report['hashes'][k] = dict(captures=manifest, shape=digest(folder/'shape.at'),
                                   measurement=digest(folder/'measurement.json'))
        report['subjects'][k] = row
    report['panels'] = {key: values['errors'] for key, values in records['panels']['groups'].items()}
    report['count'] = sum(item['frames'] for item in report['subjects'].values())
    report['io_min'] = min(item['minimum_iou'] for item in report['subjects'].values())
    return report


def run(work, write):
    root = work/LAB
    report = summary(work)
    page = Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    output = json.dumps(report, ensure_ascii=False, allow_nan=False, separators=(',', ':')).replace('<', r'\u003c')
    record(root/'index.html', page.replace('@@RESULT@@', output).encode(), write)
    save(root/'review.json', report, write)
    print(root/'index.html', report['count'], report['io_min'])


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--work', type=Path, default=WORK)
    cli.add_argument('--write', action='store_true')
    args = cli.parse_args()
    run(args.work.resolve(), args.write)
