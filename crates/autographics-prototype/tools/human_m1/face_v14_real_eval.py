"""Locked HUTUBS morphology panel. No scanning of the new samples before candidate sealing."""
from argparse import ArgumentParser
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from io import BytesIO
from pathlib import Path
import re
from time import sleep
from urllib.request import urlopen

import numpy as np

from bake import WORK
from face_v6_scan import HUTUBS, SOURCE, _density
from face_v8_calibration import raster
from face_v9_surface_review import record
from face_v10 import save
from face_v12_real import actor_mesh
import face_v12_real_eval as old
from mv_measure import digest, read_json
from verify import require

HERE = Path(__file__).parent
ROOT = WORK / 'face-v14-lab/real'
ENGINE = WORK / 'face-v13-lab/runtime/age-asset.exe'
SPEC = HERE / 'face_v14_real.at'
PIN = 'badc92878e1dd2a91d284f1144fbd78f9d3adfe2f0c0a7ba4de89b0872c12ecd'
ACTORS = old.ACTORS
VERSIONS = ('v12', 'v13', 'v14')
KEYS = tuple(v + '/' + a for v in VERSIONS for a in ACTORS)
PAIRS = dict(front=('front_neg', 'front_pos'), yaw=('plus45', 'minus45'))
OLD_LOCK = WORK / 'face-v13-lab/real/actors.json'


def plan():
    require(sha256(SPEC.read_bytes().replace(b'\r\n', b'\n')).hexdigest() == PIN, 'Changed protocol')
    spec = read_json(SPEC)
    numbers = spec['test']
    require(len(set(numbers)) == 16 and sorted(numbers) == numbers and
            not set(numbers) & {1, 88, 96, *HUTUBS} and SOURCE == spec['source'], 'Duplicate or old subject')
    cfg = old.plan()
    return {**{k: cfg[k] for k in ('rows', 'depth_cutoff', 'supports', 'regions_absx_y_inclusive',
                                    'pitch_sensitivity_deg')}, **spec}


def freeze(write=False):
    cfg = plan()
    require(digest(ENGINE) == cfg['renderer'] and digest(OLD_LOCK) == cfg['v13_actors'] and
            digest(WORK/'face-v6-scans/Documentation.pdf') == cfg['documentation'], 'Unexpected baseline')
    if write:
        require(not (ROOT/'actors.json').exists() and not (ROOT/'data').exists(), 'Late registration')
    files = ['face_v14_real_eval.py', 'face_v12_real_eval.py', 'face_v12_real.py', 'face_v12_real.at',
             'face_v8_calibration.py', 'face_v6_scan.py', 'face_v10_motion.py', 'nose_v5_mesh.py', 'nose_views.py']
    save(ROOT/'lock.json', dict(plan=PIN, test=cfg['test'], code={n: digest(HERE/n) for n in files}), write)
    return cfg


def seal(write=False):
    cfg = freeze()
    if write:
        require(not any((ROOT/n).exists() for n in ('data','inventory.json','results.json','renders')),
                'Late actor seal')
    keys = {v: {a: digest(old.actor_file(v, a)) for a in ACTORS} for v in VERSIONS}
    prev = read_json(OLD_LOCK)['actors']
    require(all(keys[v] == prev[v] for v in VERSIONS[:2]), 'V12/V13 geometry drift')
    save(ROOT/'actors.json', dict(lock=digest(ROOT/'lock.json'), actors=keys), write)
    return cfg


def header(raw):
    desc, sep, body = raw.partition(b'end_header\n')
    rows = desc.splitlines()
    require(sep and rows[:2] == [b'ply', b'format ascii 1.0'] and len(desc)<4096,'Not expected ASCII PLY')
    lines = [s for s in rows[2:] if not s.startswith(b'comment ')]
    require(len(lines)>=6 and lines[1:4] == [b'property float '+x for x in (b'x',b'y',b'z')]
            and lines[-1] in (b'property list uchar uint vertex_indices',b'property list uchar int vertex_indices'),
            'Unexpected PLY axis order')
    a, b = re.fullmatch(rb'element vertex (\d+)', lines[0]), re.fullmatch(rb'element face (\d+)', lines[-2])
    require(a and b, 'Bad header counts')
    nv,nf=int(a[1]),int(b[1])
    require(20000 < nv < 1000000 and 40000 < nf < 2000000, 'Implausible mesh size')
    return nv, nf, body


def download(url):
    for attempt in range(3):
        try:
            with urlopen(url,timeout=65) as response:
                raw=response.read(41943041)
                require(response.status==200 and len(raw)<41943041 and len(raw)==int(response.headers.get('Content-Length',len(raw))),
                        'Truncated PLY')
            header(raw)
            return raw
        except OSError:
            if attempt==2:
                raise
            sleep(1+attempt)


def collection(write=False):
    cfg=seal()
    def member(i):
        name=f'pp{i}_3DheadMesh.ply'
        path=ROOT/'data'/name
        if write and not path.exists():
            record(path,download(SOURCE+name),True)
        raw=path.read_bytes()
        nv,nf,_=header(raw)
        return dict(file=name,source=SOURCE+name,vertices=nv,triangles=nf,size=len(raw),sha256=digest(path))
    with ThreadPoolExecutor(max_workers=3) as pool:
        files={'pp'+str(i):m for i,m in zip(cfg['test'],pool.map(member,cfg['test']))}
    pins={m['sha256'] for m in files.values()}
    require(len(pins)==16 and not pins & {v[-1] for v in HUTUBS.values()}, 'Repeated head mesh')
    save(ROOT/'inventory.json',dict(plan=PIN,actors=digest(ROOT/'actors.json'),members=files),write)
    return files


def decode(raw):
    nv,nf,body=header(raw)
    buf=BytesIO(body)
    p=np.loadtxt(buf,max_rows=nv,usecols=(1,2,0))*1000.
    rows=np.loadtxt(buf,dtype=np.int32)
    require(p.shape==(nv,3) and np.isfinite(p).all() and rows.shape==(nf,4)
            and (rows[:,0]==3).all() and rows[:,1:].min()>=0 and rows[:,1:].max()<nv,'Invalid mesh payload')
    tip=int(np.argmax(p[:,2]))
    origin=p[tip].copy()
    return p-origin,rows[:,1:].copy(),origin


def audit(p,f,origin):
    """Independent checks for units, axis, nose landmark, density and bilateral discrepancy."""
    high=p.max(0)
    low=p.min(0)
    require(abs(origin[0])<20 and abs(origin[1])<40 and 75<origin[2]<180 and
            high[1]>80 and low[1]<-80 and low[0]<-45 and high[0]>45 and low[2]<-130,
            'Tip, axes or units outside head envelope')
    density=_density(p,f)['median_edge_mm']
    require(.1<density<3.,'Nasal mesh too coarse')
    grid=raster(p,f,65)
    x,y,z=grid.transpose(2,0,1)
    mid=(abs(x)<=3)
    windows=[mid&(y>=18)&(y<=24),mid&(y>=-18)&(y<=-12)]
    windows.extend((x*s>=15)&(x*s<=24)&(abs(y)<8) for s in (-1,1))
    relief=[-float(np.nanmedian(z[r])) for r in windows]
    require(all(np.isfinite(relief)) and min(relief)>2.,'Insufficient nasal prominence')
    pair=np.abs(z[10:111,15:66]-z[10:111,115:64:-1])
    require(np.isfinite(pair).mean()>=.95,'Header or facial coverage mismatch')
    return dict(origin_mm=origin.tolist(),median_edge_mm=density,tip_prominence_mm=relief,
                bilateral_disparity_mm=float(np.nanmean(pair)))


def measured(cfg):
    """No identity replacement. Keep a diagnostic if an a priori quality test rejects a head."""
    for key,m in collection().items():
        raw=(ROOT/'data'/m['file']).read_bytes()
        p,f,origin=decode(raw)
        try:
            stats=audit(p,f,origin)
            q=old.measure(p,f,cfg)
            require(all(np.isfinite(u).mean()>=.95 for u in q.values()),'Too few valid rays')
            require(all(np.isfinite(q[k]).all() for k in cfg['supports']),'Incomplete sections')
        except ValueError as error:
            yield key,None,None,dict(failure=str(error)),None
            continue
        yield key,p,f,stats,q
    for v in VERSIONS:
        for a in ACTORS:
            p,f=actor_mesh(old.actor_file(v,a),a)
            yield v+'/'+a,p,f,{},old.measure(p,f,cfg)


def paired(cfg, report):
    """All differences are paired within the subject before any resampling."""
    n = len(report['subjects'])
    draws = np.random.default_rng(cfg['seed']).integers(n, size=(cfg['draws'], n))
    out = dict(subjects=report['subjects'], metrics={})
    metrics = report['measures']
    for label, names in {**PAIRS, **{key: (key,) for key in metrics}}.items():
        parts = [metrics[name] for name in names]
        baseline = float(np.mean([p['real_pair_mae'] for p in parts]))
        data = out['metrics'][label] = dict(real_pair_mae=baseline, actors={})
        poses = [0] + (cfg['pitch_sensitivity_deg'] if names[0] in cfg['supports'] else [])
        for key in ACTORS:
            rows = data['actors'][key] = {}
            for pitch in poses:
                suffix = '/'+str(pitch) if pitch else ''
                def by_subject(version):
                    return np.mean([part['items'][version+'/'+key+suffix]['per_subject'] for part in parts], axis=0)
                x = np.stack([by_subject(v) for v in VERSIONS])
                require(x.shape == (3, n) and np.isfinite(x).all(), 'Incomplete paired scores')
                d = x[2] - x[1]
                rows[str(pitch)] = dict(
                    mae=dict(zip(VERSIONS, x.mean(1).tolist())), v14_minus_v13=float(d.mean()),
                    v14_minus_v12=float((x[2]-x[0]).mean()), per_subject=d.tolist(),
                    improved=int((d < -1e-9).sum()), worsened=int((d > 1e-9).sum()),
                    interval=np.quantile(d[draws].mean(1), [.025, .975]).tolist())
    return out


def evaluate(write=False):
    cfg=seal()
    observed={}
    audit_log={}
    for key,p,f,meta,q in measured(cfg):
        if key not in KEYS:
            audit_log[key]=meta
        if q is None:
            continue
        observed[key]=q
        if key in KEYS:
            for pitch in cfg['pitch_sensitivity_deg']:
                observed[f'{key}/{pitch}']=old.measure(p,f,cfg,pitch)
    save(ROOT/'quality.json',audit_log,write)
    people=[k for k,meta in audit_log.items() if 'failure' not in meta]
    require(len(people)>=12,'Too few eligible HUTUBS heads')
    report=dict(plan=PIN,actors=digest(ROOT/'actors.json'),source=digest(ROOT/'inventory.json'),
                quality=digest(ROOT/'quality.json'),rows=np.arange(*cfg['rows']).tolist(),
                subjects=people,measures={},panel='hutubs')
    for name in observed[KEYS[0]]:
        ids=list(KEYS)
        contour=name in cfg['supports']
        if contour:
            ids.extend(f'{k}/{p}' for k in KEYS for p in cfg['pitch_sensitivity_deg'])
        ref,raw=(np.stack([observed[k][name] for k in batch]) for batch in (people,ids))
        summary,values,bands=old.compare(ref,raw)
        require(summary['common']>=(1. if contour else .95)*summary['requested'],'Too few shared rays')
        item=dict(**summary,items=dict(zip(ids,values)))
        if contour:
            item.update(bands=bands,curves={k:observed[k][name].tolist() for k in KEYS})
        report['measures'][name]=item
    stats=paired(cfg,report)
    save(ROOT/'results.json',report,write)
    save(ROOT/'paired.json',stats,write)
    print(len(people),'eligible subjects')
    for a in ACTORS:
        print(a,stats['metrics']['yaw']['actors'][a]['0'])


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('task',choices=['freeze','seal','fetch','evaluate'])
    parser.add_argument('--write',action='store_true')
    args=parser.parse_args()
    result=dict(freeze=freeze,seal=seal,fetch=collection,evaluate=evaluate)[args.task](args.write)
    if args.task=='fetch':
        print(len(result),'verified meshes',sum(m['size'] for m in result.values()),'bytes')
