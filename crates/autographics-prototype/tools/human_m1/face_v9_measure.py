"""Independent depth tiles, reprojections and view agreement for the two fixed fits."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np

from bake import WORK,write_json
from face_v8_calibration import (BOXES, RIGS, source, observe, compare, summary,
                                 regions, check_inputs, raster)
from face_v9_inputs import ACTORS, split
from face_v9_field import CONFIG,partition,usable
from face_v9_model import bake
from mv_measure import read_json,digest
from verify import require


def depth_scores(grids,split_mask):
    valid=np.logical_and.reduce([np.isfinite(a[:,:,2]) for a in grids.values()])
    masks=regions(grids['scan'])
    masks['total']=np.logical_or.reduce(list(masks.values()))
    def score(mask):
        chosen=mask&valid
        require(mask.sum() and chosen.sum()>=.98*mask.sum(),'Insufficient shared area')
        return dict(requested=int(mask.sum()),shared=int(chosen.sum()),
                    **{k:summary(abs(g[chosen,2]-grids['scan'][chosen,2]))
                       for k,g in grids.items() if k!='scan'})
    return {k:dict(holdout=score(m&split_mask),all=score(m),remaining=score(m&~split_mask))
            for k,m in masks.items()}


def aggregate(cases):
    rows={}
    for k in [*BOXES,'total']:
        group={}
        for metric in ('holdout','all','remaining'):
            src=[d['depth'][k][metric] for d in cases.values()]
            group[metric]=dict(shared=sum(m['shared'] for m in src),requested=sum(m['requested'] for m in src),
                    **{v:float(np.mean([m[v]['mean'] for m in src])) for v in ('v8','v9')})
        rows[k]=group
    views={}
    for group in ('all','qualified'):
        samples=[d['cameras'][cam] for d in cases.values() for cam,status in d['test'].items()
                 if group=='all' or status['camera_status']=='ok']
        def average(measure,v,stat):
            return float(np.mean([s[k][measure][v][stat] for s in samples for k in BOXES]))
        views[group]=dict(cameras=len(samples),
            mean_gap_px={k:average('projected_gap_px',k,'mean') for k in ('v8','v9')},
            zncc={k:average('zncc',k,'median') for k in ('scan','v8','v9')})
    return dict(depth=rows,projection=views)


def evaluate(work):
    prior=work/'face-v8-review'
    lab=work/'face-v9-lab'
    c=read_json(CONFIG)
    check_inputs(work/'nose-calibration')
    cases={}
    for pose,actor in ACTORS.items():
        directory=lab/'fit'/pose
        file=directory/(actor+'.glb')
        rec=read_json(directory/'identity.at')
        folder,rig,audit,p,f=source(work/'nose-calibration',pose)
        reg=lab/'registered'/pose
        require(digest(reg/'scan.npy')==rec['grid_sha256'] and
                digest(reg/'anchors.json')==rec['anchors_sha256'] and
                set(read_json(reg/'anchors.json')['training'])==set(split(rig)),'Unregistered inputs')
        blob,arrays,stats=bake((prior/'after'/file.name).read_bytes(),rec)
        require(blob==file.read_bytes(),'Inconsistent V9 replay')
        with np.load(directory/'face.npz',allow_pickle=False) as cache:
            require(all(np.array_equal(cache[k],a) for k,a in arrays.items()),'Mismatched camera data')
        scan=raster(p,f,100)
        require(np.array_equal(scan,np.load(reg/'scan.npy',allow_pickle=False),equal_nan=True),
                'Different LOD0 reference')
        keep=usable(arrays['v8'],arrays['faces'])
        grids=dict(scan=scan,**{k:raster(arrays[k],keep,100) for k in ('v8','v9')})
        split_mask=partition(scan[:,:,0],scan[:,:,1],c['scan_split'])
        depth=depth_scores(grids,split_mask)
        views,test=observe(folder,rig,audit,p,scan)
        measures=compare(grids,rig,views)
        require(set(test)==set(rig['test_cameras']),'Camera coverage')
        stage=read_json(directory/'frames/report.json')
        contact=read_json(directory/'contacts.json')
        require(contact['sha256']==digest(file) and stage['passed'],'Stale captures or contact')
        cases[pose]=dict(actor=actor,train=split(rig),test=test,depth=depth,metrics=stats,
            cameras=measures['cameras'],anchor=RIGS[pose][1],glb_sha256=digest(file),
            recipe_sha256=digest(directory/'identity.at'),recipe_bytes=(directory/'identity.at').stat().st_size,
            source_sha256=rec['base_sha256'],contacts_sha256=digest(directory/'contacts.json'),
            stage_sha256=digest(directory/'frames/report.json'),
            frames={s['name']:digest(directory/'frames'/s['file']) for s in stage['shots']})
        print(pose,'depth',depth['total']['holdout'],flush=True)
    return dict(version=9,config_sha256=digest(CONFIG),cases=cases,summary=aggregate(cases))


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    result=evaluate(args.work.resolve())
    path=args.work/'face-v9-lab'/'measures.json'
    if args.write:
        write_json(path,result)
    require(read_json(path)==result,'V9 measurement drift')
    print(result['summary']['projection'])
