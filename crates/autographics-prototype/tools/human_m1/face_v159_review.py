"""Recheck the V15.9 visual evidence, then assemble the local review."""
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
from face_v159 import load,verify_geometry,PLAN
from face_v159_capture import ROOT,OLD,ACTORS,MODES,RELIGHT,REFERENCES,folder,capture,relight
from face_v159_metrics import run as metrics
from face_v159_source import subjects,SPEC
from face_v159_basis import SETUP
from mv_measure import digest,read_json
from verify import require


def confirm(path,view):
    for name,item in view['frames'].items():
        require(item['png']==digest(path/(name+'.png')),'Changed AGE frame '+str(path))
    return len(view['frames'])


def sequence(exe):
    root=ROOT/'sequences'
    raw=read_json(root/'report.json')
    require(raw['renderer']==exe and raw['inputs']==digest(SPEC) and raw['cfg']==SETUP and
            sorted(raw['actors'])==sorted(subjects()),'Different inputs')
    count=0
    clips={}
    for key,actor in raw['actors'].items():
        tags=actor['tags']
        require(len(tags)==16 and len(actor['cameras'])==2 and set(actor['training'])==set(subjects())-{key},
                'Training overlap or incomplete track')
        photos={}
        for name,cam in actor['cameras'].items():
            for tag,row in zip(tags,cam['photographs'],strict=True):
                require(tag==row['time'] and digest(ROOT/row['path'])==row['sha256'],'Changed photo')
            photos[name]=cam['summary']
            for mode in ('prior','joint','measured'):
                base=root/key/name/mode
                block=cam['views'][mode]
                require(block['model']==digest(base/'face.glb'),'Changed reconstruction')
                count+=confirm(base/'studio',block['view'])
                require(len({r['png'] for r in block['view']['frames'].values()})==16,'Looped endpoint')
        clips[key]=dict(tags=tags,photos=photos,points=actor['held'],stats={
                m:{n:i for n,i in rows['face'].items() if n!='per_frame'} for m,rows in actor['stats'].items()},
                principal=actor['cameras'][actor['primary']]['principal'],
                paths=[r['path'] for r in actor['cameras'][actor['primary']]['photographs']])
    require(count==raw['frames']==288 and raw['photos']==96,'Lost camera or frame')
    return clips,count


def transfer(k,real,tracks,exe):
    clips={}
    for key,seq in real.items():
        path=ROOT/'transfer'/key/k
        results={}
        for name in ('prior','joint'):
            p=path/name
            src=read_json(p/'model.json')
            log=read_json(p/'capture.json')
            require(src['model']==digest(p/(k+'.glb'))==log['model'] and src['input']==digest(SPEC)
                   and digest(p/'curves.npz')==src['curves'] and log['renderer']==exe
                   and src['frames']==seq['tags'] and src['basis']==SETUP,'Incorrect transfer')
            require(confirm(p/'studio',log['view'])==16 and
                   len({r['png'] for r in log['view']['frames'].values()})==16,'Lost cross-rig frame')
            hair=ROOT/'playback'/key/k/name
            receipt=read_json(hair/'capture.json')
            require(receipt['model']==digest(hair/(k+'.glb')) and receipt['input']==src['model'] and
                   receipt['head_channels_identical'] and receipt['renderer']==exe and
                   receipt['channels']==13+src['stats']['rank'] and
                   receipt['view']['world']==log['view']['world'] and
                   confirm(hair/'studio',receipt['view'])==16 and
                   len({r['png'] for r in receipt['view']['frames'].values()})==16,'Changed styled transfer')
            src['styled_bytes']=receipt['size']
            if name=='joint':
                tr=tracks['clips'][key][k]
                require(tr['passed'] and tr['sha256']==src['model'] and tr['curves']==src['curves'],
                        'Unvalidated transfer')
            results[name]=src
        a,b=results['prior'],results['joint']
        require(a['held']==b['held'] and a['controls']==b['controls'],'Changed correspondence')
        rows={region:[r['scores'][step][region]['mae'] for r,step in
                [(a,'compressed'),(b,'macro'),(b,'compressed')]] for region in b['held']}
        clips[key]=dict(rows=rows,stats=b['stats'],held=b['held'],controls=b['controls'],
                 curve_bytes=b['curve_bytes'],size=b['size'],styled_bytes=b['styled_bytes'],lip=tr['min_lip_mm'],lid=tr['min_lid_mm'])
    return clips


def verify():
    exe=digest(seal(WORK))
    scan=read_json(ROOT/'regression.json')
    decision(scan['bare'])
    require(scan['previous']==digest(OLD/'regression.json')==PLAN['regression'],'Changed regression')
    real,total=sequence(exe)
    optical=read_json(ROOT/'aperture.json')
    require(optical['source']==digest(ROOT/'sequences/report.json') and optical['renderer']==exe,
            'Different image measurements')
    for k in ACTORS:
        for key,case in optical['actors'][k].items():
            require(case['valid']==16 and case['intervals']==15,'Missing motion observations')
            for i,row in enumerate(case['rows']):
                require(real[key]['tags'][i]==row['time'] and
                        digest(ROOT/real[key]['paths'][i])==row['real']['sha'],'Different subject image')
                for mode in ('prior','joint'):
                    pic=ROOT/'playback'/key/k/mode/'studio'/('p'+row['time']+'.png')
                    require(digest(pic)==row[mode]['sha'],'Changed frame')
    tracks=read_json(ROOT/'track.json')
    require(tracks['passed'] and tracks['samples']==186,'Missing track contact checks')
    motion=read_json(ROOT/'motion/report.json')
    eye=read_json(ROOT/'eye/report.json')
    require(all(r['renderer']==exe for r in (motion,eye)),'Changed renderer')
    contour=read_json(ROOT/'contour.json')['actors']
    shape=read_json(ROOT/'regions.json')['actors']
    hair=read_json(ROOT/'stability/report.json')
    scores=metrics()
    actors={}
    counts=dict(studio=0,relit=0,motion=0,eye=0,real=total,cross=0,styled_motion=0,jitter=hair['total'])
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
        for n in ('bare',):
            require(scan[n]['models'][k]['v159']==digest(folder(k,n)/(k+'.glb')),'Incomplete gate')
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
        require(contour[k]['mean_pp']['v159']==contour[k]['mean_pp']['v158'],'Changed neutral silhouette')
        clips=transfer(k,real,tracks,exe)
        counts['cross']+=sum(2*len(r['tags']) for r in real.values())
        counts['styled_motion']=counts['cross']
        actors[k]=dict(aperture={s:optical['actors'][k][s]['stats'] for s in real},
              yaw=REFERENCES[k]['yaw'],scores=scores[k],regions=shape[k],
              contour=contour[k]['mean_pp'],geometry=eyes['geometry'],hair=jitter,
              transfer=clips,optical=eyes['visibility'],
              bytes=(folder(k,'styled')/(k+'.glb')).stat().st_size,
              recipe=(ROOT/'actors'/k/'identity.at').stat().st_size)
    require(counts==dict(studio=336,relit=264,motion=144,eye=36,real=288,cross=192,styled_motion=192,jitter=208),
            'Wrong sample count '+str(counts))
    return dict(actors=actors,renderer=exe,frames=counts,real=real,track=digest(ROOT/'track.json'),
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
