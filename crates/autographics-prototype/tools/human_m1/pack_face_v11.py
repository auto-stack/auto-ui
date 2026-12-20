"""Create the two-actor V11 local Atom demo and replay from a clean folder."""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile,ZipInfo,ZIP_STORED

from bake import WORK,call
from face_v10 import save
from face_v11 import ACTORS
from mv_measure import digest,read_json
from pack_face_v10 import FILES
from verify import require


def demo(work,write=False):
    lab=work/'face-v11-lab'
    root=lab/'runtime'
    exe=root/'age-asset.exe'
    sources={k+'/'+f:root/k/'source'/f for k in ACTORS for f in FILES}
    archive=work/'AGE-Face-11-local.zip'
    if write and not archive.exists():
        with ZipFile(archive,'x',compression=ZIP_STORED) as z:
            for name,path in sources.items():
                z.writestr(ZipInfo(name),path.read_bytes())
    proof=dict(archive=digest(archive),bytes=archive.stat().st_size,renderer=digest(exe),files={},frames={})
    # Reopen the actual zip. Only the reviewed asset list is allowed inside.
    with TemporaryDirectory(dir=lab) as tmp, ZipFile(archive) as z:
        require(z.namelist()==list(sources),'Unexpected V11 archive content')
        for name,path in sources.items():
            file=Path(tmp)/name
            file.parent.mkdir(exist_ok=True)
            file.write_bytes(z.read(name))
            require(digest(file)==digest(path),'Changed archive member '+name)
            proof['files'][name]=digest(file)
        for key in ACTORS:
            where=Path(tmp)/key
            run=call(exe,where,'check',FILES[0],where/'test','--ssaa',2)
            prior=read_json(root/key/'runtime.json')
            require(run['passed'] and run['ssaa']==2 and prior['renderer']==proof['renderer']
                    and len(run['shots'])==len(prior['shots'])==6,'V11 archive playback failed')
            for shot,ref in zip(run['shots'],prior['shots']):
                checksum=digest(where/'test'/shot['file'])
                require(shot['name']==ref['name'] and checksum==ref['sha256']
                        and shot['lod'][key][0]['level']==ref['level'],'V11 archive replay drift')
                proof['frames'][key+'/'+shot['file']]=checksum
    require(len(proof['frames'])==12,'Missing archive shots')
    save(lab/'archive.json',proof,write)
    print(archive,proof['bytes'],len(proof['frames']),'frames matched')


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    demo(args.work.resolve(),args.write)
