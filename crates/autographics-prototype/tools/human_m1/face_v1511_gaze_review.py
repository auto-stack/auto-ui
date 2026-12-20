"""Rebuild the held-participant target viewer using locally verified Columbia photographs."""
from argparse import ArgumentParser
import json
from pathlib import Path

import numpy as np

from face_v9_surface_review import record
from face_v1511_gaze import ROOT,REPORT,FIT,HELD,TRAIN,OBS,targets,observations,evaluate,angular
from mv_measure import read_json,digest
from verify import require


def viewer_data():
    report=read_json(REPORT)
    require(report['source_sha']==digest(ROOT/'source.json') and report['model_sha']==digest(FIT)
            and report['transfer_sha']==digest(ROOT/'transfer.json'),'Changed target calibration')
    records=read_json(ROOT/'source.json')['records']
    measured=observations(HELD,records)
    pictures={}
    for person,rows in measured.items():
        require(report['observations'][person]==digest(OBS/(person+'.json')),'Changed measurements')
        pictures[person]={}
        for (h,v),obs in rows.items():
            path=ROOT/'source'/f'{person}_2m_0P_{v}V_{h}H.jpg'
            require(records[path.name]['sha256']==digest(path),'Changed source frame')
            origin=np.mean([e['origin'] for e in obs['eyes']],axis=0)
            w,h0=obs['size']
            boxes=[]
            for scale in (2.08,1.38):
                width=min(w,.89*h0,obs['breadth']*scale)
                x=np.clip(origin[0]-width*.5,0.,w-width)
                y=np.clip(origin[1]-width*(.39 if scale>2. else .5),0.,h0-width)
                boxes.append(np.round([100*w/width,-100*x/width,-100*y/width],4).tolist())
            pictures[person][f'{h},{v}']=dict(src=path.relative_to(ROOT).as_posix(),boxes=boxes)
    models={}
    for name,path in [('primary',FIT),('novel',ROOT/'transfer.json')]:
        model=read_json(path)
        require(set(model['train'])==set(TRAIN) and set(model['held'])==set(HELD),'Unexpected split')
        subset=[p for p in targets() if p!=(0,0) and (name=='primary' or abs(p[0])==5)]
        recalculated=evaluate(measured,model,subset)
        # Resolve tuple/list differences before checking the full protocol.
        require(json.loads(json.dumps(recalculated))==report[name],'Predictions do not match evidence')
        models[name]={}
        for mode in ('free','single'):
            m=model[mode]['method']
            models[name][mode]=dict(method=m,score=model[mode]['models'][m]['score'])
        for actor in report[name]['subjects'].values():
            for row in actor['rows']:
                row['degrees']={m:float(angular(row['target'],row[m])) for m in ('free','single')}
    return dict(held=HELD,pictures=pictures,methods=models,primary=report['primary'],novel=report['novel'])


def run(write=False):
    doc=viewer_data()
    html=Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    raw=json.dumps(doc,ensure_ascii=False,allow_nan=False,separators=(',',':')).replace('<',r'\u003c')
    record(ROOT/'index.html',html.replace('@@DATA@@',raw).encode(),write)
    print('Verified',len(doc['held']),'independent identities,',doc['primary']['count'],'primary targets')


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--write',action='store_true')
    run(**vars(parser.parse_args()))
