"""Dental audit on the actual neutral GLB, native motion track and isolated endpoints."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor

import numpy as np

from face_v8_contacts import evaluate
from face_v10 import save
from face_v10_check import readback
from face_v10_motion import marks
from face_v11 import TARGETS
from face_v159_transfer import geometry
from face_v159_tissue_track import inserts
from face_v1510_tissue import Driver
from face_v1510_tissue_track import charts
from face_v1511 import ROOT,ACTORS,load,folder
from face_v1511_dental import calibrate,reference,SPEC
from face_v1511_tissue_track import shell_rms
from mv_measure import digest,read_json,rgb
from nose_v5_mesh import parse,channel
from verify import require


def study(k):
    d=Driver(k,*geometry(k,'joint'))
    blob=load(k,'neutral')
    p,m,f,(time,keys)=readback(blob,k,names=TARGETS)
    p-=p[marks()['tip']].copy()
    expected,_=calibrate(d,[d.p,*[d.p+offset for offset in d.m]])
    actual=np.concatenate([p[None],p+m])
    error=float(abs(expected-actual).max())
    def position(raw):
        doc,buf=parse(raw)
        attr=doc['meshes'][0]['primitives'][0]['attributes']
        return channel(doc,buf,attr['POSITION']).copy()
    # Absolute Y is near 1.6 metres. Check its exact float32 rounding separately
    # from millimetre-scale displacement channels, which have a finer ULP.
    packed=(position(load(k,'old'))+(expected[0]-d.p)*.001).astype('<f4')
    delta_error=float(abs(m-(expected[1:]-expected[0])).max())
    require(np.array_equal(d.f,f) and np.array_equal(position(blob),packed)
            and delta_error<.00002,'Packed geometry mismatch')
    # Append isolated native shape keys. Original samples and their midpoints
    # precede the endpoints, with no interpolation between unrelated endpoints.
    times=np.sort(np.r_[time,(time[1:]+time[:-1])*.5])
    weights=np.vstack((np.column_stack([np.interp(times,time,w) for w in keys.T]),np.eye(len(m))))
    frame=np.arange(len(weights),dtype=float)
    _,tags=next(charts(d))
    chart=reference(d)
    poses=evaluate((p,m,f,(frame,weights)),'oral',tags,frame,use_track=True)['poses']
    for i,row in enumerate(poses):
        row.pop('time_s')
        if i<len(times):
            row['time_s']=float(times[i])
        else:
            row['endpoint']=TARGETS[i-len(times)]
    segments=inserts(p,m,d.uv,d.parts,tags==0,poses)
    errors={}
    for name,ids in [('upper',d.upper),('lower',d.lower)]+[
            ('crown_'+str(i),ids) for i,ids in enumerate(d.parts)]:
        points=p[ids]+np.einsum('ti,ivc->tvc',weights,m[:,ids])
        errors[name]=float(max(shell_rms(chart[ids],points)))
    print(k,len(poses),error,max(errors.values()),segments['min_nearest_vertex_mm'],flush=True)
    require(max(errors.values())<.01 and min(segments['min_nearest_vertex_mm'].values())>.60
            and all(not row['total'] and not row['degenerate'] and not sum(row['flips'].values())
                    for row in poses),'Unsafe native dentition')
    return dict(model=digest(ROOT/'actors'/k/'neutral'/(k+'.glb')),samples=len(times),
        max_rms_mm=errors,peak_position_error_mm=error,peak_delta_error_mm=delta_error,
        min_vertex_mm=segments['min_nearest_vertex_mm'],
        poses=poses,endpoints=len(m),passed=True)


def run(write=False):
    with ProcessPoolExecutor(max_workers=2) as pool:
        actors=dict(zip(ACTORS,pool.map(study,ACTORS)))
    save(ROOT/'dental/native.json',dict(version='15.11',recipe=digest(SPEC),actors=actors),write)


def appearance(write=False):
    """Measure the archived bare heads with the previous studio material."""
    from face_v158_oral_review import study as projected
    actors={}
    for k in ACTORS:
        modes=('old','neutral')
        scans={}
        clips={}
        for mode in modes:
            records=read_json(folder(k,mode)/'capture.json')
            require(records['model']==digest(folder(k,mode)/(k+'.glb')),'Changed studio geometry')
            clips[mode]=records['views']['studio']
            scans[mode]=projected(load(k,mode),k)
        require(clips['old']['world']==clips['neutral']['world'],'Camera or lighting mismatch')
        samples={}
        for tag in ('front','smile','open'):
            frames=[]
            for mode in modes:
                path=folder(k,mode)/'studio'/(tag+'.png')
                require(digest(path)==clips[mode]['frames'][tag]['png'],'Changed AGE capture')
                frames.append(rgb(path).astype(int))
            delta=np.abs(frames[0]-frames[1]).max(2)
            pose='rest' if tag=='front' else tag
            samples[tag]=dict(visible_mm2={mode:scans[mode]['poses'][pose]['visible_mm2'] for mode in modes},
                pixels_ge2=int((delta>=2).sum()),max_rgb=int(delta.max()),
                png={mode:clips[mode]['frames'][tag]['png'] for mode in modes})
        actors[k]=dict(samples=samples,world=clips['old']['world'])
    save(ROOT/'dental/appearance.json',dict(actors=actors,version='15.11',
        protocol='Orthographic enamel visibility on a 0.2 mm grid using V15.8 depth tests. '
        'RGB changes measured separately over full AGE images. Same material and studio. '
        'Exposure area and image difference alone are not measures of realism.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--appearance',action='store_true')
    args=cli.parse_args()
    (appearance if args.appearance else run)(args.write)
