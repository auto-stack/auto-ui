"""Masked-region prediction on the 40 development donors only.

Compare median, mean, isotropic scaling and 10 correlated modes. Retrain
each fold from scratch, without the eight scored identities or their masks.
"""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from bake import WORK
from face_v10 import save
from face_v6_donors import load_group,GROUPS
from face_v13_shape import factors,infer,YS,AZ,chart,RANK,train
from verify import require


def prediction(model,charts,obs,region):
    mask=model['valid']
    seen=obs.copy()
    seen[region]=np.nan
    _,_,coef=infer(model,seen,1.25,1.)
    use=np.isfinite(seen[mask])
    target=obs[mask]
    scoring=region[mask]&np.isfinite(target)
    require(scoring.sum()>.75*region.sum(),'Sparse prediction test')
    average=model['mean']
    s=average[use]
    ratio=np.dot(seen[mask][use],s)/np.dot(s,s)
    guesses=dict(mean=average,median=np.nanmedian(charts[:,mask],axis=0),
                 scaled=average*ratio,conditional=average+coef@model['modes'])
    return dict(points=int(scoring.sum()),**{n:float(abs((a-target)[scoring]).mean())
                                            for n,a in guesses.items()})


def run(work,write):
    donors=load_group(work/'face-v6-donors','train')
    require(tuple(donors)==GROUPS['train'] and len(donors)==40,'Unexpected donors')
    values=np.stack([chart(p,f) for p,f,_ in donors.values()])
    y,x=np.broadcast_arrays(YS[:,None],AZ)
    windows=dict(cheek=(x>=34)&(x<=61)&(y>=-22)&(y<=9),
                 jaw=(x>=32)&(x<=57)&(y>=-47)&(y<=-24),
                 orbit=(x>=25)&(x<=51)&(y>=16)&(y<=38))
    results={r:[] for r in windows}
    for fold in range(5):
        test=np.arange(len(values))%5==fold
        source=values[~test]
        model=factors(source)
        for i in np.flatnonzero(test):
            for name,window in windows.items():
                row=prediction(model,source,values[i],window)
                results[name].append(dict(fold=fold,identity=tuple(donors)[i],**row))
    summary={}
    for region,rows in results.items():
        require(len({a['identity'] for a in rows})==40,'Bad fold split')
        item={key:float(np.mean([r[key] for r in rows])) for key in ('mean','median','scaled','conditional')}
        item['better_than_mean']=sum(a['conditional']<a['mean'] for a in rows)
        print(region,item,flush=True)
        summary[region]=item
    model=train(work)
    save(work/'face-v13-lab/basis.json',
         dict(rank=RANK,training=model['source'],explained=model['explained'],summary=summary,rows=results),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    run(args.work.resolve(),args.write)
