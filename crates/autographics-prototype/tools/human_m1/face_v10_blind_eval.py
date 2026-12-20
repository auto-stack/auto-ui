"""Frozen V10 scoring: fit both AGE templates per neutral and test sparse motion reconstruction."""
import numpy as np

from bake import write_json
from face_v6_stats import LM,rigid
from face_v7_dense import anchors
from face_v8_base import Head
from face_v8_calibration import regions,raster
from face_v9_field import CONFIG,centres,fit,warp,controls,partition,usable
from face_v9_inputs import POINTS
from face_v9_model import geometry
from face_v10_blind_data import PIN,load,protocol
from face_v10_blind import ACTIONS,charts,displaced,guide_rows,predict,verify_lock
from mv_measure import read_json,digest
from verify import require


def template(work,actor,mean):
    base=work/'face-v8-review'
    head=Head(base/'before'/(actor+'.glb'),actor)
    src=base/'after'/(actor+'.glb')
    require(digest(src)==read_json(base/'shape.json')[actor]['glb_sha256'],'Unexpected AGE source')
    rec=dict(actor=actor,rotation_rad=[0.]*3,translation_mm=[0.]*3)
    _,_,_,_,p,f,ball=geometry(rec,src.read_bytes())
    ids=anchors(head)
    # One rigid transform per base, determined on the training mean only.
    R,t=rigid(p[ids],mean[list(LM.values())])
    p=p@R+t
    eyes=centres(p,ball)
    return p,f,eyes,dict(zip(LM,p[ids])),raster(p,usable(p,f),100)


def identity(src,neutral,scan,cfg,tile):
    p,f,eyes,controls_3d,before=src
    # These are template correspondences. No pupil or brow photographic
    # observations exist in the anonymous tier. Use the same V9 weights with
    # a geometrical substitute at each unsupported slot, including the two
    # leading gaze-downweighted and last contour-downweighted slots.
    names=('inner_eye_neg','inner_eye_pos','outer_eye_neg','outer_eye_pos',
           'alar_base_neg','alar_base_pos','philtrum','tip','subnasale',
           'alar_outer_neg','alar_outer_pos','mouth_corner_neg','mouth_corner_pos',
           'lip_seam','upper_lip','lower_lip','cupid_neg','cupid_pos','cheek_pos')
    # Keep bilateral symmetry in the sampled chart: the last control is
    # centered between cheeks. XY only, no depth values are passed to this fit.
    points={k:dict(source=controls_3d[n],point=neutral[LM[n]],median_px=0.)
            for k,n in zip(POINTS,names)}
    points['chin']=dict(source=.5*(controls_3d['cheek_pos']+controls_3d['cheek_neg']),
                        point=.5*(neutral[LM['cheek_pos']]+neutral[LM['cheek_neg']]),median_px=0.)
    # Remove target depths from the training grid in addition to the V9 mask.
    training=scan.copy()
    training[tile,2]=np.nan
    record=fit(p,f,eyes,points,training,cfg)
    after=warp(p,eyes,*controls(record,cfg),cfg)
    original=usable(p,f)
    return after,original,before,raster(after,original,100),record


def score_depth(scan,before,after,tile):
    common=np.logical_and.reduce([np.isfinite(v[:,:,2]) for v in (scan,before,after)])
    masks=regions(scan)
    masks['all']=np.logical_or.reduce(list(masks.values()))
    out={}
    for k,mask in masks.items():
        requested=mask&tile
        keep=requested&common
        require(keep.sum()>0,'No valid holdout rays')
        d=[np.abs(v[keep,2]-scan[keep,2]) for v in (before,after)]
        out[k]=dict(requested=int(requested.sum()),shared=int(keep.sum()),
                    coverage=float(keep.sum()/requested.sum()),before=float(d[0].mean()),
                    after=float(d[1].mean()),p95=float(np.quantile(d[1],.95)))
    return out


def score_neutral(work,raw,f,mean,settings):
    cfg=read_json(CONFIG)
    geometry={a:template(work,a,mean) for a in settings['actors']}
    # Use the supplier's native orientation after centering on the neutral
    # nose tip. Registered control XYs are known. Do not prefit on test depths.
    records={}
    for key,g in raw.items():
        neutral=g['au0']
        scan=raster(neutral,f,100)
        tile=partition(scan[:,:,0],scan[:,:,1],cfg['scan_split'])
        row={}
        for actor,src in geometry.items():
            _,_,before,after,net=identity(src,neutral,scan,cfg,tile)
            result=score_depth(scan,before,after,tile)
            row[actor]=dict(depth=result,training_rays=net['training_cells'])
        records[key]=row
        print(key,[(a,round(r['depth']['all']['before'],3),round(r['depth']['all']['after'],3),
                   r['depth']['all']['shared']) for a,r in row.items()],flush=True)
    return records,depth_summary(records,settings)


def depth_summary(records,settings):
    require(all(set(vals)==set(settings['actors']) for vals in records.values()),'Missing template')
    results={}
    for name in next(iter(next(iter(records.values())).values()))['depth']:
        entries=[v['depth'][name] for cases in records.values() for v in cases.values()]
        results[name]=dict(before=float(np.mean([r['before'] for r in entries])),
                           after=float(np.mean([r['after'] for r in entries])),
                           min_coverage=min(r['coverage'] for r in entries),
                           shared=sum(r['shared'] for r in entries),
                           requested=sum(r['requested'] for r in entries),
                           improved=sum(r['after']<r['before'] for r in entries))
    all_area=results['all']
    checks=dict(coverage=all_area['min_coverage']>=settings['min_coverage'],
                absolute=all_area['after']<=settings['max_mae'],
                relative=all_area['after']<=settings['max_fraction_of_base']*all_area['before'])
    return dict(regions=results,criteria=checks,passed=all(checks.values()))


def score_motion(fields,model,settings,refs):
    guides,masks=charts(model['template'],model['stable'],refs,settings['guide_exclusion_mm'])
    require(np.array_equal(guides,model['control']),'Driver mismatch')
    result={}
    for au in ACTIONS:
        mu=model[au+'_mu']
        pcs=model[au+'_pcs']
        observed=fields[au]
        fitted=np.stack([predict(mu,pcs,guides,x[guides],settings['ridge']) for x in observed])
        result[au]={}
        for k,m in masks.items():
            def rms(err):
                return np.sqrt(np.average((err[:,m]**2).sum(2),axis=1,weights=model['area'][m]))
            rest,prior,final=rms(observed),rms(observed-mu),rms(observed-fitted)
            result[au][k]=dict(rest=float(rest.mean()),prior=float(prior.mean()),fit=float(final.mean()),
                improved_over_prior=int((final<prior).sum()),points=int(m.sum()),
                individual=dict(rest=rest.tolist(),prior=prior.tolist(),fit=final.tolist()))
        print(au,result[au]['all'],flush=True)
    overall={a:v['all'] for a,v in result.items()}
    criteria={a:v['fit']<=settings['max_fraction_of_rest_each_action']*v['rest'] for a,v in overall.items()}
    criteria['better_than_mean']=sum(v['fit']<v['prior'] for v in overall.values())>=settings['required_actions_better_than_mean']
    return dict(actions=result,criteria=criteria,passed=all(criteria.values()))


def evaluate(work,lab,write=False):
    verify_lock(lab)
    spec=protocol()
    raw,f=load(work,lab,'blind')
    require(list(raw)==spec['blind'] and not set(raw)&set(spec['train']),'Missing or reused test identity')
    with np.load(lab/'basis.npz',allow_pickle=False) as archive:
        model=dict(archive)
    fields=displaced(raw,model['template'],model['stable'])
    refs=guide_rows(model['template'])
    motion=score_motion(fields,model,spec['motion'],refs)
    targets={key:{a:{name:v[j,i].tolist() for name,i in refs.items()} for a,v in fields.items()}
             for j,key in enumerate(raw)}
    heldout=dict(protocol=PIN,targets=targets)
    items,neutral=score_neutral(work,raw,f,model['template'],spec['neutral'])
    report=dict(protocol=PIN,training=digest(lab/'lock.json'),validation=digest(lab/'blind.json'),
                ids=spec['blind'],neutral=neutral,items=items,motion=motion,
                passed=neutral['passed'] and motion['passed'])
    for name,data in [('heldout',heldout),('report',report)]:
        file=lab/(name+'.json')
        if write:
            write_json(file,data)
        require(read_json(file)==data,'V10 blind result drift')
    print('neutral',neutral,'motion',motion['criteria'],'passed',report['passed'],flush=True)
    return report
