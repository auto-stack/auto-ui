"""Additional 8 + 6 paired subjects after fixing V15.6. No downloads, exclusions or tuning."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK
from face_v10 import save
from face_v10_blind_data import LAB,load as historical
from face_v10_blind_confirm import collection
from face_v156_motion import GROUPS,BANK,geometry,load,score,window
from face_v156_shell import safe_field
from mv_measure import digest
from verify import require

LOCK={'shell':'6607864e5ebcedd69e417eac2fbce24e8660c5d0bf11927bb5d98405ec26a534',
      'motion':'5cdb53919a57e29612638942ccf4fc2b907107f4b1ec42efea756892d42a8e8b',
      'bank':'192014c28eaf00723821fa17e5c84dd1feb0334e23dba77790b51eb6f100e13f'}


def run(write=False):
    for mod in ('motion','shell'):
        src=Path(__file__).with_name('face_v156_'+mod+'.py')
        require(sha256(src.read_bytes().replace(b'\r\n',b'\n')).hexdigest()==LOCK[mod],'Changed solver')
    require(digest(BANK/'au12.npz')==LOCK['bank'],'Updated predictor')
    g=geometry()
    first,f=historical(WORK,LAB,'blind')
    second=collection(WORK,LAB)
    require(len(first)==8 and len(second)==6 and np.array_equal(g['faces'],f)
            and not set(first)&set(second) and not (set(first)|set(second))&set(GROUPS['train']+GROUPS['test']),
            'Unexpected historical split')
    test={k:(v['au0'],v['au12'],f,None) for k,v in {**first,**second}.items()}
    bounds=[]
    def process(p,f,raw):
        x,info=safe_field(p,f,raw)
        bounds.append(info)
        return x,info
    result=score(g,load(),test,window(g['mean']),process)
    result.update(bounds=dict(zip(test,bounds)),lock=LOCK,first=list(first),second=list(second),
        protocol='14 previously used V10 cases. Same masked AU12 metric as the V6 split. '
                 'Excluded from V15.6 training and calibration. No new acquisition or external blind claim.')
    save(BANK/'confirmation.json',result,write)
    for key,row in result['summary'].items():
        print(key,row,sum(v[key]['filtered']<v[key]['mean'] for v in result['by_subject'].values()))


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
