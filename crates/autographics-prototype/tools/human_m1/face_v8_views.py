"""Re-capture V7 still and motion baselines on the original AGE cameras."""
from argparse import ArgumentParser
from pathlib import Path

from bake import AGE,write_json
from face_v6_views import KEYS,MOTION,copy,pair,performance
from mv_measure import digest,read_json
from nose_views import CENTRES,VIEWS,render
from nose_studies import capture
from verify import require


def baseline(root,exe,verify_only=False):
    source=root.parent/"face-v7-review"
    report=read_json(source/"report.json")
    require(report["version"]==7 and report["renderer_sha256"]==digest(exe),"Expected V7 AGE executable")
    frozen=report["files_sha256"]
    if not verify_only:
        root.mkdir(exist_ok=True)
    record={}
    for key in KEYS:
        actor,before=pair(root,key)
        _,old=pair(source,key,True)
        ref=("refs/" if key in CENTRES else "studies/")+key+".png"
        glb=old/(key+".glb")
        for file in (glb,source/ref):
            require(digest(file)==frozen[file.relative_to(source).as_posix()],"Changed V7 source")
        if not verify_only:
            copy(source/ref,root/ref)
        require(digest(source/ref)==digest(root/ref),f"{key}: reference drift")
        if not verify_only and not (before/key/"report.json").exists():
            if key in CENTRES:
                render(root,key,"before",exe,previous=source)
            else:
                capture(root,before,key,actor,glb.read_bytes(),exe)
        require(digest(glb)==digest(before/glb.name),"V7 mesh drift")
        def confirm(src,dest,names):
            values={}
            for name in names:
                file=src/key/(name+".png")
                stamp=frozen[file.relative_to(source).as_posix()]
                require(digest(file)==stamp==digest(dest/key/file.name),f"{key}/{name}: V7 frame changed")
                values[name]=stamp
            for name in (key+".age3d.at","stage.age3d.at"):
                require(digest(src/name)==digest(dest/name)==frozen[(src/name).relative_to(source).as_posix()],
                        f"{key}: V7 scene changed")
            return values
        images=confirm(old,before,VIEWS if key in CENTRES else VIEWS[:6])
        motion={}
        if key in CENTRES:
            if not verify_only:
                performance(root,key,False,exe)
            motion=confirm(source/"motion/after",root/"motion/before",MOTION)
        record[key]=dict(model=digest(glb),frames=images,motion=motion,reference=digest(root/ref))
        print(key,len(images),len(motion),"original V7 still / motion frames identical",flush=True)
    dest=root/"baseline.json"
    if not verify_only and not dest.exists():
        write_json(dest,record)
    require(read_json(dest)==record,"Changed V7 baseline")


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    args=cli.parse_args()
    baseline(args.root.resolve(),args.exe.resolve())
