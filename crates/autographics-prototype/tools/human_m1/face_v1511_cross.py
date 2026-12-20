"""Matched-task folds before retargeting. No evaluation poses enter the library."""
from argparse import ArgumentParser
import numpy as np

from face_v10 import save
from face_v159_sequence import read as smiles,errors
from face_v159_source import subjects as smiling
from face_v1510_base import read
from face_v1510_source import entry
from face_v1511_balance import CFG,PEERS,infer
from face_v1511 import ROOT
from verify import require


def folds():
    for a,b in [('speech_a','speech_b'),('gaze_a','gaze_b')]:
        yield read,entry(a)['action'],{k:entry(k)['subject'] for k in (a,b)}
    yield smiles,'E009_Smile_Mouth_Open',{k:k for k in smiling()}


def run(write=False):
    report=[]
    for reader,task,ids in folds():
        data={k:reader(k,False) for k in ids}
        for key,subject in ids.items():
            _,tri,_,d=data[key]
            train=[k for k in ids if k!=key]
            require(len(set(ids.values()))==len(ids) and all(ids[s]!=subject for s in train),
                    'Identity in both sets')
            other=[]
            for s in train:
                _,f,_,ref=data[s]
                require(np.array_equal(tri,f) and (reader is smiles or entry(s)['action']==task),'Mismatched task')
                other.append(ref['aligned']-ref['base'])
            obs=d['ids']
            require(not d['masks']['face'][obs].any() and len(obs)==112,'Invalid spatial split')
            measured=d['aligned'][:,obs]-d['base'][obs]
            results={}
            for name,donors in [('local',[]),('transfer',other)]:
                estimated=infer(d['base'],tri,obs,measured,donors)
                results[name]=errors(d['aligned'],estimated+d['base'],d['masks'],d['times'])
            report.append(dict(key=key,subject=subject,task=task,train=[ids[s] for s in train],count=len(measured),
                               samples=len(obs),held={name:int(m.sum()) for name,m in d['masks'].items()},
                               scores=results))
            print(key,subject,[round(v['face']['mae'],4) for v in results.values()],flush=True)
    require(len(report)==7,'Missing fold')
    save(ROOT/'cross.json',dict(folds=report,config=CFG,
        protocol='Leave one person out per task. The withheld person provides neutral, rigid alignment and '
        '112 measurements. Same spatial holdout as V15.9. Local biharmonic vs other-person ridge prior '
        'plus identical residual. E009 is a separate reference cohort, not E010 or a training input '
        'for the smile actor. No time correspondence assumed.'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
