"""Secondary paired portrait rig. Same signals and lights for both generations."""
from argparse import ArgumentParser
from copy import deepcopy
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import source, rig, run_view
from face_v152_runtime import seal
from face_v154 import ACTORS, ROOT, PLAN, folder
from mv_measure import read_json, digest
from nose_v5_mesh import parse, channel, repack
from verify import require

SETUP = Path(__file__).with_suffix('.at')
SPEC = read_json(SETUP)
LIGHTS = dict(soft=0, west=-1, east=1)


def signals(times, pose):
    """Joint blink with a brief fixation shift, then a small asymmetric lip lift."""
    rest, lower, left, right = pose
    require(all(0 <= v <= .2 for v in pose) and np.all(np.diff(times)>0), 'Unsafe resting pose')
    out = np.zeros((len(times), 13), dtype='<f4')
    def curve(points):
        x, y = zip(*points)
        return np.interp(times, x, y)
    out[:,3] = curve([(0,0),(.6,rest),(2.29,rest),(2.4,1.),(2.54,rest),
                      (5.7,rest),(6.05,.05),(6.8,rest),(10.5,rest),(11.3,0)])
    opened = 1.-out[:,3]
    out[:,4] = lower*opened*curve([(0,0),(.6,1.),(4.2,1.),(5.7,0),(7.1,1.),(10.5,1.),(11.3,0)])
    out[:,2] = opened*curve([(0,0),(2.54,0),(3.,.13),(4.8,.13),(5.25,0),(11.3,0)])
    for i,weight in enumerate((left,right)):
        out[:,9+i] = weight*curve([(0,0),(1.2,1.),(5.7,.88),(7.39,1.5),(9.7,.7),(11.3,0)])
    return out


def performance(blob, k):
    d, data = parse(blob)
    clip, = d['animations']
    samplers = {c['target']['path']:clip['samplers'][c['sampler']] for c in clip['channels']}
    w, q = samplers['weights'], samplers['rotation']
    times = channel(d,data,w['input']).ravel()
    names = d['meshes'][0]['extras']['targetNames']
    require([names[j] for j in (2,3,4,9,10)] == ['gaze','blink','look_down','corner_left','corner_right']
            and q['input']==w['input'] and len(times)==30, 'Changed AGE clip layout')
    weights = signals(times, SPEC['pose'][k])
    turns = np.zeros((len(times),4),dtype='<f4')
    turns[:,3] = 1.
    changes = {w['output']:weights.reshape(-1,1), q['output']:turns}
    out = repack(d, data, changes)
    new, buf = parse(out)
    for i in range(len(d['accessors'])):
        expected = changes[i] if i in changes else channel(d,data,i)
        require(np.array_equal(channel(new,buf,i),expected), 'Unexpected clip edit')
    return out, sha256(weights.tobytes()+turns.tobytes()).hexdigest()


def world(files,k,sign):
    angle = 'angle'+str(PLAN[k]['yaw'])
    cfg = rig(files,'studio',['front',angle])
    e = cfg['environment']
    entry = SPEC['side' if sign else 'soft']
    e['exposure'] = entry['exposure']
    e['lights'] = [dict(position=[(sign or 1)*x,y,z],color=row,energy=power,distance=4.5)
                   for x,y,z,power,*row in entry['lights']]
    # The mirrored pair uses symmetric directional fill.
    e['sun'] = [(sign or -1)*.6,.61,.56]
    front, oblique = cfg['shots']
    for label, shot, time in [('rest',front,1.2),('turn',oblique,1.2),('blink',front,2.4),
                              ('shift',front,4.2),('return',front,7.39)]:
        if not sign or label in ('rest','turn'):
            item = deepcopy(shot)
            item.update(name=label, time=time)
            cfg['shots'].append(item)
    return cfg


def run(write=False,replay=False, finish=False):
    exe = seal(WORK)
    result = {}
    for k in ACTORS:
        files = source(WORK,k)
        pair = result[k] = {}
        target = 'finish' if finish else 'styled'
        for mode in ('prior',target):
            path = folder(k,mode)
            pin = digest(path/(k+'.glb'))
            require(pin == read_json(path/'capture.json')['model'], 'Unpaired portrait source')
            out, signature = performance((path/(k+'.glb')).read_bytes(),k)
            dest = ROOT/'portrait'/k/mode
            record(dest/(k+'.glb'), out, write)
            record(dest/'stage.age3d.at',files['stage'].read_bytes(),write)
            views = {light:run_view(exe,dest,light,world(files,k,sign),write,replay)
                     for light,sign in LIGHTS.items()}
            pair[mode] = dict(parent=pin, model=digest(dest/(k+'.glb')),signal=signature,views=views)
            print('portrait', k, mode, flush=True)
        require(pair['prior']['signal']==pair[target]['signal'], 'Mismatched performance')
        for light in LIGHTS:
            for key in ('world','adapter','backend'):
                require(pair['prior']['views'][light][key]==pair[target]['views'][light][key],
                        'Unpaired portrait '+key)
    save(ROOT/'portrait'/('finish.json' if finish else 'report.json'),dict(actors=result,renderer=digest(exe),config=digest(SETUP),
         count=sum(len(l['frames']) for row in result.values() for mode in row.values()
                   for l in mode['views'].values())),write)


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--finish', action='store_true')
    group = cli.add_mutually_exclusive_group()
    group.add_argument('--write',action='store_true')
    group.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
