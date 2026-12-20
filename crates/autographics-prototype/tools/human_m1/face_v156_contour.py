"""Replay V15.5 grey-plate contours on the two captured neutral bare models."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np

from bake import WORK
from face_v10 import save
from face_v12_measure import depth
from face_v12_projection import PLAN, edges, matrix, mesh, project, reference, rig, score
from face_v152_capture import source
from face_v152_runtime import seal
from face_v153 import ACTORS, scene
from face_v153_measure import overlap
from face_v156_motion import PLAN as TISSUE
from mv_measure import digest, read_json
from verify import require

PINS = {
    'f1': '1247debba725332b6a69dac4abd8e3445c10ca21ca8fc83c23ba26395014260a',
    'm1': '8486b7e5428130f74dde6d821730db9676be76ef45d4dbb342a0e86190b4a8f6'
}
LAB = 'face-v15-6-lab'


def measure(work, k, candidate):
    root = work/'face-v15-5-lab'
    path = work/'face-v15-3-lab'/'actors'/k/'measurement.json'
    require(digest(path) == PINS[k], 'Changed grey-plate history')
    past = read_json(path)
    tags = past['matched']
    files = source(work,k)
    yaw = read_json(files['measurement'])['calibration']['yaw']
    require(tags == ['front', 'angle'+str(yaw), 'profile'], 'Changed reference views')
    expected = scene(files,k,'studio',yaw)
    exe = digest(seal(work))
    folders = dict(v155=root/'actors'/k/'bare',v156=candidate)
    models, frames, geometry = {}, {}, {}
    for name, folder in folders.items():
        path = folder/(k+'.glb')
        capture = read_json(folder/'capture.json')
        log = capture['views']['studio']
        models[name] = digest(path)
        require(capture['renderer'] == exe and capture['model'] == models[name],
                'Capture model or AGE changed')
        require(read_json(folder/'studio.json') == expected
                and digest(folder/'studio.age3d.at') == log['world']
                and digest(folder/'stage.age3d.at') == digest(files['stage']), 'Studio changed')
        frames[name] = {tag: log['frames'][tag] for tag in tags}
        for tag in tags:
            require(digest(folder/'studio'/(tag+'.png')) == frames[name][tag]['png'],
                    'Changed studio frame')
        geometry[name] = mesh(path.read_bytes(),k)
    p, f = geometry['v155']
    require(models['v155'] == TISSUE[k]['bare'] and np.array_equal(f, geometry['v156'][1]),
            'Changed history or topology')
    ed = edges(f[(p[:,1] > -106.)[f].all(1)])
    require(digest(root/'contour.json')=='3a93662b9f8e8729a10461f7b8c2ce71580cec63bc21a90f20595bea064b3588',
            'V15.5 report changed')
    old=read_json(root/'contour.json')['actors'][k]['views']
    views = {}
    for tag in tags:
        frozen = past['views'][tag]
        angle, kind, frame = (frozen[key] for key in ('angle','kind','frame'))
        ref = reference(work,k,kind)
        camera = matrix(k,rig(k,angle))
        faces, iou = {}, {}
        for name,folder in folders.items():
            xy, z = project(geometry[name][0],camera)
            iou[name] = overlap(folder.parent,k,folder.name,tag,frames[name][tag]['mask'],
                                depth(xy,z,f) > 0.)
            faces[name] = score(xy,ed,frame,ref,kind)
        require(faces['v155'] == old[tag]['faces']['v155'] and iou['v155'] == old[tag]['iou']['v155'],
                'V15.5 reference projection failed to replay')
        views[tag] = dict(angle=angle,kind=kind,frame=frame,faces=faces,iou=iou,
                          delta_pp=faces['v156']['mae_pp']-faces['v155']['mae_pp'])
    means = {v: float(np.mean([views[tag]['faces'][v]['mae_pp'] for tag in tags])) for v in folders}
    return dict(matched=tags, views=views, mean_pp=means, models=models, frames=frames,
                minimum_iou=min(min(item['iou'].values()) for item in views.values()))


def run(work=WORK,write=False):
    actors = {}
    for k in ACTORS:
        item = actors[k] = measure(work,k,work/LAB/'actors'/k/'bare')
        print(k,item['mean_pp'],'minimum IoU',item['minimum_iou'],flush=True)
    result = dict(actors=actors, history=PINS, reference=PLAN['plate_sha256'],
                  protocol='Equal-view mean of absolute contour residuals in percent of head height. '
                           'Existing grey plate, frozen registration. IoU checks CPU vs AGE masks only.',
                  minimum_iou=min(row['minimum_iou'] for row in actors.values()))
    save(work/LAB/'contour.json',result,write)
    return result


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args = cli.parse_args()
    run(args.work.resolve(),args.write)
