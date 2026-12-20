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
from face_v10_blind_render import scene
from surface import normals
from PIL import Image
from face_v8_cal_preview import raster
from face_v6_scan import CREDIT, SOURCE
from face_v14_real_eval import ENGINE, ROOT, KEYS, measured, plan
from mv_measure import digest, read_json
from verify import require

STUDIO = WORK / 'face-v8-review/after'


def crop(p,faces):
    # Identical physical window at native density, for all sources.
    x,y,z=p.T
    inside=(np.abs(x)<81.)&(y>-92.)&(y<98.)&(z>-75.)&(z<40.)
    tri=faces[inside[faces].all(axis=1)]
    pts,back=np.unique(p[tri].reshape(-1,3),axis=0,return_inverse=True)
    f=back.reshape(-1,3)
    n=normals(pts,f)
    require(len(f)>5000 and np.all(np.linalg.norm(n,axis=1)>.8),'Inadequate clay geometry')
    return (pts*.001).astype('<f4'),n.astype('<f4'),f.astype('<u4')


def compare(mask,cam,position,points,tri):
    """Independent perspective coverage sampled at raw SSAA pixel centres."""
    with Image.open(mask) as image:
        require(image.size==(1408,1408),'Bad image size')
        observed=np.asarray(image.convert('L'))[2::4,2::4]>128
    eye=np.asarray(cam['eye'])
    z=np.array(cam['target'])-eye
    z/=np.linalg.norm(z)
    x=np.cross(z,[0.,1.,0.])
    x/=np.linalg.norm(x)
    c=(points+position-eye)@np.stack([x,np.cross(z,x),z],axis=1)
    require(c[:,2].min()>0.,'Negative depth')
    xy=352.+(352./np.tan(np.radians(cam['fov']/2.)))*c[:,:2]/c[:,2:]
    a,b,d=xy[tri].transpose(1,0,2)
    u,v=b-a,d-a
    front=u[:,0]*v[:,1]<u[:,1]*v[:,0]
    depth=raster((2.*xy-.5)/4.,c[:,2],None,tri[front],(352,352),depth_only=True)
    expected=depth>0
    union=(observed|expected).sum()
    require(union>5000,'Missing subject')
    iou=float((observed&expected).sum()/union)
    require(iou>.995,'Projection drift')
    return iou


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
        metadata = dict(id='face', title='HUTUBS facial crop in mm and AGE V14 local controls',
                        credit=CREDIT, source=SOURCE, license='CC BY 4.0, converted from metres before inspection',
                        license_url='https://creativecommons.org/licenses/by/4.0/')
        emit_static(tmp / 'face.glb', q, n, tri, metadata)
        shutil.copyfile(STUDIO / 'stage.age3d.at', tmp / 'stage.age3d.at')
        atom(ENGINE, tmp, 'study', scene_data)
        for attempt in range(3):
            # Concurrent WGPU jobs can exit with no output. Retry only a silent
            # process exit. Never suppress an AGE failure report or replace a frame.
            frames = tmp / f'frames-{attempt}'
            child = subprocess.run([ENGINE, 'check', 'study.age3d.at', frames, '--ssaa', '2','--masks','subjects'],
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
        iou={}
        for s,cam in zip(result['shots'],scene_data['shots']):
            iou[s['name']]=compare(frames/s['subject_masks']['face'],cam,scene_data['entities'][1]['position'],q,tri)
            require(s['subjects']['face'] > 0 and not s['inspection']['failures'], 'Missing face')
            file = s['name'] + '.png'
            record(folder / file, (frames / file).read_bytes(), write)
            images[file] = digest(folder / file)
        return dict(images=images, iou=iou, glb=digest(tmp / 'face.glb'), scene=digest(tmp / 'study.age3d.at'),
                    triangles=len(tri), adapter=result['adapter'], backend=result['backend'])


def render(write=False):
    cfg = plan()
    keys = set(read_json(ROOT/'results.json')['subjects']) | set(KEYS)
    frames = {}
    for key,p,f,meta,obs in measured(cfg):
        if obs is None:
            continue
        frames[key] = capture(ROOT / 'renders' / key, p, f, write)
        print(key, frames[key]['backend'], len(frames[key]['images']), flush=True)
    require(set(frames) == keys and len({v['scene'] for v in frames.values()}) == 1, 'Missing or different scenes')
    save(ROOT / 'frames.json', dict(engine=digest(ENGINE), stage=digest(STUDIO / 'stage.age3d.at'),
                                    actors=digest(ROOT / 'actors.json'), items=frames), write)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true')
    render(parser.parse_args().write)
