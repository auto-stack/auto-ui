"""Validate V15.7 ocular fixation after retargeting, plus AGE visibility and eye contacts."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor

import numpy as np

from bake import WORK
from face_v10 import save
from face_v12_real import actor_mesh
from face_v12_real_eval import measure as scan
from face_v13_eye_review import measure
from face_v152_runtime import seal
from face_v153_lid_review import views,source
from face_v153_panels import hut
from face_v156_lid_review import shoot,audit,KEYS
from face_v157_eye import CONFIG,bake,optics
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require

LAB=WORK/'face-v15-7-lab'
HISTORY=WORK/'face-v15-6-lab'


def evaluate(k,path,pilot):
    prior=HISTORY/'actors'/k/'skin'/(k+'.glb')
    require(digest(prior)==read_json(prior.parent/'capture.json')['model'],'Changed starting head')
    base=prior.read_bytes()
    study,stats=bake(base,k)
    sample,_=optics(study,k)
    ref=LAB/'pilot-eye/fitted/optics'/k/(k+'.glb')
    if pilot:
        require(sample==ref.read_bytes() and path==ref,'Changed pilot')
    else:
        require(path.parent.name=='bare','Unexpected source')
    old=read_json(WORK/'face-v14-lab'/'actors'/k/'build.json')['eye']
    before=measure(base,k,old)
    target=path.read_bytes()
    after=measure(target,k,stats)
    require(after['max_endpoint_error_mm']<.025,'Gaze endpoint failed')
    src=read_json(prior.parent/'studio.json')['shots'][0]
    require(src['name']=='front','Changed calibration')
    d2,b2=parse(target)
    # Compare the two eye domains, not the full mesh. A jaw pass may change
    # which unrelated accessors are repacked before the final appearance.
    from face_v157_eye import masks,read_texture,BOX
    v,a=parse(sample)
    one,two=v['meshes'][0]['primitives'][0],d2['meshes'][0]['primitives'][0]
    eye,_=masks(channel(v,a,one['attributes']['TEXCOORD_0']))
    for r,s in zip([one['attributes'],*one['targets']],[two['attributes'],*two['targets']]):
        for name in ('POSITION','NORMAL'):
            require(np.array_equal(channel(v,a,r[name])[eye],channel(d2,b2,s[name])[eye]),
                    'Lost ocular transform '+name)
    x,y,r,b=BOX
    require(np.array_equal(read_texture(v,a,0)[y:b,x:r],read_texture(d2,b2,0)[y:b,x:r]),
            'Lost cornea optics')
    if pilot:
        p,q=[scan(*actor_mesh(file,k),hut.plan()) for file in (prior,path)]
        changes={n:float(np.nanmax(np.abs(p[n]-q[n]))) for n in p}
        require(max(changes.values())<1.e-5,'Eye-only scan observables changed')
    else:
        changes=None
    result=audit(path,k)
    return dict(**result,before=before,after=after,targets_mm=stats['targets_mm'],
                controls=stats['controls'],isolated_scan_max_mm=changes)


def run(write=False,replay=False,pilot=False):
    exe=seal(WORK)
    root=LAB/('pilot-eye/fitted/checks' if pilot else 'eye')
    sources={k:(LAB/'pilot-eye/fitted/optics'/k if pilot else
                LAB/'actors'/k/'bare')/(k+'.glb') for k in KEYS}
    cases={}
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs={k:pool.submit(evaluate,k,sources[k],pilot) for k in KEYS}
        for k in KEYS:
            cases[k]=shoot(WORK,exe,sources[k],root/k,k,write,replay)
        for k,job in jobs.items():
            result=job.result()
            require(digest(sources[k])==result['sha256'],'Changed actor')
            cases[k].update(result)
            require(result['skin_pass'] and not any(result['flips'].values()),'Surface contact issue')
            save(root/k/'report.json',cases[k],write)
            print(k,result['after'],result['peak'],[cases[k]['visibility'][name]['pixels_ge2']
                  for name in ('blink','blink35','blink60')],flush=True)
    report=dict(version='15.7',renderer=digest(exe),config=digest(CONFIG),actors=cases,
                frame_count=len(KEYS)*len(views(source(WORK,'f1'))['shots'])*2,
                protocol='18 samples and 13 morph endpoints for collisions. 59 moment fixation '
                'checks including midpoint interpolation. 3 angles with and without V2 optics. '
                'Threshold 2 in any RGB channel detects exposed shading only. Pole convergence '
                'uses an authored optical offset and shared target, not a measured visual axis.')
    save(root/'report.json',report,write)
    return report


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--pilot',action='store_true')
    flags=parser.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(parser.parse_args()))
