"""Read back the reduced V10 morph rig and replay contact checks on authored times."""
from argparse import ArgumentParser
import numpy as np
from pathlib import Path

from bake import WORK,write_json
from face_v6_views import pair
from face_v8_base import Head
from face_v8_contacts import regions,evaluate
from face_v10_check import readback
from mv_measure import digest,read_json
from verify import require


def check(work,out,write):
    live=read_json(out/'runtime.json')
    actor=live['actor']
    high=out/'full.glb'
    low=out/'medium.glb'
    skin=Head(pair(work/'face-v8-review',actor)[1]/(actor+'.glb'),actor)
    data=readback(low.read_bytes(), actor)
    p,m,f,(time,keys)=data
    prev,act,_,(t,w)=readback(high.read_bytes(), actor)
    require(np.array_equal(t,time) and np.array_equal(w,keys) and
            np.array_equal(p[:len(skin.p)],prev[:len(skin.p)]) and
            np.array_equal(m[:,:len(skin.p)],act[:,:len(skin.p)]),
            'LOD rig differs from primary')
    require(np.array_equal(f[:len(skin.f)],skin.f),'Coarse triangle layout mismatch')
    targets=live['levels'][0]['targets']
    sample=np.sort(np.r_[time,(time[1:]+time[:-1])/2])
    result=dict(full=digest(high),medium=digest(low),times=len(sample),targets=targets)
    mouth_start=len(skin.p)+4084
    for name,tags in regions(skin,None):
        # The medium version retains the V8 accessory rows and the V10 lower
        # dental insert. Both groom levels are outside the facial audit.
        tags=np.pad(tags,(0,len(p)-len(tags)),constant_values=-1)
        if name=='orbital':
            tags[len(skin.p):mouth_start]=3
        else:
            tags[mouth_start:mouth_start+1212]=1
        report=evaluate(data,name,tags,sample,use_track=True)
        rows=report['poses']
        result[name]=dict(triangles=report['triangles'],
            skin_crossings=max(r['counts']['skin_skin'] for r in rows),
            flipped=max(sum(r['flips'].values()) for r in rows),
            degenerate=max(r['degenerate'] for r in rows),
            pairs=max(r['total'] for r in rows))
        print(actor,name,result[name],flush=True)
    path=out/'contacts.json'
    if write:
        write_json(path,result)
    require(read_json(path)==result,'Changed contact audit')
    for name in ('oral','orbital'):
        group=result[name]
        require(not (group['skin_crossings'] or group['flipped'] or group['degenerate'])
                and (name!='oral' or group['pairs']==0),'Reduced mesh motion regression')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--out',type=Path,required=True)
    cli.add_argument('--write',action='store_true')
    a=cli.parse_args()
    check(a.work,a.out,a.write)
