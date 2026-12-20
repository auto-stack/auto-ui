"""V15.9 eyelid relief, coupled expression contact checks and calibrated optical probes."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor

import numpy as np
from scipy.spatial import cKDTree

from bake import WORK
from face_v6_model import surface_component
from face_v8_contacts import evaluate as contacts
from face_v9_surface_check import identify,load
from face_v10 import save
from face_v10_check import readback
from face_v11 import TARGETS
from face_v13_eye_review import measure
from face_v152_runtime import seal
from face_v153_lid_review import views,source
from face_v156_lid_review import shoot,audit,KEYS
from face_v158_oral_review import study
from face_v159_tissue import SPEC,dental_parts,couple
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require

LAB=WORK/'face-v15-9-lab'
HISTORY=WORK/'face-v15-8-lab'


def controls():
    """Simultaneous smile/blink, unilateral pull/blink and speech transitions."""
    pairs=[(1,3),(9,3),(10,3),(0,1),(7,1),(6,8)]
    grid=[]
    for first,second in pairs:
        for t in (.25,.5,.75):
            raw=np.zeros(len(TARGETS))
            raw[first]=t
            raw[second]=1. if second==3 else 1.-t
            grid.append(raw)
    return couple(grid)


def combinations(blob,k):
    p,m,f,_=readback(blob,k,names=TARGETS)
    a,d,tri,_=load((WORK/'face-v9-lab/surface/after'/(k+'.glb')).read_bytes(),k)
    require(np.array_equal(f[:len(tri)],tri),'Unknown rig')
    weights=controls()
    times=np.arange(len(weights),dtype=float)
    data=(p,m,f,(times,weights))
    table={}
    for name,tags in identify(a,d,tri):
        if name not in ('oral','orbital'):
            continue
        tags=np.r_[tags,np.full(1212,1 if name=='oral' else -1),np.full(len(p)-len(a)-1212,-1)].astype(int)
        poses=contacts(data,name,tags,times,use_track=True)['poses']
        require(all(not row['degenerate'] and not sum(row['flips'].values())
                    and not row['counts']['skin_skin']
                    and (name!='oral' or not sum(row['counts'].values())) for row in poses),
                'Unsafe combined '+name+' pose '+k+' '+str([i for i,row in enumerate(poses)
                if row['degenerate'] or sum(row['flips'].values()) or row['counts']['skin_skin']
                or (name=='oral' and sum(row['counts'].values()))]))
        table[name]=poses
    return table


def geometry(blob,k):
    result=study(blob,k)
    p,m,f,(time,keys)=readback(blob,k,names=TARGETS)
    doc,buf=parse(blob)
    uv=channel(doc,buf,doc['meshes'][0]['primitives'][0]['attributes']['TEXCOORD_0'])
    skin=surface_component(p,f,520)[0]
    _,parts=dental_parts(p,f,uv)
    times=np.sort(np.r_[time,.5*(time[:-1]+time[1:])])
    weights=np.asarray([np.interp(times,time,x) for x in keys.T]).T
    trace=[dict(time_s=float(t),gap_mm=float(p[468,1]-p[493,1]+w@(m[:,468,1]-m[:,493,1])))
           for t,w in zip(times,weights)]
    result['lip_trace']=trace
    result['min_gap_mm']=min(row['gap_mm'] for row in trace)
    require(result['min_gap_mm']>0.,'Crossed vermilion seam')
    for name,i in [('rest',None),('open',0),('smile',1),('blink',3),('viseme_o',6),('viseme_i',7)]:
        q=p if i is None else p+m[i]
        tree=cKDTree(q[skin])
        row=result['poses'].setdefault(name,{})
        for label,arch in [('upper',parts[:6]),('lower',parts[6:])]:
            row[label+'_nearest_skin_vertex_mm']=float(tree.query(q[np.concatenate(arch)])[0].min())
        row['corner_width_mm']=float(q[7803,0]-q[435,0])
        row['corner_elevation_mm']=float(q[[7803,435],1].mean()-p[[7803,435],1].mean())
    return result


def evaluate(k,path):
    prior=HISTORY/'actors'/k/'bare'/(k+'.glb')
    record=read_json(prior.parent/'model.json')
    require(digest(prior)==record['sha256'],'V15.8 model drift')
    baseline=prior.read_bytes()
    stats=read_json(HISTORY/'eye/report.json')['actors'][k]
    before=measure(baseline,k,stats)
    final=path.read_bytes()
    after=measure(final,k,stats)
    require(after==before and after['max_endpoint_error_mm']<.025,'Ocular orbit or closed rim drift')
    result=audit(path,k)
    diagnostics={label:geometry(blob,k) for label,blob in [('v158',baseline),('v159',final)]}
    for v in diagnostics.values():
        require(0.<v['poses']['blink']['central_lid_mm']<.26,'Lids not closed')
    return dict(**result,before=before,after=after,targets_mm=stats['targets_mm'],
                controls=stats['controls'],previous=digest(prior),geometry=diagnostics,combined=combinations(final,k))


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
    report=dict(version='15.9',renderer=digest(exe),config=digest(SPEC),actors=cases,
                frame_count=len(KEYS)*len(views(source(WORK,'f1'))['shots'])*2,
                protocol='18 collision samples plus 13 isolated endpoints. Eye pole at 59 track times. '
                'Baseline same V15.8 gaze target, 3 closed views toggling V2 optical response. '
                'Visible teeth area uses frontal orthographic rays at 0.2 mm pitch. '
                'Ratio uses projected X spans of the upper central and lateral tooth shells. '
                'Lid gap averaged between eyes at the central guide. Nearest skin vertex is a discrete proxy, not a triangle gap or contact force. 18 coupled oral/orbital evaluations use dimensionless shape keys. These are model measurements.')
    save(root/'report.json',report,write)
    return report


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
