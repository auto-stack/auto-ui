"""AGE verification captures for V9 identity assets. Reuse original V8 stage and animation."""
from argparse import ArgumentParser
from pathlib import Path
import shutil
import numpy as np

from bake import WORK,call,write_json
from face_v8_contacts import inspect
from face_v8_whole import ANGLES
from face_v9_inputs import ACTORS
from mv_measure import digest,read_json,rgb
from verify import require


def captures(work,base,exe,write):
    old=work/'face-v8-review'
    require(digest(exe)==read_json(old/'report.json')['renderer_sha256'],'Unexpected AGE executable')
    for pose,actor in ACTORS.items():
        where=base/pose
        stage='stage.age3d.at'
        scene=actor+'_whole.age3d.at'
        for name in (stage,scene):
            src=old/'after'/name
            if write and not (where/name).exists():
                shutil.copyfile(src,where/name)
            require(digest(src)==digest(where/name),'Changed AGE scene')
        out=where/'frames'
        if write and not out.exists():
            call(exe,where,'check',scene,out,'--ssaa',2)
        live=call(exe,where,'validate',scene)
        result=read_json(out/'report.json')
        require(result['passed'] and live['passed'] and result['stats']==live['stats'] and
                result['size']==[1024,1024] and result['ssaa']==2 and
                [s['name'] for s in result['shots']]==list(ANGLES),'Bad AGE shots')
        for s in result['shots']:
            require(s['subjects'][actor]>0 and not s['inspection']['failures'] and
                    rgb(out/s['file']).shape==(1024,1024,3),'Incomplete render')
        print(pose,result['adapter'],result['backend'],len(result['shots']),'verified',flush=True)


def contacts(work,base,write):
    for pose,key in ACTORS.items():
        where=base/pose
        measured=inspect(work/'face-v8-review',key,where)['v8']
        # Reuse V8 region tags and trajectory on the retained connectivity.
        for region in ('oral','orbital'):
            for r in measured[region]['poses']:
                require(not r['counts']['skin_skin'] and not any(r['flips'].values()) and
                        not r['degenerate'] and (region!='oral' or not r['total']),'Contact regression '+pose+' '+str(r))
        path=where/'contacts.json'
        if write:
            write_json(path,measured)
        require(read_json(path)==measured,'Contact drift')
        print(pose,'oral and orbital passes',flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--out',type=Path)
    cli.add_argument('--exe',type=Path)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--contacts',action='store_true')
    a=cli.parse_args()
    work=a.work.resolve()
    out=(a.out or work/'face-v9-lab'/'fit').resolve()
    if a.contacts:
        contacts(work,out,a.write)
    else:
        captures(work,out,(a.exe or work/'nose-v4-work'/'age-asset.exe').resolve(),a.write)
