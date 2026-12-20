"""Post-review development control on calibrated heads. The original trial stays sealed."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np

from bake import WORK
from face_v10 import save
from face_v15 import CREDIT, PLAN
from face_v15_appearance import CAMERA_SHA, render_controls, summarize
from face_v152 import bake
from face_v152_diagnose import PAIRED
from face_v152_paired import FIELDS, GEOMETRY, FROZEN, models, landmarks
from face_v152_runtime import LAB, seal
from mv_measure import digest, read_json
from verify import require


def scores(rows):
    valid = [r for r in rows if r['detector']['protected']['ok']]
    def mean(values):
        return float(np.mean(values)) if values else None
    return dict(total=summarize(rows)['protected'],
                eye={m: mean([r['appearance']['protected']['eye'][m] for r in rows])
                     for m in ('zncc', 'mae', 'bias')},
                detector={m: mean([r['detector']['protected'][m] for r in valid])
                          for m in ('mean_pp', 'iris_pp')}, valid=len(valid))


def run(work, write=False, replay=False):
    work = work.resolve()
    exe = seal(work)
    dest = work/LAB/'transfer'
    previous = work/'face-v15-lab/cameras.json'
    paired = work/LAB/'paired/report.json'
    captured = work/'face-v10-lab/camera/report.json'
    require(digest(previous) == FROZEN and digest(paired) == PAIRED and
            digest(captured) == CAMERA_SHA, 'Unregistered comparisons')
    original = read_json(paired)
    require(original['renderer_sha256'] == digest(exe), 'Changed lighting engine')
    photos = read_json(captured)['views']
    cases, views = {}, []
    for pose in PLAN['cases']:
        variants, inputs = models(work, pose, read_json(previous),
                                  lambda blob, k: bake(blob, k, preserve_orbit=True))
        require(inputs == original['cases'][pose], 'Changed source')
        rows = render_controls(work, exe, pose, dict(protected=variants['v152']), dest,
                               write, replay, renderer_sha=digest(exe))
        for row in rows:
            key = row['key']
            before, = [r for r in original['views'] if r['pose'] == pose and r['key'] == key]
            src, = [r for r in photos if r['pose'] == pose and r['key'] == key]
            require(all(row[k] == before[k] for k in FIELDS) and
                    all(row['stages']['protected'][k] == before['stages']['v152'][k]
                        for k in GEOMETRY), 'Different capture')
            row['detector'] = landmarks(work, row, src['photo'],
                                        dict(protected=dest/pose/'protected'/(key+'.png')))
            row['means'] = summarize([row])
        cases[pose] = scores(rows)
        print(pose, cases[pose], flush=True)
        views.extend(rows)
    require(len(views) == 6, 'Incomplete cohort')
    result = dict(credit=CREDIT, paired_sha256=PAIRED, renderer_sha256=digest(exe),
                  protocol='Post-review control on previously seen images. Keep the V15.1 colour gain '
                           'without additional vertex lift around the orbit. All other controls unchanged.',
                  views=views, by_pose=cases, overall=scores(views))
    save(dest/'report.json', result, write)
    print(result['overall'])
    return result


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    flags = parser.add_mutually_exclusive_group()
    flags.add_argument('--write', action='store_true')
    flags.add_argument('--replay', action='store_true')
    run(**vars(parser.parse_args()))
