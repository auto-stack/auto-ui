"""Offline review for the real V11 two-tier captures, archive and contact audit."""
from argparse import ArgumentParser
from pathlib import Path
import json

from bake import WORK
from face_v9_surface_review import record
from face_v10_runtime import verify_result
from face_v10_runtime_review import PAGE,rejection_checks
from face_v11 import ACTORS,TARGETS,BEATS
from mv_measure import digest,read_json
from verify import require


def review(work,write):
    lab=work/'face-v11-lab'
    root=lab/'runtime'
    exe=root/'age-asset.exe'
    pack=work/'AGE-Face-11-local.zip'
    manifest=read_json(lab/'archive.json')
    require(manifest['archive']==digest(pack) and manifest['renderer']==digest(exe)
            and len(manifest['frames'])==12,'Archive evidence changed')
    data={}
    for k in ACTORS:
        out=root/k
        verify_result(work,exe,k,out)
        stats=read_json(out/'runtime.json')
        high,low=stats['levels']
        checks=read_json(out/'contacts.json')
        require(checks['full']==high['sha256']==digest(lab/'actors'/k/'styled'/(k+'.glb'))
                and checks['medium']==low['sha256'] and checks['times']==59
                and high['targets']==low['targets']==checks['targets']==list(TARGETS)
                and checks['oral']['pairs']==checks['orbital']['skin_crossings']==0,
                'Contact evidence does not describe the runtime assets')
        rig=read_json(out/'auto.json')
        require([s['time'] for s in rig['shots'][2:]]==list(BEATS.values()),'V11 beats missing')
        for shot in stats['shots']:
            frame=k+'/'+shot['name']+'.png'
            require(manifest['frames'][frame]==shot['sha256'],'Archive shot mismatch')
        for name,medium in [('auto','medium.af9'),('patch','medium-patch.af9')]:
            stats[name+'_disk']=sum((out/f).stat().st_size for f in
                ('full.af9',medium,'stage.age3d.at',name+'.age3d.at'))
        stats['orbital_pairs']=checks['orbital']['pairs']
        data[k]=stats
    # Keep the V10 keyboard navigation, image links and hash bookmarks.
    changes=[
        ('AGE HUMAN　 /　10','AGE HUMAN　 /　11'),
        ('原生压缩与自动分级','V11 双档实机复评'),
        ('<a id="file">','<nav><a href="../../AGE-Face-11-local.zip">本地双人包 ↗</a>'
         '<a href="../archive.json">解包验证 ↗</a></nav><a id="file">'),
        ('中档模型保留下牙与眼部材质，减少毛发与面部加密点。',
         '中档精简发丝与发束，完整保留口眼加密网格。两档的口眼接触检测逐项一致。'),
        ("'远景','返回阈值带','近景恢复','再次离开'",
         "'远景 · 左嘴角','回程 · 右嘴角','近景 · 提上唇','远景 · 降下唇'"),
        ("' 路形变。';",
         "' 路形变。59 个采样时刻均无口区相交和眼周皮肤自交。眼周含附件的相交峰值为 '+fmt(d.orbital_pairs)+' 对。';"),
        ('本机 AGE 运行验证。','本机 AGE 运行验证。下载包只含两名角色的 AF9、差量补丁、Atom 场景与舞台，需配套 AGE 运行。')
    ]
    html=PAGE
    for old,new in changes:
        require(old in html,'Runtime template drift '+old)
        html=html.replace(old,new)
    html=html.replace('__DATA__',json.dumps(data,ensure_ascii=True,allow_nan=False))
    path=root/'index.html'
    record(path,html.encode('utf8'),write)
    print(path)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--check-errors',action='store_true')
    args=cli.parse_args()
    work=args.work.resolve()
    review(work,args.write)
    if args.check_errors:
        root=work/'face-v11-lab/runtime'
        rejection_checks(root/'age-asset.exe',root)
