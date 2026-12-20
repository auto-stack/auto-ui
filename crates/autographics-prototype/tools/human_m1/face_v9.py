"""Local V9 pipeline. Default verifies existing evidence, --build creates a new lab."""
from argparse import ArgumentParser
from pathlib import Path
import subprocess
import sys

from bake import WORK
from face_v6_views import KEYS
from face_v9_inputs import ACTORS
from mv_measure import read_json,digest
from verify import require


def run(work,build=False,replay=False):
    lab=work/'face-v9-lab'
    v8=work/'face-v8-review'
    exe=work/'nose-v4-work'/'age-asset.exe'
    here=Path(__file__).resolve().parent
    require(digest(exe)==read_json(v8/'report.json')['renderer_sha256'],'AGE must match frozen V8 build')
    if build:
        require(not lab.exists() and not (work/'AGE-Face-09.zip').exists(),'Build in a fresh study directory')
    flag=['--write'] if build else []
    gpu=['--exe',exe]
    def invoke(name,*args):
        script=here/('face_v9_'+name+'.py' if name!='pack' else 'pack_face_v9.py')
        print('==',script.name,*map(str,args),flush=True)
        subprocess.run([sys.executable,'-B',str(script),*map(str,args)],check=True)
    def step(name,*args):
        invoke(name,'--work',work,*args,*flag)
    def camera(name,*args):
        step(name,*gpu,*args,*(['--replay'] if replay else []))
    if build or replay:
        step('inputs')
        step('model')
        step('capture',*gpu)
        step('capture','--contacts')
        step('measure')
        camera('camera')
        if build:
            step('surface_review',*gpu,'--assets-only')
        step('surface_check')
        step('surface_review',*gpu)
        for option in [[],['--native']]:
            step('look',*option)
            step('look',*option,'--contacts')
            camera('camera_final',*option)
        step('lights')
    sizes=lab/'size'
    if build:
        def capture(key,group,source=None):
            args=[] if source is None else ['--source',source]
            invoke('size_check','--key',key,'--review',v8,'--bases',sizes/'base',
                   '--out',sizes/group/key,*gpu,*args)
        for key in KEYS:
            capture(key,'base')
            capture(key,'surface',lab/'surface/after'/(key+'.glb'))
        for pose,key in ACTORS.items():
            for name in ('fit','look','native'):
                capture(key,name,lab/name/pose/(key+'.glb'))
        invoke('size_identity','--work',work,*gpu)
    for variants in [[],['--surface'],['--look'],['--native']]:
        invoke('size_review','--folder',sizes,*variants,*(['--standalone'] if variants else []),*flag)
    if build or replay:
        invoke('pack','--work',work,*gpu,*([] if build else ['--verify']))
    step('review')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--build',action='store_true',help='New study using the frozen V4 and V8 sources')
    mode.add_argument('--replay',action='store_true',help='Repeat fitting, checks, calibrated captures and ZIP playback')
    args=cli.parse_args()
    run(args.work.resolve(),args.build,args.replay)
