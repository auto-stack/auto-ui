"""Audit actor captures, summarize all light rigs and build a local comparison page."""
from argparse import ArgumentParser
import json
from pathlib import Path

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import source, rig, FULL, STEPS, SPEC
from face_v152_eye import CONFIG
from face_v152_metrics import measure
from face_v152_runtime import LAB, LIGHTS, PLAN, seal
from mv_measure import read_json, digest
from verify import require


def summarize(work, k):
    root = work/LAB/'actors'/k
    files = source(work, k)
    metadata = read_json(files['measurement'])
    plate = {}
    for view in ('front', 'angle35', 'angle60', 'profile'):
        shot = metadata['views'][view]
        ref = metadata['refs'][shot['kind']]
        plate[view] = dict(frame=shot['frame'], kind=shot['kind'],
                           **{i: ref[i] for i in ('box', 'center', 'top', 'height')})
    stages, metrics = {}, {}
    for key in STEPS:
        folder = root/key
        data = read_json(folder/'capture.json')
        styled = key in ('hair14', 'hair152')
        base = 'hair14' if styled else 'baseline'
        old = key == base
        model = 'styled' if styled else 'bare'
        expected = SPEC['base'][k][model] if old else data['model']
        require(digest(folder/(k+'.glb')) == expected and
                digest(folder/'stage.age3d.at') == SPEC['base'][k]['stage'], 'Changed model or studio')
        for light in LIGHTS:
            views = data['views'][light]
            tags = (FULL if light == 'studio' else FULL[:2]) if key in (
                'baseline', 'hair14', 'hair152', 'final') else ('front',)
            require(rig(files, light, tags) == read_json(folder/(light+'.json')) and
                    digest(folder/(light+'.age3d.at')) == views['world'] and
                    set(views['frames']) == set(tags), 'Camera or light changed')
            for tag, frame in views['frames'].items():
                require(digest(folder/light/(tag+'.png')) == frame['png'], 'Changed AGE screenshot')
                if not old:
                    require(stages[base]['views'][light]['frames'][tag]['mask'] == frame['mask'],
                            'Unexpected pose change')
        if not styled:
            metrics[key] = measure((folder/(k+'.glb')).read_bytes(), k,
                                   {i: folder/i/'front.png' for i in LIGHTS})
        stages[key] = data
    frames = sum(len(view['frames']) for stage in stages.values() for view in stage['views'].values())
    n_legacy = sum(sum(stages[key]['legacy_png_equal'].values()) for key in ('baseline', 'hair14'))
    return dict(plate=plate, stages=stages, metrics=metrics, frames=frames, legacy_equal=n_legacy)


def run(work, write=False):
    root = work/LAB
    exe = seal(work)
    inputs = {name: digest(root/name) for name in ('pilot-eye/glints.json', 'paired/report.json')}
    glints = read_json(root/'pilot-eye/glints.json')
    paired = read_json(root/'paired/report.json')
    require(glints['renderer'] == paired['renderer_sha256'] == digest(exe), 'Mixed renderer versions')
    actors = {k: summarize(work, k) for k in SPEC['base']}
    report = dict(version='15.2', actors=actors, renderer=digest(exe), inputs=inputs, plan=digest(PLAN),
                  eyes=digest(CONFIG), glints=glints['results'], paired=paired['overall'],
                  frames=sum(x['frames'] for x in actors.values()),
                  legacy_equal=sum(x['legacy_equal'] for x in actors.values()))
    save(root/'report.json', report, write)
    template = Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    content = json.dumps(report, separators=(',', ':'), allow_nan=False).replace('<', r'\u003c')
    record(root/'index.html', template.replace('@@DATA@@', content).encode(), write)
    print('AGE matched views:', report['frames'], 'legacy studio PNGs:', report['legacy_equal'])


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--work', type=Path, default=WORK)
    cli.add_argument('--write', action='store_true')
    run(**vars(cli.parse_args()))
