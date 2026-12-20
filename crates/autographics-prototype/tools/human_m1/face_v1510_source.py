"""Multiface speech, gaze and smile clips. Local noncommercial research only."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np
from PIL import Image

from bake import WORK
from face_v158_paired import CREDIT,LICENSE,URL,parse_krt,vertices
from face_v159_source import PREFIX,assets,check_frames
from face_v10 import save
from mv_measure import digest,read_json
from verify import require

ROOT=WORK/'face-v15-10-lab/source'
SPEC=Path(__file__).with_suffix('.at')
LOCK='d21f2914b6b5d681748ac033d9797088255ebfa4c7bcb6a1507fc24fa86facc8'
CAMS=('400029','400019','400002')
KEYS=('speech_a','speech_b','gaze_a','gaze_b','smile_c')
SPEECH='SEN_how_do_oysters_make_pearls'
GAZE='E023_Hide_Lips_Look_Up'
SMILE='E010_Smile_Stretched'
GROUPS={'speech_a':('002643814',SPEECH),'speech_b':('002914589',SPEECH),
        'gaze_a':('002643814',GAZE),'gaze_b':('002914589',GAZE),'smile_c':('6674443',SMILE)}


def subjects():
    return KEYS


def entry(key):
    require(key in KEYS,'Unknown capture clip')
    require(sha256(SPEC.read_bytes().replace(b'\r\n',b'\n')).hexdigest()==LOCK,'Changed source manifest')
    s=read_json(SPEC)
    require(s['version']=='15.10' and s['license']==LICENSE and s['source']==URL and s['archive_root']==PREFIX
            and tuple(s['subjects'])==KEYS and tuple(s['cameras'])==CAMS and s['step']==3,'Archive mismatch')
    row=s['subjects'][key]
    require(tuple(row['cameras'])==CAMS and GROUPS[key]==(row['subject'],row['action'])
            and row['take'].endswith('--'+row['subject']+'--GHS'),'Inconsistent participant')
    return row


def asset(key,item,check=True):
    name=item['name']
    require(key in KEYS and Path(name).name==name,'Unsafe member')
    path=ROOT/key/name
    if check:
        require(path.stat().st_size==item['bytes'] and digest(path)==item['sha256'],'Changed source '+name)
    return path


def neutral(key):
    return vertices(asset(key,entry(key)['neutral']).read_bytes())[0]


def load(key,photos=False):
    rec=entry(key)
    action=rec['action']
    cams=parse_krt(asset(key,rec['krt']).read_bytes())
    index=asset(key,rec['list']).read_text(encoding='ascii').splitlines()
    release=[s.split()[1] for s in index if s.startswith(action+' ')]
    tags=list(rec['records'])
    check_frames(tags,release)
    require(len(release)==rec['released'] and release.index(tags[0])==rec['offset'],'Incorrect frame roster')
    root=rec['take']+'/'
    require(rec['krt']['member']==root+'KRT' and rec['list']['member']==root+'frame_list.txt'
            and rec['krt']['archive']==rec['list']['archive']=='metadata.tar','Invalid camera metadata')
    ref=rec['neutral']
    _,tri,ids=vertices(asset(key,ref).read_bytes())
    require(sha256(np.asarray(tri,dtype='<i4').tobytes()).hexdigest()==read_json(SPEC)['topology']
            and ref['member'].startswith(root+'tracked_mesh/E001_Neutral_Eyes_Open/')
            and 'E001_Neutral_Eyes_Open '+ref['member'][-10:-4] in index,'Unexpected neutral surface')
    frames={}
    for tag,row in rec['records'].items():
        model=row['surface']
        p,f,used=vertices(asset(key,model).read_bytes())
        require(np.array_equal(f,tri) and np.array_equal(used,ids)
                and model['member']==root+'tracked_mesh/'+action+'/'+tag+'.obj'
                and model['archive']=='tracked_mesh--'+action+'.tar','Mismatched mesh')
        pictures={}
        require(tuple(row['photos'])==CAMS,'Missing viewpoint')
        for cam,item in row['photos'].items():
            require(cam in cams and item['name']==tag+'-'+cam+'.png'
                    and item['member']==root+'images/'+action+'/'+cam+'/'+tag+'.png'
                    and item['archive']=='images--'+action+'.tar','Unmatched image')
            path=asset(key,item,photos)
            if photos:
                with Image.open(path) as image:
                    require(image.format=='PNG' and image.size==(1334,2048),'Unexpected photo format')
                    image.verify()
            pictures[cam]=path
        frames[tag]=(p,pictures)
    return frames,tri,{c:cams[c] for c in CAMS}


def acquire(key):
    """Verify every member individually and fetch only missing members by byte range."""
    import requests
    from face_v158_paired_source import retrieve
    from face_v9_surface_review import record
    from requests.adapters import HTTPAdapter
    from urllib3.util.retry import Retry
    rec=entry(key)
    with requests.Session() as session:
        session.mount('https://',HTTPAdapter(max_retries=Retry(total=3,backoff_factor=1,
                      status_forcelist=(429,500,502,503,504),allowed_methods=('GET',))))
        for item in assets(rec):
            target=asset(key,item,False)
            if not target.exists():
                require(item['member'].startswith(rec['take']+'/')
                        and Path(item['archive']).name==item['archive'],'Unexpected archive')
                raw=retrieve(session,PREFIX+rec['subject']+'/',item)
                record(target,raw,True)
            asset(key,item)


def check_clip(frames,cams):
    """Reject coincident cameras, frozen geometry and duplicate images inside a clip."""
    axes=np.stack([cams[c][1][2,:3] for c in CAMS])
    deg=np.degrees(np.arccos(np.clip(axes@axes.T,-1.,1.)))
    require(deg[0,1]>10 and deg[0,2]>25 and deg[1,2]>25,'Insufficient baseline')
    require(len(frames)==16,'Incorrect time span')
    p=np.stack([points for points,_ in frames.values()])
    require(np.isfinite(p).all() and (np.std(p,axis=0).mean()>.01),'No tracked motion')
    return deg[0].round(4).tolist()


def run(fetch=False,write=False):
    people={}
    seen=set()
    size=0
    for key in subjects():
        if fetch:
            acquire(key)
        frames,_,cams=load(key,photos=True)
        rec=entry(key)
        checked=check_clip(frames,cams)
        unique={img['sha256'] for row in rec['records'].values() for img in row['photos'].values()}
        require(len(unique)==len(CAMS)*len(frames) and not seen.intersection(unique),'Repeated picture')
        seen.update(unique)
        clipsize=sum(x['bytes'] for x in assets(rec))
        size+=clipsize
        people[key]=dict(subject=rec['subject'],action=rec['action'],frames=list(frames),offset=rec['offset'],
                         released=rec['released'],neutral=rec['neutral']['member'],angles_deg=checked,
                         photos=len(unique),files=len(list(assets(rec))),bytes=clipsize)
        print(key,rec['subject'],list(frames)[0],list(frames)[-1],len(unique),flush=True)
    report=dict(version='15.10',spec=digest(SPEC),credit=CREDIT,license=LICENSE,source=URL,
                cameras=list(CAMS),subjects=people,identities=len({v['subject'] for v in people.values()}),
                poses=sum(len(x['frames']) for x in people.values()),photos=len(seen),bytes=size,
                protocol='Consecutive entries in each original release roster. Source frame stride 3. '
                'No synthesized observations or assumptions about timing. Separate E001 registration. '
                'Purposive selection from tracked motion and visual inspection of frontal frames. '
                'CC BY-NC 4.0 research subset, excluded from runtime assets.')
    save(ROOT/'report.json',report,write or fetch)
    return report


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--fetch',action='store_true',help='Read only missing CC BY-NC 4.0 research members')
    parser.add_argument('--write',action='store_true',help='Save the verified local manifest')
    run(**vars(parser.parse_args()))
