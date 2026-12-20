"""Re-evaluate V12 and V13 against the locked V11 frame, all eight controls."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from bake import WORK
from face_v12_measure import measure
from face_v13 import ACTORS,MODES,inputs
from mv_measure import read_json


def compare(work,k,write):
    prior=inputs(work,k)
    frozen=read_json(prior/'measurement.json')
    measure(work/'face-v13-lab/actors'/k,work,k,write,MODES,
            {'old':['styled12'],'shape':[],'bare':['groom12','styled']},['geometry','eyes'],frozen)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs=[pool.submit(compare,args.work.resolve(),k,args.write) for k in ACTORS]
        for job in jobs:
            job.result()
