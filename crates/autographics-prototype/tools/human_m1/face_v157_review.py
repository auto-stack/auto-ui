"""Publish the side-by-side review only when the referenced AGE shots and controls match."""
from argparse import ArgumentParser
import json
from pathlib import Path

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11 import contacts as old_contacts
from face_v152_runtime import seal
from face_v154_review import decision
from face_v157 import ROOT,OLD,ACTORS,MODES,EXTRA,REFERENCES,PLAN,capture,relight,folder
from face_v157_delivery import contacts,verify_change,load
from face_v157_eye import CONFIG
from face_v157_lights import fit
from face_v157_metrics import run as metrics
from face_v157_smile_dense import measure
from mv_measure import digest,read_json
from verify import require


def verify():
    exe=digest(seal(WORK))
    scan=read_json(ROOT/'regression.json')
    require(scan['previous']==digest(OLD/'gate.json')==PLAN['gate'],'Wrong control')
    decision(scan['guard'])
    shape=read_json(ROOT/'regions.json')['actors']
    contour=read_json(ROOT/'contour.json')['actors']
    eyes=read_json(ROOT/'eye/report.json')
    paired=read_json(ROOT/'paired/report.json')
    require(eyes['renderer']==paired['renderer']==exe and eyes['config']==digest(CONFIG),'Different inputs')
    for view in paired['views']:
        for name,stage in view['stages'].items():
            path=ROOT/'paired'/view['pose']/name/(view['key']+'.png')
            require(digest(path)==stage['frame_sha256'] and stage['renderer_sha256']==exe,'Changed light study')
    require(len(paired['views'])==6 and all(not set(c['fit']).intersection(c['test'])
        for c in paired['fits'].values()),'Invalid calibration split')
    scores=metrics()
    actors={}
    counts=dict(fixed=0,relit=0,motion=0,probes=0,eye=eyes['frame_count'],
                paired=paired['frames'],calibration=paired['calibration_frames'])
    for k in ACTORS:
        base=ROOT/'actors'/k
        fit(k,False,False)
        counts['probes']+=len(read_json(ROOT/'illumination'/k/'lights.at')['frames'])
        capture(k,MODES,False,False)
        relight(k,False,False)
        contacts(k,False)
        old_contacts(WORK,k,ROOT,False)
        for n in MODES:
            views=read_json(folder(k,n)/'capture.json')['views']
            counts['fixed']+=sum(len(r['frames']) for r in views.values())
        for n in ('bare','styled'):
            counts['relit']+=sum(len(r['frames']) for r in read_json(folder(k,n)/'lighting.json')['views'].values())
        for n in EXTRA:
            path=folder(k,n)
            log=read_json(path/'capture.json')
            require(log['model']==digest(path/(k+'.glb')) and log['renderer']==exe,'Missing final model')
            peer={'hero':'styled','dense':'bare'}.get(n)
            if peer:
                verify_change(load(k,peer),load(k,n))
            for light,view in log['views'].items():
                for tag,shot in view['frames'].items():
                    require(digest(path/light/(tag+'.png'))==shot['png'],'Changed frame')
                    if peer and tag!='smile':
                        require(digest(folder(k,peer)/light/(tag+'.png'))==shot['png'],'Neutral changed')
                    counts['motion']+=1
        for n in ('bare','guard','bounded'):
            require(scan[n]['models'][k]['v157']==digest(folder(k,n)/(k+'.glb')),'Scan input drift')
        eye=eyes['actors'][k]
        require(eye['sha256']==digest(folder(k,'bare')/(k+'.glb')) and eye['skin_pass'] and
                all(not eye['visibility'][n]['pixels_ge2'] for n in ('blink','blink35','blink60')),
                'Eye regression')
        for name,entry in eye['views'].items():
            for tag,shot in entry['frames'].items():
                require(digest(ROOT/'eye'/k/name/(tag+'.png'))==shot['png'],'Eye probe drift')
        vectors=measure(k,{n:load(k,n) for n in ('old','jaw','bare','dense','guard')})
        require(vectors==read_json(base/'vectors.json'),'Changed material correspondence')
        for n in ('dense','guard'):
            require(vectors['models'][n]['error']<vectors['models']['old']['error']
                    and shape[k]['corner'][n]['motion']<shape[k]['corner']['old']['motion'],
                    'Smile lost geometry or movement')
        require(shape[k]['chin']['dense']['rest']<shape[k]['chin']['old']['rest'],'Chin transfer failed')
        recipe=read_json(base/'dense.at')
        full=read_json(base/'hero/model.json')
        stats=full['stats']
        require(all(recipe[n]==stats[key]['controls'] for n,key in [('jaw','shape'),('smile','smile'),
                ('fixation','eyes'),('optics','optics')]),'Recipe mismatch')
        actors[k]=dict(yaw=REFERENCES[k]['yaw'],scores=scores[k],regions=shape[k],vectors=vectors,
              contour=contour[k]['mean_pp'],eye={n:eye[n] for n in ('before','after','visibility','peak')},
              recipe_bytes=(base/'dense.at').stat().st_size,glb_bytes=full['bytes'])
    require(counts==dict(fixed=432,relit=88,motion=60,probes=10,eye=36,paired=18,calibration=36),
            'Capture inventory drift '+str(counts))
    return dict(actors=actors,counts=counts,renderer=exe,paired=paired['overall']['means'],
            failures={n:len(scan[n]['failures']) for n in ('bare','bounded','guard')},
            status='local_character_study_pending_review')


def run(write=False):
    summary=verify()
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    save(ROOT/'review.json',summary,write)
    body=json.dumps(summary,allow_nan=False,sort_keys=True,separators=(',',':')).replace('<',r'\u003c')
    record(ROOT/'index.html',template.replace('@@DATA@@',body).encode('utf8'),write)
    print(summary['counts'],summary['status'])


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
