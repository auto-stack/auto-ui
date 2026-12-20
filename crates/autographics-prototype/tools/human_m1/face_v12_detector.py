"""Optional historical V11 detector comparison. Never consumed by fitting, camera or depth code."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from bake import WORK
from face_v8_compare import references,portrait,errors
from face_v10 import save
from face_v12 import ACTORS,MODES,view
from mv_measure import read_json,digest,rgb
from verify import require


def run(work,write,version=12):
    lab=work/f'face-v{version}-lab'
    if version==14:
        from face_v14 import MODES as variants
        old=read_json(work/'face-v13-lab/detector.json')
    elif version==13:
        from face_v13 import MODES as variants
        old=read_json(work/'face-v12-lab/detector.json')
    else:
        require(version==12,'Unknown comparison')
        variants=MODES
        old=read_json(work/'face-v11-lab/comparison.json')
    previous=f'styled{version-1}'
    refs=references(work/'face-v9-lab/surface/refs/adult-face.png')
    report={}
    for k in ACTORS:
        root=lab/'actors'/k
        rows=report[k]={}
        data=read_json(root/'renders.json')['cases']
        yaw=read_json(work/'face-v12-lab/actors'/k/'measurement.json')['calibration']['yaw']
        for a in (0,30,yaw,45,90):
            key=view(a)
            name=key if a in (0,90) else 'left'
            ref=refs[k][name]
            modes=variants[:variants.index('bare')+1] if a==90 else variants
            table=rows[key]={}
            for m in modes:
                path=root/m/'frames'/(key+'.png')
                require(digest(path)==data[m]['png'][key],'Frame changed')
                obs=portrait(rgb(path),name)
                stats=errors(name,ref,obs,obs)['after']
                stats['sha256']=digest(path)
                if a!=90:
                    own=obs['width_px']
                    base={previous:'old',f'groom{version-1}':'bare','styled':'bare'}.get(m,m)
                    fixed=own if base==m else table[base]['width_px']
                    mae=np.mean([abs(obs['features'][n]*own/fixed-ref['features'][n]) for n in ref['features']])
                    stats.update(width_px=own,yaw=obs['yaw_deg'],fixed_pp=float(mae*100))
                if (version>=13 or a in (0,45,90)) and m in ('old',previous):
                    before='bare' if m=='old' else 'styled'
                    prev=old[k][key][before] if version>=13 else old['people'][k]['projection'][before][name]
                    require(abs(stats['mae_pp']-prev['mae_pp'])<.0001,'Legacy observer drift')
                table[m]=stats
            print(k,key,[round(d['mae_pp'],3) for d in table.values()],flush=True)
    save(lab/'detector.json',report,write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--version',type=int,choices=(12,13,14),default=12)
    args=cli.parse_args()
    run(args.work.resolve(),args.write,args.version)
