"""V15.8 eyelid safety, optical visibility and oral aperture on the final hairless heads."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor

import numpy as np

from bake import WORK
from face_v8_calibration import raster
from face_v10 import save
from face_v10_check import readback
from face_v11 import TARGETS
from face_v13_eye_review import measure
from face_v152_runtime import seal
from face_v153_lid_review import views,source
from face_v156_lid import profile,socket,masks
from face_v156_lid_review import shoot,audit,KEYS
from face_v158_oral import SPEC,dental_parts
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require

LAB=WORK/'face-v15-8-lab'
HISTORY=WORK/'face-v15-7-lab'


def visible(q,f,dental):
    """Frontmost teeth, grid pitch 0.2 mm at the central lip aperture."""
    grid=q.copy()
    grid[:,1]+=36.
    def depth(tri):
        return raster(grid*5.,tri,120)[:,:,2]
    z=depth(f[dental[f].all(1)])
    head=depth(f)
    return int(np.sum(np.isfinite(z)&(z==head)))/25.


def study(blob,k):
    p,m,f,_=readback(blob,k,names=TARGETS)
    doc,buf=parse(blob)
    attr=doc['meshes'][0]['primitives'][0]['attributes']
    uv=channel(doc,buf,attr['TEXCOORD_0'])
    eye,_=masks(uv)
    dental,parts=dental_parts(p,f,uv)
    widths=np.asarray([np.ptp(p[ids,0]) for ids in parts])
    ratio=float(widths[[2,3]].mean()/widths[[1,4]].mean())
    pose={}
    for name,i in [('rest',None),('open',0),('smile',1),('blink',3)]:
        q=p if i is None else p+m[i]
        gap=[]
        for side in (-1,1):
            c,_=socket(p[eye&(p[:,0]*side>0.)])
            gap.append(profile((q-c)*[side,1.,1.],side)['gap_mm'][1])
        pose[name]=dict(central_lid_mm=float(np.mean(gap)),lid_mm=gap,
                        central_lip_mm=float(q[468,1]-q[493,1]),
                        visible_mm2=visible(q,f,dental) if i!=3 else None)
    return dict(widths_mm=widths.tolist(),central_lateral_ratio=ratio,poses=pose)


def evaluate(k,path):
    prior=HISTORY/'actors'/k/'dense'/(k+'.glb')
    record=read_json(prior.parent/'model.json')
    require(digest(prior)==record['sha256'],'V15.7 model drift')
    baseline=prior.read_bytes()
    stats=record['stats']['eyes']
    before=measure(baseline,k,stats)
    final=path.read_bytes()
    after=measure(final,k,stats)
    require(after==before and after['max_endpoint_error_mm']<.025,'Ocular orbit or closed rim drift')
    result=audit(path,k)
    diagnostics={label:study(blob,k) for label,blob in [('v157',baseline),('v158',final)]}
    for v in diagnostics.values():
        require(0.<v['poses']['blink']['central_lid_mm']<.26,'Lids not closed')
    return dict(**result,before=before,after=after,targets_mm=stats['targets_mm'],
                controls=stats['controls'],previous=digest(prior),geometry=diagnostics)


def run(write=False,replay=False):
    exe=seal(WORK)
    root=LAB/'eye'
    sources={k:LAB/'actors'/k/'bare'/(k+'.glb') for k in KEYS}
    cases={}
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs={k:pool.submit(evaluate,k,sources[k]) for k in KEYS}
        for k in KEYS:
            cases[k]=shoot(WORK,exe,sources[k],root/k,k,write,replay)
        for k,job in jobs.items():
            result=job.result()
            require(digest(sources[k])==result['sha256'],'Actor changed during capture')
            cases[k].update(result)
            require(result['skin_pass'] and not any(result['flips'].values()),'Self intersection')
            require(not any(cases[k]['visibility'][tag]['pixels_ge2']
                    for tag in ('blink','blink35','blink60')),'Visible closed cornea')
            save(root/k/'report.json',cases[k],write)
            print(k,result['peak'],flush=True)
            for v,measurements in result['geometry'].items():
                print(k,v,'central/lateral',measurements['central_lateral_ratio'],
                      'smile',measurements['poses']['smile'],flush=True)
    report=dict(version='15.8',renderer=digest(exe),config=digest(SPEC),actors=cases,
                frame_count=len(KEYS)*len(views(source(WORK,'f1'))['shots'])*2,
                protocol='18 collision samples plus 13 isolated endpoints. Eye pole at 59 track times. '
                'Baseline same V15.7 gaze target, 3 closed views toggling V2 optical response. '
                'Visible teeth area uses frontal orthographic rays at 0.2 mm pitch. '
                'Ratio uses projected X spans of the upper central and lateral tooth shells. '
                'Lid gap averaged between eyes at the central guide. These are model measurements.')
    save(root/'report.json',report,write)
    return report


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
