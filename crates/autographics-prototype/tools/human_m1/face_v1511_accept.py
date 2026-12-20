"""Tie the review page, RGB audit, model contact probes and gaze calibration to one receipt."""
from argparse import ArgumentParser
import numpy as np

from face_v10 import save
from face_v1511 import ROOT,OLD,ACTORS
from face_v1511_review import confirm
from face_v1510_source import subjects
from mv_measure import read_json,digest
from verify import require


def run(write=False):
    files=['index.html','review.json','comparison.json','cross.json','regression.json','scores.json',
           'track/report.json','track/optics/report.json','motion/report.json','contour.json',
           'stability/report.json','stability/materials.json','stability/optics.json','stability/lamps.html',
           'dental/appearance.json','dental/native.json','dental/report.json','aim/report.json',
           'gaze/index.html','gaze/age.html','gaze/report.json','gaze/calibration.json','gaze/transfer.json',
           '../face-v15-10-lab/source/report.json','../face-v15-10-lab/source/curves.json']
    page=read_json(ROOT/'review.json')
    geom=read_json(ROOT/'track/report.json')
    eye=read_json(ROOT/'track/optics/report.json')
    folds=read_json(ROOT/'cross.json')['folds']
    require(len(folds)==7 and all(f['subject'] not in f['train'] and f['train'] for f in folds),
            'Cross-person separation')
    aim=read_json(ROOT/'aim/report.json')
    gaze=read_json(ROOT/'gaze/report.json')
    require(aim['calibration']==gaze['model_sha']==digest(ROOT/'gaze/calibration.json') and
            gaze['transfer_sha']==digest(ROOT/'gaze/transfer.json') and aim['people']==gaze['held'] and
            len(gaze['held'])==11 and len(gaze['train'])==45 and not set(gaze['held']) & set(gaze['train'])
            and len(aim['targets'])==21 and aim['renderer']==page['renderer'],'Gaze calibration or split')
    require(gaze['primary']['count']==220 and gaze['novel']['count']==66 and
            all(gaze[p]['single']['mean']<gaze[p]['free']['mean'] for p in ('primary','novel')),
            'Calibration regression')
    crowns=read_json(ROOT/'dental/native.json')['actors']
    arches=read_json(ROOT/'dental/report.json')['actors']
    targets=0
    comparison=read_json(ROOT/'comparison.json')
    require(geom['passed'] and eye['passed'] and geom['frames']==160 and geom['samples']==310 and
            eye['closed_count']==10 and eye['renderer']==page['renderer'],'Contact gate')
    summary={}
    for k in ACTORS:
        scores=[]
        mouth=[]
        baseline=[]
        require(crowns[k]['passed'] and arches[k]['smile']['passed'] and
                digest(ROOT/'actors'/k/'neutral'/(k+'.glb'))==crowns[k]['model'],'Dental models')
        for mode in ('prior','joint'):
            path=ROOT/'aim'/k/mode
            log=read_json(path/'capture.json')
            require(log==aim['actors'][k][mode] and digest(path/(k+'.glb'))==log['model'] and
                    set(log['view']['frames'])=={'p'+str(i) for i in range(21)},'Gaze target package')
            targets+=confirm(path/'studio',log['view'])
        for key in subjects():
            model=ROOT/'transfer'/key/k/'joint'
            slot=page['actors'][k]['clips'][key]
            check=geom['clips'][key][k]
            optical=eye['clips'][key][k]
            require(digest(model/(k+'.glb'))==slot['hash']==check['sha256']==optical['sha256'] and
                    read_json(model/'model.json')['model']==slot['hash'] and
                    slot['summary']==comparison['cases'][k][key],'Mixed clip revisions')
            require(check['passed'] and optical['passed'] and optical['positive_control'] and
                    all(optical['signal'][n]['pixels_ge2']==0 for n in ('narrow','narrow35','narrow60')),
                    'Failed geometry or closed cornea')
            control=read_json(OLD/'transfer'/key/k/'prior/model.json')['scores']
            baseline.append([control[region][metric] for region,metric in
                             [('face','mae'),('mouth','mae'),('face','acceleration'),('mouth','acceleration')]])
            require(0. < max(q['lip_mm'] for q in read_json(model/'model.json')['driver']['realized'])
                    <=arches[k]['smile']['certified_mm']+1.e-4,'Unverified central opening')
            pair=[]
            for index,root in enumerate((OLD,ROOT)):
                bind=root/'transfer'/key/k/'joint'
                record=read_json(bind/'model.json')
                stats=record['scores']
                require(digest(bind/(k+'.glb'))==record['model'] and
                        stats['mouth']['mae']==slot['geometry'][index]['mouth'] and
                        all(stats['face'][n]==slot['geometry'][index][n] for n in ('mae','acceleration')),
                        'Geometry mismatch')
                pair.append(stats['mouth']['acceleration'])
            previous,current=slot['geometry']
            require(pair[1]<pair[0] and all(current[n]<previous[n] for n in ('mae','mouth','acceleration')),
                    'Per-clip 3D regression '+k+' '+key)
            mouth.append(pair)
            scores.append(slot)
        def mean(values):
            finite=[v for v in values if v is not None]
            return float(np.mean(finite)) if finite else None
        summary[k]={cam:{metric:[mean(r['summary'][v][cam][metric]['total'] for r in scores)
                   for v in ('prior','joint')] for metric in ('lip','width','contour','eye','iris','teeth')}
                   for cam in ('front','high')}
        summary[k]['spatial']={field:[mean(r['geometry'][j][field] for r in scores) for j in (0,1)]
                               for field in ('mae','mouth','acceleration')}
        summary[k]['spatial']['mouth_acceleration']=np.mean(mouth,axis=0).tolist()
        current=[summary[k]['spatial'][n][1] for n in ('mae','mouth','acceleration','mouth_acceleration')]
        require(np.all(np.array(current)<np.mean(baseline,axis=0)),'Same-input V15.9 regression '+k)
        checks=list(summary[k]['spatial'].values())+[
            summary[k][cam][n] for cam in ('front','high') for n in ('lip','contour','teeth')]
        require(len(scores)==5 and np.isfinite(checks).all() and all(new<old for old,new in checks),
                '3D or image regression '+k)
    count=sum(page['frames'].values())+eye['frame_count']+targets
    require(count==2236 and targets==aim['frames']==84 and page['source_count']==240,'Sample count')
    report=dict(frames=count,photos=page['source_count'],samples=geom['samples'],measurements=summary,
                files={path:digest(ROOT/path) for path in files},renderer=page['renderer'],
                scope='Offline study. Contact probes passed. Mean residuals decreased. Width, image dynamics and transfer not uniformly improved. No production promotion.')
    save(ROOT/'acceptance.json',report,write)
    print(count,'AGE samples and',geom['samples'],'contact samples checked')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
