"""Recheck the V15.8 visual evidence, then assemble the local review."""
from argparse import ArgumentParser
import json
from pathlib import Path

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11 import contacts
from face_v152_runtime import seal
from face_v154_review import decision
from face_v157_smile_dense import measure
from face_v158 import load,verify_geometry,PLAN
from face_v158_capture import ROOT,OLD,ACTORS,MODES,RELIGHT,REFERENCES,folder,capture,relight
from face_v158_metrics import run as metrics
from face_v158_drive import OUT,TAGS
from face_v158_paired import SPEC,source
from mv_measure import digest,read_json
from verify import require


def confirm(path,view):
    for name,item in view['frames'].items():
        require(item['png']==digest(path/(name+'.png')),'Changed AGE frame '+str(path))
    return len(view['frames'])


def transfer(k,report,field):
    data=report['actors'][k]
    patch=field['actors'][k]
    for mode in ('prior','styled','corrected'):
        p=OUT/k/mode
        receipt=patch if mode=='corrected' else data[mode]
        require(receipt['model']==digest(p/(k+'.glb')) and confirm(p/'studio',receipt['view'])==10,
                'Changed cross-rig sample')
    means={}
    for region in data['held']:
        rows=[]
        for tag in TAGS[1:]:
            a,b=[data[m]['table'][tag]['errors'][region] for m in ('prior','styled')]
            orig,end=patch['poses'][tag][region]
            require(abs(orig-b['driven'])<1.e-4,'Different correspondence')
            rows.append([a['static'],a['driven'],b['driven'],end])
        means[region]=np.mean(rows,axis=0).tolist()
    return dict(means=means,points=data['points'],held=data['held'])


def verify():
    exe=digest(seal(WORK))
    scan=read_json(ROOT/'regression.json')
    decision(scan['guard'])
    require(scan['previous']==digest(OLD/'regression.json')==PLAN['regression'],'Changed regression')
    human=read_json(ROOT/'paired/report.json')
    inputs,_,_=source(read_json(SPEC))
    require(human['spec']==digest(SPEC) and human['photos']==15 and human['detected']==12 and len(human['cases'])==5,'Incomplete real controls')
    for tag,case in human['cases'].items():
        for cam,view in case['views'].items():
            require(digest(inputs[tag][1][cam])==view['sha256'],'Changed photo')
            for mode,row in view['frames'].items():
                require(row['png']==digest(ROOT/'paired'/tag/cam/(mode+'.png')) and row['renderer']==exe,
                        'Changed tracked projection')
    motion=read_json(ROOT/'motion/report.json')
    drive=read_json(OUT/'report.json')
    patch=read_json(OUT/'field.json')
    eye=read_json(ROOT/'eye/report.json')
    require(all(r['renderer']==exe for r in (human,motion,drive,patch,eye))
            and drive['source']==human['spec'] and patch['prior']==digest(OUT/'report.json'),
            'Changed engine or transfer experiment')
    contour=read_json(ROOT/'contour.json')['actors']
    shape=read_json(ROOT/'regions.json')['actors']
    hair=read_json(ROOT/'stability/report.json')
    filtered=read_json(ROOT/'stability/filtered.json')
    scores=metrics()
    actors={}
    counts=dict(studio=0,relit=0,motion=0,eye=0,real=human['frames'],cross=drive['frames']+patch['frames'],
                jitter=hair['total'],filtered=filtered['added']+4)
    for k in ACTORS:
        contacts(WORK,k,ROOT,False)
        capture(k,('styled',)+tuple(m for m in MODES if m!='styled'),False,False)
        relight(k,False,False)
        for n in MODES:
            for name in (['capture','lighting'] if n in RELIGHT else ['capture']):
                group=read_json(folder(k,n)/(name+'.json'))
                counts['studio' if name=='capture' else 'relit']+=sum(len(r['frames']) for r in group['views'].values())
        verify_geometry(load(k,'neutral'),load(k,'bare'))
        verify_geometry(load(k,'fiber'),load(k,'styled'))
        for n in ('joint','bare','guard'):
            require(scan[n]['models'][k]['v158']==digest(folder(k,n)/(k+'.glb')),'Incomplete gate')
        for n,row in motion['actors'][k].items():
            require(digest(folder(k,n)/(k+'.glb'))==row['model'],'Changed action')
            counts['motion']+=confirm(ROOT/'motion'/k/n/'motion',row['view'])
        eyes=eye['actors'][k]
        require(eyes['skin_pass'] and eyes['sha256']==digest(folder(k,'bare')/(k+'.glb'))
                and all(eyes['visibility'][name]['pixels_ge2']==0 for name in ('blink','blink35','blink60')),
                'Eye mask drift')
        for name,entry in eyes['views'].items():
            counts['eye']+=confirm(ROOT/'eye'/k/name,entry)
        jitter={n:v['windows'] for n,v in hair['actors'][k].items()}
        jitter['filtered']=filtered['actors'][k]['filtered']['windows']
        movement=measure(k,{n:load(k,n) for n in ('old','joint','bare','guard')})
        require(movement['models']['bare']['error']<movement['models']['old']['error'] and
                all(shape[k][r]['bare']['rest']<shape[k][r]['old']['rest'] for r in ('jaw','chin'))
                and contour[k]['mean_pp']['v158']<=contour[k]['mean_pp']['v157'],'Joint objective regression')
        actors[k]=dict(yaw=REFERENCES[k]['yaw'],scores=scores[k],regions=shape[k],vectors=movement,
              contour=contour[k]['mean_pp'],geometry=eyes['geometry'],hair=jitter,
              transfer=transfer(k,drive,patch),optical=eyes['visibility'],
              bytes=(folder(k,'styled')/(k+'.glb')).stat().st_size,
              recipe=(ROOT/'actors'/k/'identity.at').stat().st_size)
    require(counts==dict(studio=432,relit=264,motion=144,eye=36,real=45,cross=60,jitter=208,filtered=108),
            'Wrong sample count '+str(counts))
    return dict(actors=actors,renderer=exe,frames=counts,real=human['overall'],
            failures={n:len(scan[n]['failures']) for n in ('bare','joint','guard')},
            status='research_only_pending_review')


def run(write=False):
    result=verify()
    save(ROOT/'review.json',result,write)
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    fields=json.dumps(result,sort_keys=True,allow_nan=False,separators=(',',':')).replace('<',r'\u003c')
    record(ROOT/'index.html',template.replace('@@DATA@@',fields).encode('utf8'),write)
    print(result['frames'],sum(result['frames'].values()),flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
