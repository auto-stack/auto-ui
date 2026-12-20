"""Frozen 2 x 2 eye-chart and skin response diagnostic. No fitting or selection."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK
from face_v8_calibration import BOXES
from face_v10 import save
from face_v15 import CREDIT, PLAN
from face_v15_appearance import render_controls
from face_v15_gaze import describe
from face_v152 import bake
from face_v152_paired import FIELDS, FROZEN, GEOMETRY, models
from face_v152_runtime import LAB, seal
from mv_measure import digest, read_json
from verify import require

PAIRED = '8db9ad2084ea491d046c082efd5347982eb38cef7f34dd14f164cc4f36f90c39'
STAGES = ('v151', 'eyes', 'skin', 'v152')
GROUPS = dict(eyes=('eyes',), skin=('pigment', 'relief', 'film'))


def effects(v151, eyes, skin, v152):
    """Signed differences in the measured scores. Do not add ZNCC as if linear."""
    return dict(v151=v151, eyes=eyes, skin=skin, v152=v152,
                eyes_only=eyes-v151, skin_only=skin-v151,
                eyes_with_skin=v152-skin, skin_with_eyes=v152-eyes,
                interaction=v152-skin-eyes+v151, total=v152-v151)


def summarize(rows):
    return {region: {metric: effects(*(
                float(np.mean([r['appearance'][stage][region][metric] for r in rows]))
                for stage in STAGES)) for metric in ('zncc', 'mae', 'bias')}
            for region in BOXES}


def compare(row, prior, paired, ends, groups=GROUPS):
    require(all(row[k] == prior[k] for k in FIELDS), 'Changed calibration')
    for stage in ('v151', 'v152'):
        meta = prior['stages'][stage]
        require(meta['glb_sha256'] == ends[stage] and
                digest(paired/row['pose']/stage/(row['key']+'.png')) == meta['frame_sha256'],
                'Endpoint drift')
        row['appearance'][stage] = prior['appearance'][stage]
        row['stages'][stage] = meta
    for stage in ('v151', 'v152', *groups):
        require(all(row['stages'][stage][key] == row['stages']['v151'][key]
                    for key in (*GEOMETRY, 'renderer_sha256', 'adapter', 'backend')),
                'Unpaired camera, coverage or AGE build')
        require(all(row['appearance'][stage][k]['samples'] == row['appearance']['v151'][k]['samples']
                    for k in BOXES), 'Inconsistent visible samples')
    if groups == GROUPS:
        row['eye'] = summarize([row])['eye']


def skin_summary(rows):
    """Eight skin combinations, original gaze and corneal shader in each."""
    def entry(region, metric):
        scores = {s: float(np.mean([r['appearance'][s][region][metric] for r in rows]))
                  for s in ('v151', *LAYERS, 'skin')}
        return dict(scores=scores, conditional={key: dict(
            alone=scores[key]-scores['v151'], on_others=scores['skin']-scores['without_'+key])
            for key in GROUPS['skin']})
    return {k: {m: entry(k, m) for m in ('zncc', 'bias', 'mae')} for k in BOXES}


LAYERS = {k: (k,) for k in GROUPS['skin']}
LAYERS.update({'without_'+k: tuple(i for i in GROUPS['skin'] if i != k) for k in GROUPS['skin']})


def run(work, write=False, replay=False, layers=False):
    work = work.resolve()
    age = seal(work)
    paired, dest = work/LAB/'paired', work/LAB/'diagnosis'
    groups, summary = GROUPS, summarize
    if layers:
        reference = read_json(dest/'report.json')
        require(reference['paired_sha256'] == PAIRED, 'Mismatched skin baseline')
        groups, summary, dest = LAYERS, skin_summary, work/LAB/'layers'
    prior = work/'face-v15-lab/cameras.json'
    require(digest(paired/'report.json') == PAIRED and digest(prior) == FROZEN,
            'Expected the frozen V15.1 and V15.2 reports')
    report = read_json(paired/'report.json')
    views, by_pose = [], {}
    for pose, case in PLAN['cases'].items():
        blobs, inputs = models(work, pose, read_json(prior), bake)
        require(inputs == report['cases'][pose], 'Changed gaze, gain or controls')
        ends = {s: sha256(blobs[s]).hexdigest() for s in ('v151', 'v152')}
        variants = {}
        for name, group in groups.items():
            blob, _ = bake(blobs['v151'], case['actor'], channels=group)
            require(describe(blob, pose)[4] == inputs['geometry_iris_sha256'],
                    'Changed geometry or iris coordinates')
            variants[name] = blob
        rows = render_controls(work, age, pose, variants, dest, write, replay,
                               renderer_sha=report['renderer_sha256'])
        for row in rows:
            baseline, = [r for r in report['views'] if r['pose'] == pose and r['key'] == row['key']]
            compare(row, baseline, paired, ends, groups)
            if layers:
                old, = [v for v in reference['views'] if v['pose'] == pose and v['key'] == row['key']]
                file = work/LAB/'diagnosis'/pose/'skin'/(row['key']+'.png')
                require(digest(file) == old['stages']['skin']['frame_sha256'] and
                        all(row[k] == old[k] for k in FIELDS), 'Changed combined skin control')
                row['appearance']['skin'] = old['appearance']['skin']
                row['stages']['skin'] = old['stages']['skin']
        by_pose[pose] = summary(rows)
        print(pose, by_pose[pose]['eye'], flush=True)
        views.extend(rows)
    require(len(views) == 6 and [(r['pose'], r['key']) for r in report['views']] ==
            [(r['pose'], r['key']) for r in views], 'Incomplete camera cohort')
    result = dict(version='15.2', credit=CREDIT, paired_sha256=PAIRED,
                  renderer_sha256=report['renderer_sha256'], shader_sha256=report['shader_sha256'],
                  protocol='Previously seen subjects. V15.1 and V15.2 endpoints from ../paired. '
                  'Two additional stages per camera from the same V15.1 neutral head. '
                  'Equal camera weights. Signed deltas are differences of scores. '
                  'Periocular windows include skin, lashes, lids and sclera. Photo lighting unmatched.',
                  boxes_mm=BOXES, channels=groups, views=views, by_pose=by_pose, overall=summary(views))
    if layers:
        result['protocol'] = ('All eight combinations of pigment, normals and film on the V15.1 eye. '
                              'No fit. Six extra stages, with original and full skin controls reused. '
                              'alone = layer minus baseline. on_others = full minus omitted layer.')
    save(dest/'report.json', result, write)
    return result


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--layers', action='store_true')
    flags = parser.add_mutually_exclusive_group()
    flags.add_argument('--write', action='store_true')
    flags.add_argument('--replay', action='store_true')
    run(**vars(parser.parse_args()))
