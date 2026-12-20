"""Run the V15.4 numeric scan thresholds on two V15.5 registrations."""
from argparse import ArgumentParser

import numpy as np

from face_v6_donors import GROUPS
from face_v10 import save
from face_v12_real import actor_mesh
from face_v12_real_eval import measure
from face_v153_panels import ast, hut
from face_v154_gate import panel, MEAN_LIMIT, PERSON_LIMIT, EPS
from face_v155 import OLD_ROOT, ROOT, ACTORS, PLAN, folder
from mv_measure import digest,read_json
from verify import require

PIN='125799436131671fb84613d6d9436a8113ffeff26c8cfe9a8699f2e850466d90'


def evaluate():
    require(digest(OLD_ROOT/'gate.json')==PIN, 'Changed V15.4 panel')
    previous=read_json(OLD_ROOT/'gate.json')
    cfg=hut.plan()
    reference={}
    for name,p,f in ast.meshes():
        if '/' not in name:
            reference[name]=measure(p,f,cfg)
    for key,entry in hut.collection().items():
        p,f,_=hut.decode((hut.ROOT/'data'/entry['file']).read_bytes())
        reference[key]=measure(p,f,cfg)
    require(len(reference)==48 and not set(reference).intersection(GROUPS['train']+GROUPS['test']),
            'Roster overlap with basis')
    results={}
    for mode in ('wide','bare'):
        obs,models=dict(reference),{}
        for k in ACTORS:
            old=folder(k,'old')/(k+'.glb')
            new=folder(k,mode)/('with-lids.glb' if mode=='wide' else k+'.glb')
            require(digest(old)==PLAN[k]['bare']==previous['models'][k]['v154'],'Lost historical head')
            models[k]=dict(v154=digest(old), v155=digest(new))
            p,f=actor_mesh(old,k)
            q,g=actor_mesh(new,k)
            require(p.shape==q.shape and np.array_equal(f,g),'Changed topology')
            obs['old/'+k]=measure(p,f,cfg)
            obs['bare/'+k]=measure(q,g,cfg)
        groups={name:panel(group,obs) for name,group in previous['groups'].items()}
        delta={name+'/'+area+'/'+k:r for name,gp in groups.items()
               for area,rows in gp['errors'].items() for k,r in rows.items()}
        fails=[n for n,r in delta.items() if not r['passed']]
        require(len(delta)==60,'Incomplete scan audit')
        results[mode]=dict(groups=groups,failures=fails,regressions=[n for n,r in delta.items() if r['delta']>EPS],
            improved=[n for n,r in delta.items() if r['delta']< -EPS], passed=not fails,
            models=models,mean_limit=MEAN_LIMIT,individual_limit=PERSON_LIMIT)
    return dict(previous=PIN,protocol='48 known panels used during development. AST nominal mm and '
           'HUTUBS mm. No shared keys with the 40+8 AST basis cohort. No blind claim.',**results)


def run(write=False):
    result=evaluate()
    save(ROOT/'gate.json',result,write)
    for key in ('wide','bare'):
        g=result[key]
        print(key,len(g['improved']),len(g['regressions']),len(g['failures']),g['failures'][:4])
    return result


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    result=run(**vars(cli.parse_args()))
    raise SystemExit(0 if result['bare']['passed'] else 1)
