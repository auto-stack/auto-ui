"""Tie the review page, RGB audit, model and repaired contact probes to one receipt."""
from argparse import ArgumentParser
import numpy as np

from face_v10 import save
from face_v1510 import ROOT,ACTORS
from face_v1510_source import subjects
from mv_measure import read_json,digest
from verify import require


def run(write=False):
    files=['index.html','review.json','comparison.json','ablation.json','regression.json','scores.json',
           'track/report.json','track/optics/report.json','track/repairs.json','contour.json',
           'stability/report.json','stability/materials.json','stability/optics.json','source/report.json',
           'source/curves.json']
    page=read_json(ROOT/'review.json')
    geom=read_json(ROOT/'track/report.json')
    eye=read_json(ROOT/'track/optics/report.json')
    ablation=read_json(ROOT/'ablation.json')
    comparison=read_json(ROOT/'comparison.json')
    require(geom['passed'] and eye['passed'] and geom['frames']==160 and geom['samples']==310 and
            eye['closed_count']==10 and eye['renderer']==page['renderer'],'Contact gate')
    summary={}
    for k in ACTORS:
        scores=[]
        for key in subjects():
            model=ROOT/'transfer'/key/k/'joint'
            slot=page['actors'][k]['clips'][key]
            check=geom['clips'][key][k]
            optical=eye['clips'][key][k]
            require(digest(model/(k+'.glb'))==slot['hash']==check['sha256']==optical['sha256'] and
                    ablation['clips'][key][k]['source']==digest(model/'model.json') and
                    slot['summary']==comparison['cases'][k][key],'Mixed clip revisions')
            require(check['passed'] and optical['passed'] and optical['positive_control'] and
                    all(optical['signal'][n]['pixels_ge2']==0 for n in ('narrow','narrow35','narrow60')),
                    'Failed geometry or closed cornea')
            scores.append(slot)
        def mean(values):
            finite=[v for v in values if v is not None]
            return float(np.mean(finite)) if finite else None
        summary[k]={cam:{metric:[mean(r['summary'][v][cam][metric]['total'] for r in scores)
                   for v in ('prior','joint')] for metric in ('lip','width','contour','eye','iris','teeth')}
                   for cam in ('front','high')}
        summary[k]['spatial']={field:[mean(r['geometry'][j][field] for r in scores) for j in (0,1)]
                               for field in ('mae','acceleration')}
    count=sum(page['frames'].values())+eye['frame_count']
    require(count==2152,'Sample count')
    report=dict(frames=count,photos=page['source_count'],samples=geom['samples'],measurements=summary,
                files={path:digest(ROOT/path) for path in files},renderer=page['renderer'],
                scope='Offline study. Contact probes passed. 3D residuals increased. No production promotion.')
    save(ROOT/'acceptance.json',report,write)
    print(count,'AGE samples and',geom['samples'],'contact samples checked')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
