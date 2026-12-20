"""Check V9 compatibility and V10 frame reproducibility with the new AGE executable."""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory
import numpy as np
from bake import WORK,call
from face_v10 import PEOPLE,sources,save
from mv_measure import digest,rgb
from verify import require


def run(work,write=False):
    lab=work/'face-v10-lab'
    exe=lab/'runtime/age-asset.exe'
    data=dict(engine=digest(exe),frames={})
    for key in PEOPLE:
        _,src,_,prior=sources(work/'face-v9-lab',key)
        first=src.parent/(src.stem+'_whole.age3d.at')
        last=lab/'actors'/key/'portrait.age3d.at'
        for version,scene,frames in [('v9',first,prior),('v10',last,last.parent/'frames')]:
            with TemporaryDirectory(dir=lab) as tmp:
                root=Path(tmp)
                result=call(exe,scene.parent,'check',scene.name,root/'frames','--ssaa',2)
                require(result['passed'],'Replayed scene failed')
                for row in result['shots']:
                    name=row['file']
                    path=root/'frames'/name
                    ref=frames/name
                    delta=abs(rgb(path).astype(float)-rgb(ref))
                    data['frames'][f'{version}/{key}/{name}']=dict(new=digest(path),prior=digest(ref),
                        max_dn=int(delta.max()),mae=float(delta.mean()))
                    require((delta==0.).all() if version=='v10' else delta.mean()<.01,'New renderer drift')
                print(version,key,len(result['shots']),flush=True)
    save(lab/'replay.json',data,write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    run(args.work.resolve(),args.write)
