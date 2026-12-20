"""A local research demo of two synthetic actors. Fixed whitelist, no samples or executable."""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile,ZipInfo,ZIP_STORED

from bake import WORK,call
from face_v10 import save
from mv_measure import digest,read_json
from verify import require

FILES=('entities.age3d.at','stage.age3d.at','full.af9','medium-patch.af9')
ACTORS=('f1','m1')


def demo(work,write=False):
    lab=work/'face-v10-lab'
    exe=lab/'runtime/age-asset.exe'
    sources={k+'/'+f:lab/'runtime'/k/'source'/f for k in ACTORS for f in FILES}
    archive=work/'AGE-Face-10-local.zip'
    if write and not archive.exists():
        with ZipFile(archive,'x',compression=ZIP_STORED) as z:
            for name,path in sources.items():
                z.writestr(ZipInfo(name),path.read_bytes())
    evidence=dict(archive=digest(archive),renderer=digest(exe),frames={},files={},bytes=archive.stat().st_size)
    with TemporaryDirectory(dir=lab) as tmp, ZipFile(archive) as z:
        require(z.namelist()==list(sources),'Unexpected archive content')
        for name,path in sources.items():
            f=Path(tmp)/name
            f.parent.mkdir(exist_ok=True)
            f.write_bytes(z.read(name))
            require(digest(f)==digest(path),'Archive drift '+name)
            evidence['files'][name]=digest(f)
        for key in ACTORS:
            folder=Path(tmp)/key
            test=call(exe,folder,'check',FILES[0],folder/'test','--ssaa',2)
            prior=read_json(lab/'runtime'/key/'runtime.json')
            require(test['passed'] and len(test['shots'])==len(prior['shots'])==6,'Archive playback failed')
            for shot,ref in zip(test['shots'],prior['shots']):
                out=folder/'test'/shot['file']
                require(shot['name']==ref['name'] and digest(out)==ref['sha256']
                        and shot['lod'][key][0]['level']==ref['level'],'Frame mismatch '+shot['name'])
                evidence['frames'][key+'/'+shot['file']]=digest(out)
    save(lab/'archive.json',evidence,write)
    print(archive,evidence['bytes'],len(evidence['frames']),'frames matched')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    demo(args.work.resolve(),args.write)
