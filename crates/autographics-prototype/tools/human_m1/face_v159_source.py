"""Three synchronized Multiface motion windows. Local noncommercial evaluation only."""
from pathlib import Path
from argparse import ArgumentParser
from hashlib import sha256
import numpy as np
from PIL import Image

from bake import WORK
from face_v158_paired import parse_krt,vertices,CREDIT,LICENSE,URL
from mv_measure import digest,read_json
from verify import require

SPEC=Path(__file__).with_suffix('.at')
LOCK='0dce25c2e892225723978f0d87a0609963f96d8e8dcaf947a5a023bd1a11a036'
ROOT=WORK/'face-v15-9-lab/source'
CAMS=('400029','400019')
KEYS=('002643814','002914589','6674443')
EXPR='E009_Smile_Mouth_Open'
PREFIX='https://fb-baas-f32eacb9-8abb-11eb-b2b8-4857dd089e15.s3.amazonaws.com/MugsyDataRelease/v0.0/identities/'


def subjects():
    return KEYS


def entry(key):
    require(key in KEYS,'Unknown participant')
    require(sha256(SPEC.read_bytes().replace(b'\r\n',b'\n')).hexdigest()==LOCK,'Changed source manifest')
    spec=read_json(SPEC)
    require(spec['source']==URL and spec['license']==LICENSE and spec['archive_root']==PREFIX
            and spec['expression']==EXPR and tuple(spec['cameras'])==CAMS
            and tuple(spec['subjects'])==KEYS and spec['step']==3,'Archive mismatch')
    return spec['subjects'][key]


def asset(key,row):
    name=row['name']
    path=ROOT/key/name
    require(key in KEYS and Path(name).name==name and path.parent==ROOT/key
            and digest(path)==row['sha256'] and path.stat().st_size==row['bytes'],'Changed source '+name)
    return path


def neutral(key):
    return vertices(asset(key,entry(key)['neutral']).read_bytes())[0]


def check_frames(frames,index):
    require(len(frames)==16 and all(len(f)==6 and f.isdigit() for f in frames)
            and all(int(b)-int(a)==3 for a,b in zip(frames,frames[1:])), 'Motion timecode discontinuity')
    pos=index.index(frames[0])
    require(list(frames)==index[pos:pos+16],'Unlisted or skipped release frame')


def load(key,photos=False):
    rec=entry(key)
    cameras=parse_krt(asset(key,rec['krt']).read_bytes())
    frames={}
    ref,tri,ids=vertices(asset(key,rec['neutral']).read_bytes())
    index=asset(key,rec['list']).read_text(encoding='ascii').splitlines()
    require(sha256(np.asarray(tri,dtype='<i4').tobytes()).hexdigest()==read_json(SPEC)['topology']
            and rec['neutral']['member'].startswith(rec['take']+'/tracked_mesh/E001_Neutral_Eyes_Open/')
            and 'E001_Neutral_Eyes_Open '+rec['neutral']['member'][-10:-4] in index,
            'Unexpected neutral or topology')
    release=[s.split()[1] for s in index if s.startswith(EXPR+' ')]
    require(len(release)==rec['released'],'Truncated frame roster')
    check_frames(list(rec['records']),release)
    for frame,row in rec['records'].items():
        p,f,used=vertices(asset(key,row['surface']).read_bytes())
        require(np.array_equal(f,tri) and np.array_equal(used,ids)
                and row['surface']['member']==rec['take']+'/tracked_mesh/'+EXPR+'/'+frame+'.obj',
                'Unregistered surface')
        pictures={}
        require(tuple(row['photos'])==CAMS,'Unmatched camera set')
        for cam,item in row['photos'].items():
            require(cam in cameras and item['member']==rec['take']+'/images/'+EXPR+'/'+cam+'/'+frame+'.png'
                    and item['name']==frame+'-'+cam+'.png','Unmatched camera frame')
            path=ROOT/key/item['name']
            if photos:
                asset(key,item)
                with Image.open(path) as im:
                    require(im.format=='PNG' and im.size==(1334,2048),'Incorrect frame format')
                    im.verify()
            pictures[cam]=path
        frames[frame]=(p,pictures)
    return frames,tri,{c:cameras[c] for c in CAMS}


def assets(rec):
    yield from (rec['list'],rec['krt'],rec['neutral'])
    for row in rec['records'].values():
        yield row['surface']
        yield from row['photos'].values()


def acquire(key,rec):
    """Read individual missing members from the published archives only."""
    import requests
    from face_v158_paired_source import retrieve
    from face_v9_surface_review import record
    with requests.Session() as session:
        for row in assets(rec):
            require(Path(row['name']).name==row['name'] and Path(row['archive']).name==row['archive']
                    and row['member'].startswith(rec['take']+'/'),'Invalid archive member')
            path=ROOT/key/row['name']
            if not path.exists():
                data=retrieve(session,PREFIX+key+'/',row)
                record(path,data,True)
            asset(key,row)


def motion_report(p):
    from face_v6_stats import rigid
    a=p[0]
    x,y,z=(a-a[206]).T
    stable=(y< -59)&(y>-100)&(abs(x)<63)&(z<80)
    mouth=(abs(x)<50)&(y>15)&(y<70)&(z<60)
    require(stable.sum()>=20 and mouth.sum()>=100,'Insufficient neutral registration')
    points=[]
    for q in p:
        r,t=rigid(q[stable],a[stable])
        points.append(q[mouth]@r+t)
    return dict(temporal_std_mean=float(np.std(points,axis=0).mean()),
                mean_path_mm=float(np.linalg.norm(np.diff(points,axis=0),axis=2).sum(0).mean()),
                mean_end_displacement_mm=float(np.linalg.norm(points[-1]-points[0],axis=1).mean()))


def run(fetch=False,write=False):
    from face_v10 import save
    people={}
    for key in subjects():
        rec=entry(key)
        if fetch:
            acquire(key,rec)
        frames,tri,cameras=load(key,photos=True)
        axes=np.stack([cameras[c][1][2,:3] for c in CAMS])
        angle=np.rad2deg(np.arccos(np.clip(axes[0]@axes[1],-1.,1.)))
        people[key]=dict(frames=list(frames),neutral=rec['neutral']['member'],
                         files=len(list(assets(rec))),bytes=sum(i['bytes'] for i in assets(rec)),
                         angle_deg=float(angle),motion=motion_report([p for p,_ in frames.values()]))
        print(key,len(frames),people[key]['motion'],flush=True)
    report=dict(version='15.9',spec=digest(SPEC),source=URL,license=LICENSE,credit=CREDIT,
                cameras=list(CAMS),subjects=people,photos=96,poses=48,neutrals=3,
                bytes=sum(row['bytes'] for row in people.values()),
                protocol='16 consecutive released frames of E009 per subject. Release frame numbers differ '
                'by 3. No interpolated observations. Open-eye E001 neutral is a separate take. '
                'Original window search maximized temporal variation below the nearest vertex of '
                'the earliest E009 frame. For the third participant that vertex was on the chin. '
                'All subsequent motion diagnostics use fixed registered nasal vertex 206. '
                'Local non-commercial evaluation only.')
    save(ROOT/'report.json',report,write or fetch)
    return report


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--fetch',action='store_true',help='Fetch only missing published research subset members')
    cli.add_argument('--write',action='store_true',help='Record verified source report on first use')
    run(**vars(cli.parse_args()))
