"""Local Columbia Gaze calibration. All angles are degrees, image right and up positive."""
from argparse import ArgumentParser

import numpy as np

from face_v10 import save
from face_v1511_gaze_source import ROOT,IDENTITIES,CREDIT,SOURCE,PAPER,LOCK,run as verify_sources
from face_v1511_gaze_features import OBS,VERSION,MODEL_SHA256,observe
from mv_measure import digest,read_json
from verify import require

FIT=ROOT/'calibration.json'
REPORT=ROOT/'report.json'
HELD=tuple(k for k in IDENTITIES if int(k)%5==0)
TRAIN=tuple(k for k in IDENTITIES if k not in HELD)
MODES=('iris','geometry','profile','joint')
LAMBDAS=(.0005,.005,.02,.1,.5)


def targets():
    return [(h,v) for v in (10,0,-10) for h in (-15,-10,-5,0,5,10,15)]


def ray(pair):
    a=np.asarray(pair,float)
    require(a.shape[-1]==2 and np.isfinite(a).all() and np.max(abs(a))<90,'Invalid target angle')
    t=np.tan(np.deg2rad(a))
    d=np.concatenate((t,np.ones_like(t[...,:1])),axis=-1)
    return d/np.linalg.norm(d,axis=-1,keepdims=True)


def angular(a,b):
    p,q=ray(a),ray(b)
    return np.rad2deg(np.arctan2(np.linalg.norm(np.cross(p,q),axis=-1),np.sum(p*q,axis=-1)))


def vector(obs,mode):
    """Use only independently measured pixels and geometry; no target, ID or EXIF features."""
    eyes=obs['eyes']
    iris=np.mean([e['iris'] for e in eyes],axis=0)
    geom=np.r_[iris,np.mean([[e['top'],e['bottom'],e['gap']] for e in eyes],axis=0),
               obs['pose'],np.log(eyes[0]['width']/eyes[1]['width'])]
    profile=np.mean([e['profile'] for e in eyes],axis=0)
    result={'iris':iris,'geometry':geom,'profile':profile,'joint':np.r_[geom,profile]}[mode]
    require(np.isfinite(result).all(),'Nonfinite gaze input')
    return result


def design(rows,keys,mode,anchor):
    x,y,ids=[],[],[]
    for k in keys:
        ref=vector(rows[k][(0,0)],mode) if anchor else 0.
        for target,obs in rows[k].items():
            if anchor and target==(0,0):continue
            x.append(vector(obs,mode)-ref)
            y.append(target)
            ids.append(k)
    return np.asarray(x),np.asarray(y,float),np.asarray(ids)


def ridge(x,y,anchor,r):
    """Single-point models have a forced zero response at the neutral anchor."""
    mu=np.zeros(x.shape[1]) if anchor else np.mean(x,axis=0)
    base=np.zeros(2) if anchor else np.mean(y,axis=0)
    scale=np.maximum(1.e-5,np.std(x,axis=0))
    a=(x-mu)/scale
    w=np.linalg.solve(a.T@a+np.eye(a.shape[1])*len(a)*r,a.T@(y-base))/scale[:,None]
    return dict(w=w.tolist(),intercept=(base-mu@w).tolist(),ridge=r)


def apply(model,x):
    return x@np.array(model['w'])+np.array(model['intercept'])


def fit(rows,keys,anchor):
    require(len(keys)>=5 and not set(keys).intersection(HELD),'Independent subject in training')
    folds=[keys[j::5] for j in range(5)]
    models={}
    for mode in MODES:
        x,y,who=design(rows,keys,mode,anchor)
        errors=[]
        for r in LAMBDAS:
            values=[]
            for fold in folds:
                test=np.isin(who,fold)
                m=ridge(x[~test],y[~test],anchor,r)
                # Use the same 20 non-centre targets for both protocols.
                mask=test&(np.any(y!=0,axis=1))
                values.append(float(np.mean(angular(y[mask],apply(m,x[mask])))))
            errors.append(dict(ridge=r,folds=values,mean=float(np.mean(values))))
        best=min(errors,key=lambda m:m['mean'])
        models[mode]=dict(ridge(x,y,anchor,best['ridge']),cv=errors,score=best['mean'])
    return dict(method=min(models,key=lambda m:models[m]['score']),models=models,
                anchor=anchor,folds=folds,training=keys)


def predict(image,reference=None,method=None,calibration=None):
    """Return [horizontal, vertical] degrees. Both inputs can be paths or observations."""
    raw=read_json(FIT) if calibration is None else calibration
    cfg=raw['single' if reference is not None else 'free']
    mode=method or cfg['method']
    features=lambda x:vector(x if isinstance(x,dict) else observe(x),mode)
    x=features(image)
    if reference is not None:
        x=x-features(reference)
    return apply(cfg['models'][mode],x)


def observations(keys,manifest=None):
    rows={}
    for k in keys:
        record=read_json(OBS/(k+'.json'))
        require(record['model']==MODEL_SHA256 and record['version']==VERSION,'Unrecognized measurements')
        rows[k]={}
        for h,v in targets():
            file=f'{k}_2m_0P_{v}V_{h}H.jpg'
            row=record['rows'][file]
            if manifest is not None:
                require(manifest[file]['sha256']==row['sha256'],'Different input frame')
            if row['features'] is not None:
                rows[k][(h,v)]=row['features']
        require((0,0) in rows[k],'Unavailable single-point anchor')
    return rows


def calibration(rows,keys):
    return dict(version='15.11',source=SOURCE,credit=CREDIT,paper=PAPER,license='Non-commercial use only',
                archive=LOCK,observer=MODEL_SHA256,train=keys,held=HELD,targets=targets(),
                free=fit(rows,keys,False),single=fit(rows,keys,True))


def statistics(records,mode):
    y=np.asarray([x['target'] for x in records],float)
    z=np.asarray([x[mode] for x in records],float)
    err=angular(y,z)
    require(len(err)>0 and np.isfinite(err).all(),'Invalid target comparison')
    return dict(count=len(err),mean=float(err.mean()),median=float(np.median(err)),p90=float(np.percentile(err,90)),
                mae=np.abs(y-z).mean(axis=0).tolist(),under5=float(np.mean(err<=5.)),
                worst=float(err.max()))


def bootstrap(people):
    # Resample independent subjects, not highly correlated images.
    n=len(people)
    idx=np.random.default_rng(1511).integers(n,size=(10000,n))
    free,single=[np.asarray([actor[m]['mean'] for actor in people]) for m in ('free','single')]
    return {label:np.percentile(values[idx].mean(1),[2.5,97.5]).tolist() for label,values in
            [('free',free),('single',single),('paired_improvement',free-single)]}


def evaluate(rows,model,subset):
    methods=('forward','free','single')
    allrows=[]
    people={}
    for k in HELD:
        measurements=rows[k]
        ref=measurements[(0,0)]
        results=[]
        for pair in subset:
            if pair not in measurements:continue
            p=measurements[pair]
            results.append(dict(target=pair,forward=[0.,0.],
                    free=predict(p,calibration=model).tolist(),single=predict(p,ref,calibration=model).tolist()))
        people[k]=dict(rows=results,**{mode:statistics(results,mode) for mode in methods})
        allrows.extend(results)
    return dict(count=len(allrows),expected=len(HELD)*len(subset),subjects=people,
                bootstrap95=bootstrap(list(people.values())),
                **{mode:statistics(allrows,mode) for mode in methods})


def run(write=False):
    manifest=verify_sources()['records']
    train=observations(TRAIN,manifest)
    # Validate target sign using only the training identities.
    x,y,_=design(train,TRAIN,'iris',True)
    sign=[np.corrcoef(x[:,j],y[:,j])[0,1] for j in range(2)]
    require(min(sign)>0,'Unexpected sign in source gaze labels')
    machine=calibration(train,TRAIN)
    save(FIT,machine,write)
    # No training identities or validation tuning rows at the +/-5° columns.
    restricted={k:{hv:v for hv,v in values.items() if abs(hv[0])!=5} for k,values in train.items()}
    transfer=calibration(restricted,TRAIN)
    transfer['targets']=[p for p in targets() if abs(p[0])!=5]
    save(ROOT/'transfer.json',transfer,write)
    held=observations(HELD,manifest)
    primary=evaluate(held,machine,[p for p in targets() if p!=(0,0)])
    novel=evaluate(held,transfer,[p for p in targets() if abs(p[0])==5])
    missing={k:[pair for pair in targets() if pair not in obs] for k,obs in {**train,**held}.items()}
    report=dict(version='15.11',credit=CREDIT,paper=PAPER,source=SOURCE,license='Non-commercial use only',
        source_sha=digest(ROOT/'source.json'),model_sha=digest(FIT),transfer_sha=digest(ROOT/'transfer.json'),
        observations={k:digest(OBS/(k+'.json')) for k in IDENTITIES},n_images=len(manifest),
        missing=missing,sign_correlation=sign,train=TRAIN,held=HELD,primary=primary,novel=novel,
        protocol='Fixed frontal head pose, target grid in degrees, right and up positive. '
        'Five identity-separated development folds. Subjects divisible by five reserved for testing. '
        'Single-point uses one frontal central anchor per identity. No centre scores for any protocol. '
        'Novel test removes both 5-degree horizontal columns before tuning and training. '
        'Errors are angles between normalized [tan(H),tan(V),1] target rays. '
        'Independent-subject bootstrap 95 percent interval with 10000 draws. Nominal targets only.')
    save(REPORT,report,write)
    print('Held',primary['count'],'Unseen targets',novel['count'],'Missing',sum(map(len,missing.values())))
    for label,result in [('all',primary),('novel',novel)]:
        for k in ['forward','free','single']:print(label,k,result[k])
    return report


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--write',action='store_true')
    run(**vars(parser.parse_args()))
