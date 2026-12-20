"""Run the V15.4 numeric scan thresholds on two V15.8 registrations."""
from argparse import ArgumentParser

import numpy as np

from face_v6_donors import GROUPS
from face_v10 import save
from face_v12_real import actor_mesh
from face_v12_real_eval import measure
from face_v153_panels import ast, hut
from face_v154_gate import panel, MEAN_LIMIT, PERSON_LIMIT, EPS
from face_v158 import OLD as OLD_ROOT, ROOT, ACTORS, PLAN, folder
from mv_measure import digest,read_json
from verify import require

PIN=PLAN['regression']


def evaluate():
    require(digest(OLD_ROOT/'regression.json')==PIN, 'Changed V15.7 panel')
    old_panels=read_json(OLD_ROOT/'regression.json')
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
    for mode in ('bare','joint','guard'):
        previous=old_panels['guard' if mode=='guard' else 'bare']
        obs,models=dict(reference),{}
        for k in ACTORS:
            source='guard' if mode=='guard' else 'dense'
            old=OLD_ROOT/'actors'/k/source/(k+'.glb')
            new=folder(k,mode)/(k+'.glb')
            require(digest(old)==PLAN[k][source],'Lost historical head')
            models[k]=dict(v157=digest(old),v158=digest(new))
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
    save(ROOT/'regression.json',result,write)
    for key in ('bare','joint','guard'):
        g=result[key]
        print(key,len(g['improved']),len(g['regressions']),len(g['failures']),g['failures'][:4])
    return result


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    result=run(**vars(cli.parse_args()))
    raise SystemExit(0 if result['guard']['passed'] else 1)
