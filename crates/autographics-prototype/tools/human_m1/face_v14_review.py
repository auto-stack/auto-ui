"""Generate a local audit page linked to unedited AGE captures and sealed source records."""
from argparse import ArgumentParser
import json
from pathlib import Path
from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v14 import ACTORS,MODES,PLAN,inputs
from mv_measure import read_json,digest
from verify import require


def data(work):
    root=work/'face-v14-lab'
    table=read_json(root/'regression.json')
    table.pop('models')
    table['test']=read_json(root/'real/paired.json')
    regions=read_json(root/'regions.json')
    findings=read_json(root/'detector.json')
    cal=read_json(root/'calibration/report.json')
    locked=read_json(root/'real/actors.json')['actors']
    result=dict(actors={},regions=regions,cal=cal,real=table,
                detector=findings,archive=read_json(root/'archive.json')['bytes'])
    for k in ACTORS:
        prior=inputs(work,k)
        folder=root/'actors'/k
        d=read_json(folder/'measurement.json')
        b=read_json(folder/'build.json')
        require(d['renders']==digest(folder/'renders.json') and d['build']==digest(folder/'build.json')
                and locked['v14'][k]==b['assets']['bare']['sha256']
                and regions[k]['build']==d['build'],'Inconsistent actor evidence')
        require(len(d['views'])==9 and all(set(x['iou'])==set(MODES) for x in d['views'].values())
                and d['refs']==read_json(prior/'measurement.json')['refs'],'Unpaired views')
        result['actors'][k]=d
        for mode in ('old','bare'):
            require(cal['actors'][k+'_'+mode]==b['assets'][mode]['sha256'],'Mismatched calibrated pose')
    return result


def assemble(work,write):
    root=work/'face-v14-lab'
    model=data(work)
    template=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    payload=json.dumps(model,ensure_ascii=False,allow_nan=False,separators=(',',':'))
    record(root/'index.html',template.replace('__DATA__',payload.replace('<',r'\u003c')).encode(),write)
    files=['index.html','detector.json','regions.json','regression.json','real/paired.json','real/quality.json',
           'real/evidence.json','real/index.html','real/results.json','real/frames.json',
           'real/sensitivity.json','eye/trajectory.json',
           'eye/index.html','eye/report.json','skin/index.html','skin/measurements.json',
           'hair/index.html','hair/measurements.json','calibration/report.json','archive.json',
           'runtime/index.html','../AGE-Face-14-local.zip']
    # Older local runs also produced an exploratory report. It is not
    # required to regenerate the final sensitivity analysis.
    if (root/'real/diagnosis.json').is_file():
        files.append('real/diagnosis.json')
    for fn in ('movie/manifest.json','eye/motion.json'):
        info=read_json(root/fn)
        require(info['sha256']==digest((root/fn).parent/info['movie']) and
                info['frames']*4==info['panels_checked'] and not info['audio'],'Video drift')
        files.append(fn)
    files.extend('actors/'+k+'/'+n+'.json' for k in ACTORS
                 for n in ('build','renders','measurement','contacts'))
    save(root/'review.json',{n:digest(root/n) for n in files},write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    assemble(args.work.resolve(),args.write)
