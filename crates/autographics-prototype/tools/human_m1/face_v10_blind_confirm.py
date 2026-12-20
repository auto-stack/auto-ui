"""Independent confirmation of the exploratory kernel after the first PCA failure."""
from argparse import ArgumentParser
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from bake import WORK,write_json
from face_v10_blind import ACTIONS,charts,guide_rows,verify_lock,displaced
from face_v10_blind_data import LAB,protocol,acquire,decode,GROUPS,CENTRAL_TIP,SCALE
from face_v10_blind_explore import kernel,extend,rms
from mv_measure import read_json,digest
from verify import require

SPEC=Path(__file__).with_suffix('.at')
HASH='868be96d1e2e63d318a300b4b52c8b59ed3a177e8f040912d5306085f20c54ab'


def plan(lab):
    verify_lock(lab)
    cfg=read_json(SPEC)
    require(digest(SPEC)==HASH and digest(lab/'lock.json')==cfg['original_lock'] and
            digest(lab/'report.json')==cfg['original_report'] and
            digest(lab/'explore.json')==cfg['exploratory_json'] and
            digest(SPEC.with_name('face_v10_blind_explore.py'))==cfg['exploratory_code'],
            'Changed frozen training or candidate')
    pool={f'ast{i:03d}' for i in range(5,99)}-set(GROUPS['train']+GROUPS['test'])
    order=sorted(pool,key=lambda k:sha256(('AGE/AST/V10/1/'+k).encode('ascii')).digest())
    require(order[8:14]==cfg['test'] and order[:8]==protocol()['blind'],'Repeated validation identity')
    return cfg


def freeze(lab,write=False):
    cfg=plan(lab)
    path=lab/'confirm-lock.json'
    record=dict(manifest=HASH,implementation=digest(__file__),source=cfg['original_lock'],
                test=cfg['test'],settings=cfg['settings'],gate=cfg['gate'])
    if write:
        require(not (lab/'confirm-data').exists(),'Already seen confirmation data')
        write_json(path,record)
    require(read_json(path)==record,'Confirmation lock drift')
    return cfg


def collection(work,lab,fetch=False):
    cfg=freeze(lab)
    src=protocol()
    tail=work/'nose-unseen/public.last'
    require(digest(tail)==src['directory_sha256'],'Changed OSF archive')
    with ZipFile(tail) as z:
        rows=sorted(z.infolist(),key=lambda e:e.header_offset)
    offsets={a.filename:(a,b.header_offset) for a,b in zip(rows,rows[1:])}
    start=src['archive_bytes']-tail.stat().st_size
    folder=lab/'confirm-data'
    if fetch:
        folder.mkdir(exist_ok=True)
    def member(stem):
        subject,action=stem.split('_')
        name=f'ASTFace_Public/{subject}/Standardized Meshes/{stem}.obj'
        info,end=offsets[name]
        row=dict(name=name,lo=start+info.header_offset,hi=start+end-1,compressed=info.compress_size,
                 size=info.file_size,crc=info.CRC)
        require(500000<row['hi']-row['lo']<800000 and info.file_size<2500000,'Unexpected ZIP entry')
        file=folder/(stem+'.entry')
        if fetch and not file.exists():
            raw=acquire(row,src['source'])
            with file.open('xb') as h:
                h.write(raw)
        data=decode(file.read_bytes(),row)
        pin=dict(**row,mesh_sha256=sha256(data).hexdigest(),entry_sha256=digest(file))
        points,indices=data.split(b'\nf ',1)
        p=np.fromstring(points.replace(b'v ',b'').decode('ascii'),dtype=float,sep=' ').reshape(-1,3)
        f=np.fromstring(indices.replace(b'\nf ',b' ').decode('ascii'),dtype='<i4',sep=' ')-1
        require(p.shape==(33390,3) and np.isfinite(p).all() and
                sha256(f.tobytes()).hexdigest()==src['topology_i32_sha256'],'Unexpected topology')
        return subject,action,p*SCALE,pin
    items=[k+'_'+a for k in cfg['test'] for a in src['expressions']]
    inventory={}
    meshes={}
    with ThreadPoolExecutor(max_workers=4) as pool:
        for name,(key,au,p,pin) in zip(items,pool.map(member,items)):
            inventory[name]=pin
            meshes.setdefault(key,{})[au]=p
    for actions in meshes.values():
        center=actions['au0'][CENTRAL_TIP].copy()
        for p in actions.values():
            p-=center
    manifest=lab/'confirm-inventory.json'
    if fetch and not manifest.exists():
        write_json(manifest,inventory)
    require(read_json(manifest)==inventory,'Confirmation data changed')
    return meshes


def evaluate(work,lab,write=False):
    cfg=freeze(lab)
    meshes=collection(work,lab)
    with np.load(lab/'basis.npz',allow_pickle=False) as data:
        model=dict(data)
    mean=model['template']
    settings=protocol()['motion']
    guides,masks=charts(mean,model['stable'],guide_rows(mean),settings['guide_exclusion_mm'])
    require(int(masks['all'].sum())==13021,'Changed withheld region')
    fields=displaced(meshes,mean,model['stable'])
    stats={}
    for a in ACTIONS:
        pars=cfg['settings'][a]
        true=fields[a]
        mu=np.broadcast_to(model[a+'_mu'],true.shape)
        w=kernel(mean,guides,pars['length'],pars['ridge'])
        pred=extend(true[:,guides],guides,w,mu*pars['prior'])
        stats[a]={}
        for name,mask in masks.items():
            def error(dx):
                return rms(dx[:,mask],model['area'][mask])
            rest,prior,fit=error(true),error(true-mu),error(true-pred)
            stats[a][name]=dict(rest=float(rest.mean()),prior=float(prior.mean()),fit=float(fit.mean()),
                improved_over_prior=int((fit<prior).sum()),points=int(mask.sum()),
                individual=dict(rest=rest.tolist(),prior=prior.tolist(),fit=fit.tolist()))
        print(a,stats[a]['all'],flush=True)
    gate=cfg['gate']
    scores={a:r['all'] for a,r in stats.items()}
    checks={a:r['fit']<=gate['max_fraction_of_rest_each_action']*r['rest'] for a,r in scores.items()}
    checks['better_than_mean']=sum(r['fit']<r['prior'] for r in scores.values())>=gate['required_actions_better_than_mean']
    report=dict(protocol=digest(lab/'confirm-lock.json'),data=digest(lab/'confirm-inventory.json'),
                ids=list(meshes),actions=stats,criteria=checks,passed=all(checks.values()))
    path=lab/'confirm.json'
    if write:
        write_json(path,report)
    require(read_json(path)==report,'Confirmation results drift')
    print('confirmation',checks)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('command',choices=('freeze','fetch','evaluate'))
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    if args.command=='freeze':
        freeze(LAB,args.write)
    elif args.command=='fetch':
        collection(WORK,LAB,fetch=True)
    else:
        evaluate(WORK,LAB,args.write)
