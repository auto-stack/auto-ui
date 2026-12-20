"""Render targets, training mean motions and kernel reconstructions on independent IDs."""
from argparse import ArgumentParser

import numpy as np
from bake import WORK,write_json
from face_v6_stats import align
from face_v10_blind import ACTIONS,charts,guide_rows
from face_v10_blind_data import LAB,load,protocol
from face_v10_blind_confirm import collection,freeze
from face_v10_blind_explore import kernel,rms
from face_v10_blind_render import capture,ANGLES
from mv_measure import read_json,digest
from verify import require


def run(work,lab,write=False):
    exe=work/'nose-v4-work/age-asset.exe'
    studio=work/'face-v8-review/after'
    require(digest(exe)==read_json(lab/'frames.json')['renderer_sha256'],'Renderer drift')
    cfg=freeze(lab)
    results=read_json(lab/'confirm.json')
    _,f=load(work,lab,'train')
    raw=collection(work,lab)
    with np.load(lab/'basis.npz',allow_pickle=False) as archive:
        params=dict(archive)
    m=params['template']
    guides,regions=charts(m,params['stable'],guide_rows(m),protocol()['motion']['guide_exclusion_mm'])
    held=regions['all']
    frames={}
    for action in ACTIONS:
        row=cfg['settings'][action]
        w=kernel(m,guides,row['length'],row['ridge'])
        prior=params[action+'_mu']
        center=prior*row['prior']
        for i,(key,g) in enumerate(raw.items()):
            neutral,truth=align(g['au0'],g[action],m,params['stable'])
            predicted=center+w@(truth[guides]-center[guides])
            score=rms((truth-predicted)[None,held],params['area'][held])[0]
            require(abs(score-results['actions'][action]['all']['individual']['fit'][i])<1.e-8,'Scoring mismatch')
            for phase,d in [('scan',truth),('prior',prior),('prediction',predicted)]:
                name=key+'/'+action+'/'+phase
                frames[name]=capture(lab/'renders'/name,studio,exe,neutral+d,f,write)
            print(key,action,round(score,3),flush=True)
    data=dict(frames=frames,shots=len(frames)*len(ANGLES),renderer_sha256=digest(exe),
              scores=digest(lab/'confirm.json'))
    file=lab/'confirm-frames.json'
    if write:
        write_json(file,data)
    require(read_json(file)==data,'Independent frame drift')
    print(data['shots'],'independent AGE frames verified')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    run(WORK,LAB,args.write)
