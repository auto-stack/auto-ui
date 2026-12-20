"""Replay V15.10 picture measurements on the same eight reference cells."""
from argparse import ArgumentParser

import numpy as np

from face_v10 import save
from face_v154_glint import CENTERS, REFS, centroid
from face_v154_metrics import sample, OBLIQUE, PHOTO, NAMES, LAYOUT
from face_v154 import ROOT as SHEETS
from face_v1511_capture import ROOT, OLD as OLD_ROOT, ACTORS, REFERENCES, folder
from mv_measure import digest,read_json,rgb
from verify import require

VERSIONS=('prior','matched','fiber','styled','prior_fit','matched_fit','fiber_fit','styled_fit')


def compare(k):
    baseline=read_json(OLD_ROOT/'scores.json')['actors'][k]
    path=SHEETS/'refs'/(k+'.png')
    sheet=rgb(path)
    require(digest(path)==REFERENCES[k]['sheet']==REFS[k][0]==baseline['reference'] and
            sheet.shape==(1254,1254,3),'Reference changed')
    x,y=CENTERS[k]
    ipd=1024-2*x
    table={}
    for i,name in enumerate(NAMES):
        turn=i==1
        py,px=divmod(i,2)
        patch=sheet[py*627:(py+1)*627,px*627:(px+1)*627]
        ref=sample(patch,PHOTO[k][i],124,turn)
        row=table[name]=dict(reference=ref)
        if not i:
            ref['glint']=centroid(patch,REFS[k][1])['mean128']
        for mode in VERSIONS:
            dest=folder(k,mode.removesuffix('_fit'))
            light=LAYOUT[i]
            tag='angle'+str(REFERENCES[k]['yaw']) if turn else 'front'
            path=dest/('fit_'+light if mode.endswith('_fit') else light)/(tag+'.png')
            pin=read_json(dest/('lighting.json' if mode.endswith('_fit') else 'capture.json'))['views'][light]['frames'][tag]['png']
            require(digest(path)==pin,'Unregistered shot')
            img=rgb(path)
            values=row[mode]=sample(img,OBLIQUE[k] if turn else (512,y),ipd,turn)
            if not i:
                values['glint']=centroid(img,[[x,y],[1024-x,y]])['mean128']
                values['glint_error']=float(np.linalg.norm(np.subtract(values['glint'],ref['glint'])))
        history=baseline['views'][name]
        require(history['reference']==ref and history['styled']==row['prior'] and history['styled_fit']==row['prior_fit'],'Lost matched V15.10 baseline')
    scores={}
    for mode in VERSIONS:
        scores[mode]={}
        for region in ('hair','cheek','orbit'):
            block=scores[mode][region]={}
            for label in table['front']['reference'][region]:
                block[label]=float(np.mean([abs(r['reference'][region][label]-r[mode][region][label])
                                            for r in table.values() if label in r['reference'][region]]))
    return dict(views=table,scores=scores,reference=baseline['reference'])


def run(write=False):
    from face_v1511_capture import PLAN
    require(digest(OLD_ROOT/'scores.json')==PLAN['scores'],'Changed V15.10 comparison')
    actors={k:compare(k) for k in ACTORS}
    save(ROOT/'scores.json',dict(actors=actors,previous=digest(OLD_ROOT/'scores.json'),
        protocol=read_json(OLD_ROOT/'scores.json')['protocol']),write)
    for k,data in actors.items():
        for m,values in data['scores'].items():
            print(k,m,[(name,round(row['mean'],3),round(row['detail'],3)) for name,row in values.items()],
                  round(data['views']['front'][m]['glint_error'],3))
    return actors


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
