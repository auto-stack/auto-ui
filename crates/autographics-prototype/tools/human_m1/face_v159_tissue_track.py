"""Decode signed V15.9 transferred expression tracks and test oral and orbital contacts."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256

import numpy as np
from scipy.spatial import cKDTree

from bake import WORK
from face_v6_model import surface_component
from face_v6_stats import rigid
from face_v8_contacts import evaluate
from face_v8_eyes import UPPER,LOWER,curve
from face_v9_surface_check import identify,load
from face_v10 import save
from face_v10_check import readback
from face_v11 import TARGETS
from face_v156_lid import masks,socket
from face_v158_oral import dental_parts
from face_v159 import ROOT,ACTORS
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require


def margins(p,m,times,time,keys):
    weights=np.column_stack([np.interp(times,time,x) for x in keys.T])
    lip=p[468,1]-p[493,1]+weights@(m[:,468,1]-m[:,493,1])
    lid=[]
    xx=np.linspace(-7.,7.,57)
    for s in (-1,1):
        ids=UPPER[s]+LOWER[s]
        n=len(UPPER[s])
        centre=p[LOWER[s],0].mean()
        tracked=p[ids]+np.einsum('tw,wvc->tvc',weights,m[:,ids])
        gaps=[]
        for q in (tracked-[centre,0.,0.])*[s,1.,1.]:
            gap=curve(q,slice(0,n),xx)[:,1]-curve(q,slice(n,None),xx)[:,1]
            gaps.append(float(gap.min()))
        lid.append(gaps)
    return [dict(time_s=float(t),lip_mm=float(d),lid_mm=[a,b]) for t,d,a,b in zip(times,lip,*lid)]


def orbital_tags(p,f,uv):
    """Use the same UV islands and socket crop as the optical probe."""
    eye,detail=masks(uv)
    require(eye.sum()==7168 and detail.sum()==4084,'Unknown ocular inserts')
    head=surface_component(p,f,520)[0]
    tags=np.full(len(p),-1,int)
    tags[eye]=1
    tags[detail]=3
    for s in (-1,1):
        centre,_=socket(p[eye&(s*p[:,0]>0.)])
        x,y,z=(p-centre).T
        tags[head&(abs(x)<19.)&(abs(y)<16.)&(z>1.)]=0
    return tags


def rigid_rms(rest,posed):
    r,t=rigid(rest,posed)
    return float(np.sqrt(np.mean(np.sum((rest@r+t-posed)**2,axis=1))))


def inserts(p,m,uv,parts,skin,rows):
    """Quantify unintentional nonrigid motion in transferred enamel and globe shells."""
    eye,_=masks(uv)
    items={'upper':np.concatenate(parts[:6]),'lower':np.concatenate(parts[6:]),
           'eye_minus':np.flatnonzero(eye&(p[:,0]<0.)),'eye_plus':np.flatnonzero(eye&(p[:,0]>0.))}
    ids=np.concatenate([*items.values(),np.flatnonzero(skin)])
    p,m=p[ids],m[:,ids]
    chunks=np.cumsum([len(a) for a in items.values()])
    rest=np.split(p,chunks)
    for row in rows:
        q=p+np.einsum('t,tvc->vc',row['weights'],m)
        posed=np.split(q,chunks)
        row['rigid_rms_mm']={name:rigid_rms(a,b) for name,a,b in zip(items,rest,posed)}
        tree=cKDTree(posed[-1])
        row['nearest_vertex_mm']={name:float(tree.query(a)[0].min())
                                  for name,a in zip(('upper','lower'),posed)}
    return dict(max_rigid_rms_mm={name:max(r['rigid_rms_mm'][name] for r in rows) for name in items},
                min_nearest_vertex_mm={name:min(r['nearest_vertex_mm'][name] for r in rows)
                                       for name in ('upper','lower')})


def analyze(blob,k):
    doc,buf=parse(blob)
    names=doc['meshes'][0]['extras']['targetNames']
    require(k in ACTORS and tuple(names[:13])==tuple(TARGETS) and 14<=len(names)<=23
            and len(set(names))==len(names),'Unknown local basis')
    uv=channel(doc,buf,doc['meshes'][0]['primitives'][0]['attributes']['TEXCOORD_0']).copy()
    del doc,buf
    data=readback(blob,k,names=names)
    p,m,f,(time,keys)=data
    require(len(time)==16 and np.isfinite(time).all(),'Expected 16 finite timestamps')
    times=np.sort(np.r_[time,.5*(time[1:]+time[:-1])])
    trace=margins(p,m,times,time,keys)
    lip=min(r['lip_mm'] for r in trace)
    lid=min(min(r['lid_mm']) for r in trace)
    out=dict(sha256=sha256(blob).hexdigest(),targets=names,frames=len(time),samples=len(times),
             negative_weights=int((keys<0.).sum()),min_lip_mm=lip,min_lid_mm=lid,margins=trace)
    del blob
    a,d,tri,_=load((WORK/'face-v9-lab/surface/after'/(k+'.glb')).read_bytes(),k)
    require(np.array_equal(f[:len(tri)],tri),'Changed topology')
    for name,tags in identify(a,d,tri):
        if name not in ('oral','orbital'):
            continue
        if name=='oral':
            tags=np.r_[tags,np.full(1212,1),np.full(len(p)-len(a)-1212,-1)].astype(int)
            enamel,parts=dental_parts(p,f,uv)
            require(np.array_equal(tags==1,enamel),'Untracked dental shell')
        else:
            tags=orbital_tags(p,f,uv)
        report=evaluate(data,name,tags,times,use_track=True)
        rows=report['poses']
        if name=='oral':
            out['inserts']=inserts(p,m,uv,parts,tags==0,rows)
        for stat in ('counts','flips'):
            report['peak_'+stat]={key:max(r[stat][key] for r in rows) for key in rows[0][stat]}
        report['degenerate']=max(r['degenerate'] for r in rows)
        counts=report['peak_counts']
        report['passed']=not (report['degenerate'] or sum(report['peak_flips'].values())
                              or counts['skin_skin'] or (name=='oral' and sum(counts.values())))
        out[name]=report
    out['passed']=lip>0. and lid>0. and out['oral']['passed'] and out['orbital']['passed']
    return out


def inspect(path,k):
    info=read_json(path.parent/'model.json')
    require('rigid' in info['stats'],'Expected a projected V15.9 transfer')
    result=analyze(path.read_bytes(),k)
    archive=path.parent/'curves.npz'
    require(info['model']==result['sha256'] and digest(archive)==info['curves'],'Track mismatch')
    with np.load(archive,allow_pickle=False) as curves:
        keys=np.column_stack((curves['native'],curves['local'])).astype('<f4')
        rows=result['oral']['poses'][::2]
        require(np.array_equal(keys,[r['weights'] for r in rows])
                and np.array_equal(curves['times'].astype('<f4'),[r['time_s'] for r in rows]),
                'Signed coefficient or timestamp drift')
    result['curves']=info['curves']
    segments=result['inserts']
    require(max(segments['max_rigid_rms_mm'].values())<.01
            and min(segments['min_nearest_vertex_mm'].values())>.60,
            'Deformed eye or enamel segment, or insufficient lip clearance')
    return result


def run(write=False,workers=2,preflight=False):
    from face_v159_source import subjects
    clips={s:{} for s in subjects()}
    paths={(s,k):ROOT/'transfer'/s/k/'joint'/(k+'.glb') for s in clips for k in ACTORS}
    with ProcessPoolExecutor(max_workers=workers) as pool:
        jobs={(s,k):pool.submit(inspect,path,k) for (s,k),path in paths.items()}
        for (s,k),job in jobs.items():
            result=job.result()
            require(result['sha256']==digest(paths[s,k]),'Track changed')
            clips[s][k]=result
            print(s,k,result['passed'],result['min_lip_mm'],result['min_lid_mm'],
                  result['oral']['peak_counts'],result['orbital']['peak_counts'],
                  result['oral']['peak_flips'],result['orbital']['peak_flips'],flush=True)
    passed=all(item['passed'] for group in clips.values() for item in group.values())
    report=dict(version='15.9',clips=clips,passed=passed,frames=16*len(paths),samples=31*len(paths),
      protocol='Signed linear interpolation at each key and midpoint. Positive central lip and '
               'bilateral lid vertical gaps over the middle 14 mm. Test sampled oral intersections, '
               'orbital skin self-intersections, degenerates and flips. Socket crop uses the same '
               'UV islands as the optical probe and excludes eyebrows and hair. Internal orbital contacts '
               'are reported separately. For this rig require tooth to skin vertex distance above '
               '0.60 mm and rigid fit RMS below 0.01 mm for each arch and globe. These are regression '
               'criteria only, not exact surface separation, swept collision or physical contact forces.')
    require(passed,'Unsafe transferred clips')
    if not preflight:
        save(ROOT/'track.json',report,write)
    return report


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    flags=cli.add_mutually_exclusive_group()
    flags.add_argument('--write',action='store_true')
    flags.add_argument('--preflight',action='store_true')
    cli.add_argument('--workers',type=int,default=2)
    run(**vars(cli.parse_args()))
