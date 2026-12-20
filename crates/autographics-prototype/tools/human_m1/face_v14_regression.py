"""Known AST identities only. Reproduce both V13 panels before comparing V14."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from bake import WORK
from face_v10 import save
from face_v12_real import actor_mesh
from face_v12_real_eval import measure,compare
import face_v13_real_eval as old
from face_v14 import ACTORS,inputs
from mv_measure import digest,read_json
from verify import require


def paired(cfg,names,observed,pinned):
    """Score only the intersection of valid rays, bootstrap over people."""
    n=len(names)
    draws=np.random.default_rng(122614).integers(n,size=(10000,n))
    by_group={}
    metadata={}
    variants=['v12','v13','start','shape','v14']
    for region,prior in pinned['measures'].items():
        ids=[v+'/'+a for v in variants for a in ACTORS]
        if region in cfg['supports']:
            ids.extend([f'{key}/{p}' for key in ids[:] for p in cfg['pitch_sensitivity_deg']])
        refs=np.stack([observed[k][region] for k in names])
        models=np.stack([observed[k][region] for k in ids])
        info,items,_=compare(refs,models)
        require(info['common']==info['requested']==prior['common'],'Coverage mismatch')
        values=dict(zip(ids,items))
        for key,item in values.items():
            if key.startswith(('v12/','v13/')):
                require(np.allclose(prior['items'][key]['per_subject'],item['per_subject'],
                                    rtol=0.,atol=1.e-8),'V13 comparison drift')
        by_group[region]={k:np.array(r['per_subject']) for k,r in values.items()}
        metadata[region]=info
    result={}
    for label,fields in {**old.PAIRS,**{k:(k,) for k in by_group}}.items():
        rows=result[label]=dict(actors={},real_pair_mae=float(np.mean([metadata[f]['real_pair_mae'] for f in fields])))
        for actor in ACTORS:
            angles=rows['actors'][actor]={}
            for pitch in [0]+(cfg['pitch_sensitivity_deg'] if fields[0] in cfg['supports'] else []):
                end='/'+str(pitch) if pitch else ''
                r={v:np.mean([by_group[f][v+'/'+actor+end] for f in fields],axis=0) for v in variants}
                delta=r['v14']-r['v13']
                angles[str(pitch)]=dict(mae={v:float(a.mean()) for v,a in r.items()},
                    improved=int((delta< -1.e-8).sum()),worsened=int((delta>1.e-8).sum()),
                    per_subject=delta.tolist(),v14_minus_v13=float(delta.mean()),
                    interval=np.quantile(delta[draws].mean(1),[.025,.975]).tolist())
    return dict(metrics=result,subjects=names,coverage=metadata)


def run(write):
    root=WORK/'face-v14-lab'
    cfg=old.seal()
    observed={}
    models={}
    def add(key,p,f):
        observed[key]=measure(p,f,cfg)
        if '/' in key:
            for angle in cfg['pitch_sensitivity_deg']:
                observed[f'{key}/{angle}']=measure(p,f,cfg,angle)
    for key,p,f in old.meshes():
        if not key.startswith('v11/'):
            add(key,p,f)
    for k in ACTORS:
        prior=inputs(WORK,k)
        folder=root/'actors'/k
        files=read_json(folder/'build.json')['assets']
        for variant,mode in [('start','old'),('shape','shape'),('v14','bare')]:
            path=folder/mode/(k+'.glb')
            require(digest(path)==files[mode]['sha256'],'Actor changed')
            if k=='m1' and variant=='start':
                path=prior.parents[1]/'equal/bare/m1.glb'
            key=variant+'/'+k
            models[key]=digest(path)
            add(key,*actor_mesh(path,k))
    report=dict(models=models)
    for group,fn in [('ast12','development'),('ast13','results')]:
        raw=read_json(old.ROOT/(fn+'.json'))
        row=report[group]=paired(cfg,raw['subjects'],observed,raw)
        for k in ACTORS:
            for metric in ('front','yaw','profile','cheek','orbit','chin'):
                item=row['metrics'][metric]['actors'][k]['0']
                print(group,k,metric,[round(x,4) for x in item['mae'].values()],item['improved'])
    save(root/'regression.json',report,write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(cli.parse_args().write)
