"""Render matched AGE grey-clay views. The temporary per-identity GLBs stay local."""
from argparse import ArgumentParser
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import time

import numpy as np

from bake import WORK, atom, shot
from face_v6_scan_preview import emit_static
from face_v9_surface_review import record
from face_v10 import save
from face_v10_blind_render import crop, scene
from face_v13_real_eval import ACTORS, ENGINE, ROOT, VERSIONS, meshes, plan
from mv_measure import digest
from verify import require

STUDIO = WORK / 'face-v8-review/after'


def capture(folder, p, f, write=False):
    cfg = plan()
    require(digest(ENGINE) == cfg['renderer'], 'Pinned AGE build changed')
    scene_data = scene(STUDIO)
    target = np.array([0., 1.575, -.025])
    scene_data['shots'] = [dict(shot(k, deg, 0., target, 1., 11.9), subjects=['face'])
                           for k, deg in cfg['angle_degrees'].items()]
    if write:
        folder.mkdir(exist_ok=True, parents=True)
    with TemporaryDirectory(dir=folder, prefix='surface-') as temp:
        tmp = Path(temp)
        q, n, tri = crop(p, f)
        metadata = dict(id='face', title='AGE V13 local morphology inspection',
                        credit='AGE and Yaopu Zhao et al.', source='https://osf.io/xk4f6/',
                        license='Local evaluation only. Nominal scale, no metric calibration.',
                        license_url='https://doi.org/10.17605/OSF.IO/XK4F6')
        emit_static(tmp / 'face.glb', q, n, tri, metadata)
        shutil.copyfile(STUDIO / 'stage.age3d.at', tmp / 'stage.age3d.at')
        atom(ENGINE, tmp, 'study', scene_data)
        for attempt in range(3):
            # Concurrent WGPU jobs can exit with no output. Retry only a silent
            # process exit. Never suppress an AGE failure report or replace a frame.
            frames = tmp / f'frames-{attempt}'
            child = subprocess.run([ENGINE, 'check', 'study.age3d.at', frames, '--ssaa', '2'],
                                   capture_output=True, cwd=tmp)
            if not child.returncode:
                break
            if child.stderr or child.stdout or attempt == 2:
                raise RuntimeError((child.returncode, child.stderr[-800:], child.stdout[-800:]))
            print('Silent AGE exit', child.returncode, folder.name, 'retrying', flush=True)
            time.sleep(1. + attempt)
        result = json.loads(child.stdout)
        require(result['passed'] and result['size'] == [704, 704] and result['ssaa'] == 2
                and [s['name'] for s in result['shots']] == list(cfg['angle_degrees']), 'AGE check failed')
        images = {}
        for s in result['shots']:
            require(s['subjects']['face'] > 0 and not s['inspection']['failures'], 'Missing face')
            file = s['name'] + '.png'
            record(folder / file, (frames / file).read_bytes(), write)
            images[file] = digest(folder / file)
        return dict(images=images, glb=digest(tmp / 'face.glb'), scene=digest(tmp / 'study.age3d.at'),
                    triangles=len(tri), adapter=result['adapter'], backend=result['backend'])


def render(write=False):
    cfg = plan()
    keys = set(cfg['test'] + cfg['development']) | {v+'/'+a for v in VERSIONS for a in ACTORS}
    frames = {}
    for key, p, f in meshes():
        frames[key] = capture(ROOT / 'renders' / key, p, f, write)
        print(key, frames[key]['backend'], len(frames[key]['images']), flush=True)
    require(set(frames) == keys and len({v['scene'] for v in frames.values()}) == 1, 'Missing or different scenes')
    save(ROOT / 'frames.json', dict(engine=digest(ENGINE), stage=digest(STUDIO / 'stage.age3d.at'),
                                    actors=digest(ROOT / 'actors.json'), items=frames), write)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    render(parser.parse_args().write)
