"""Exploratory local interpolation after inspecting V10. Never replaces the sealed evaluation."""
from argparse import ArgumentParser
import numpy as np
from scipy.spatial.distance import cdist

from bake import WORK,write_json
from face_v10_blind import verify_lock,guide_rows,charts,displaced,ACTIONS
from face_v10_blind_data import protocol,LAB,load
from mv_measure import read_json,digest
from verify import require


def kernel(mean,ids,length,ridge):
    """Isotropic Matérn 3/2 covariance to interpolate soft guide residuals."""
    d=cdist(mean,mean[ids])*(np.sqrt(3.)/length)
    k=(1.+d)*np.exp(-d)
    return np.linalg.solve(k[ids]+ridge*np.eye(len(ids)),k.T).T


def extend(field,guides,matrix,prior):
    observed=field-prior[:,guides]
    return prior+np.einsum('vp,npc->nvc',matrix,observed,optimize=False)


def rms(residual,area):
    return np.sqrt(np.average((residual**2).sum(2),axis=1,weights=area))


def choose(train,mean,valid,weights,guides):
    # Hold out every training actor in turn when computing the motion mean.
    # All candidates use the identical, already frozen neutral reference chart.
    others=(train.sum(0)-train)/(len(train)-1)
    candidates=[]
    for length in [9.,17.,26.,40.]:
        for ridge in [.03,.3]:
            w=kernel(mean,guides,length,ridge)[valid]
            for prior in [0.,.5,1.]:
                base=others[:,valid]*prior
                delta=train[:,guides]-others[:,guides]*prior
                predicted=base+np.einsum('vp,npc->nvc',w,delta,optimize=False)
                loss=float(rms(train[:,valid]-predicted,weights[valid]).mean())
                candidates.append(dict(length=length,ridge=ridge,prior=prior,cv=loss))
    return min(candidates,key=lambda d:d['cv'])


def run(work,lab,write=False):
    verify_lock(lab)
    evidence=read_json(lab/'report.json')
    with np.load(lab/'basis.npz',allow_pickle=False) as data:
        model=dict(data)
    mean,stable=model['template'],model['stable']
    guides,masks=charts(mean,stable,guide_rows(mean),protocol()['motion']['guide_exclusion_mm'])
    train=displaced(load(work,lab,'train')[0],mean,stable)
    selection={k:choose(train[k],mean,masks['all'],model['area'],guides) for k in ACTIONS}
    targets=displaced(load(work,lab,'blind')[0],mean,stable)
    tests={}
    for action,row in selection.items():
        w=kernel(mean,guides,row['length'],row['ridge'])
        obs=targets[action][:,guides]
        prior=np.broadcast_to(model[action+'_mu']*row['prior'],targets[action].shape)
        p=extend(obs,guides,w,prior)
        tests[action]={}
        for name,mask in masks.items():
            individual=rms((targets[action]-p)[:,mask],model['area'][mask])
            old=evidence['motion']['actions'][action][name]['individual']['fit']
            tests[action][name]=dict(rms=float(individual.mean()),individual=individual.tolist(),
                                     improved_over_pca=int((individual<np.array(old)).sum()))
        print(action,row,tests[action]['all'],flush=True)
    data=dict(exploratory=True,original=digest(lab/'report.json'),settings=selection,tests=tests,
        note='Same validation identities already observed. This result has no acceptance status.')
    path=lab/'explore.json'
    if write:
        write_json(path,data)
    require(read_json(path)==data,'Exploratory result drift')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    run(WORK,LAB,args.write)
