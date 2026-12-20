"""Verify V4 inputs or materialize them from local HSRD-100 distribution ZIPs."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile
import json

from verify import require

SOURCE=Path(__file__).with_name("calibration")


def read_member(archive,metadata):
    member=metadata["member"]
    if member:
        with ZipFile(archive) as z:
            return z.read(member)
    lo,hi=metadata["range"].split("-")
    with archive.open("rb") as f:
        if lo:
            f.seek(int(lo))
            return f.read(int(hi)-int(lo)+1)
        f.seek(-int(hi),2)
        return f.read()


def ensure(file,data):
    if not file.exists():
        file.parent.mkdir(parents=True,exist_ok=True)
        with file.open("xb") as f:
            f.write(data)
    require(file.read_bytes()==data,f"Existing file differs: {file}")


def run(root,archives=None):
    for case in ("hsr0028","hsr0081"):
        first=case=="hsr0028"
        source=SOURCE/case
        folder=root if first else root/case
        for name in ("inventory.json","observations.at"):
            if archives is not None:
                ensure(folder/name,(source/name).read_bytes())
            else:
                require((folder/name).read_bytes()==(source/name).read_bytes(),f"Changed {name}")
        manifest=json.loads((source/"inventory.json").read_bytes())
        for name,record in manifest["files"].items():
            archive=record["source"].rsplit("/",1)[-1]
            require(Path(name).name==name and Path(archive).name==archive,"Unexpected inventory path")
            out=root.parent/"nose-donors"/name if first and name.endswith(".first") else folder/name
            if not out.exists() and archives is not None:
                data=read_member(archives/archive,record)
                require(sha256(data).hexdigest()==record["sha256"],f"Unexpected source: {archive}")
                ensure(out,data)
            require(sha256(out.read_bytes()).hexdigest()==record["sha256"],f"Unexpected input: {out}")
        print(manifest["pose"],len(manifest["files"]),"verified")


if __name__=="__main__":
    parser=ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--archives",type=Path,help="Folder with the six original local ZIP files")
    args=parser.parse_args()
    run(args.root,args.archives)
