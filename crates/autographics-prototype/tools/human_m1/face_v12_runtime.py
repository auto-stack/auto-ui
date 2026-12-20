"""Bake and replay the two synthetic V12 actors as a standalone local AF9 demo.

Run with --write to build missing results, with --replay to repeat the 48
native captures, or without flags to verify records and replay the actual ZIP.
"""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile,ZipInfo,ZIP_STORED

from bake import WORK,atom,call
from face_v9_size import pack,unpack
from face_v9_surface_review import record
from face_v10 import save
from face_v10_runtime import KEYS,scene,stats,verify_result
from face_v10_runtime_review import PAGE,rejection_checks
from face_v11_runtime import BEATS,TARGETS,contacts,face_rows
from mv_measure import digest,read_json
from nose_v5_mesh import parse
from pack_face_v10 import ACTORS,FILES
from verify import require


def atlas(blob):
    doc,buf=parse(blob)
    values=[]
    for image in doc['images']:
        view=doc['bufferViews'][image['bufferView']]
        i=view['byteOffset']
        values.append(sha256(buf[i:i+view['byteLength']]).hexdigest())
    return values


def models(source,k,version=12):
    if version==12:
        from face_v12_hair import bake
    elif version==13:
        from face_v13_hair import bake
    elif version==14:
        from face_v14_hair import bake
    else:
        raise ValueError('Unknown portrait release')
    manifest=read_json(source/'build.json')
    def get(mode):
        glb=source/mode/(k+'.glb')
        require(digest(glb)==manifest['assets'][mode]['sha256'],f'Stale V{version} '+mode)
        return glb.read_bytes()
    full,bare=get('styled'),get('bare')
    low,recipe=bake(bare,k,level='medium')
    levels=[stats(full),stats(low)]
    require(all(row['targets']==list(TARGETS) for row in levels),f'Invalid V{version} animation')
    require(levels[0]['triangles']>levels[1]['triangles'] and atlas(full)==atlas(low),
            f'V{version} LOD mesh or texture drift')
    # V11 and V12 use the same 13 channels and 59 contact samples. Confirm
    # the two tiers preserve the face, all targets, indices and clip samplers.
    face_rows(bare,full)
    face_rows(bare,low)
    hair=manifest['hair']
    require(hair['version']==version and hair['level']=='full' and hair['config']==recipe['config']
            and levels[0]['vertices']-levels[1]['vertices']==hair['vertices']-recipe['vertices']
            and levels[0]['triangles']-levels[1]['triangles']==hair['triangles']-recipe['triangles'],
            f'V{version} groom mismatch')
    return (full,low),levels,recipe


def scenes(work,k):
    rig,center=scene(work,k,10)
    for shot,t in zip(rig['shots'][2:],BEATS.values(),strict=True):
        shot['time']=t
    band=dict(source='medium.af9',distance=2.,hysteresis=.08,center=center)
    modes=dict(full=dict(source='full.glb'),medium=dict(source='medium.glb'),
               auto=dict(source='full.af9',lod=band),
               patch=dict(source='full.af9',lod=dict(band,source='medium-patch.af9',base='full.af9')))
    for name,asset in modes.items():
        doc=deepcopy(rig)
        doc['entities'][1]['asset']=asset
        yield name,doc


def actor(work,k,write,replay,version=12):
    lab=work/f'face-v{version}-lab'
    exe=lab/'runtime/age-asset.exe'
    source=lab/'actors'/k
    out=lab/'runtime'/k
    spec=read_json(Path(__file__).with_name(f'face_v{version}.at'))
    require(digest(exe)==spec[f'age{version}_sha256'] and
            digest(source/'styled/stage.age3d.at')==spec['stage_sha256'],f'V{version} runtime drift')
    (full,low),levels,recipe=models(source,k,version)
    save(out/'medium-hair.json',recipe,write)
    for name,blob,info in zip(KEYS,(full,low),levels):
        record(out/(name+'.glb'),blob,write)
        af9=out/(name+'.af9')
        if write and not af9.exists():
            record(af9,pack(blob),True)
        require(unpack(af9.read_bytes())==blob,'Independent AF9 mismatch')
        info.update(af9_bytes=af9.stat().st_size,af9_sha256=digest(af9))
    patch=out/'medium-patch.af9'
    if write and not patch.exists():
        record(patch,pack(low,full),True)
    require(unpack(patch.read_bytes(),full)==low,'Delta AF9 mismatch')
    stage='stage.age3d.at'
    record(out/stage,(source/'styled'/stage).read_bytes(),write)
    for name,doc in scenes(work,k):
        world=name+'.age3d.at'
        if write and not (out/world).exists():
            atom(exe,out,name,doc)
        require(read_json(out/(name+'.json'))==doc,'Unexpected LOD rig')
        if write and not (out/name/'report.json').exists():
            call(exe,out,'check',world,out/name,'--ssaa',2)
        run=read_json(out/name/'report.json')
        require(run['passed'] and run['ssaa']==2 and run['size']==[1024,1024] and
                len(run['shots'])==6,f'V{version} native capture failed')
        print(k,name,run['backend'],len(run['shots']),flush=True)
    for cmd,src,dst in [('bundle','auto','bundle'),('atomize','patch','source')]:
        if write and not (out/dst).exists():
            call(exe,out,cmd,src+'.age3d.at',dst)
    verify_result(work,exe,k,out,levels,write=write and not (out/'runtime.json').exists(),replay=replay)
    require(read_json(out/'runtime.json')['levels']==levels,'Unexpected LOD payload sizes')
    contacts(work,out,k,write)


def archive(work,write,version=12):
    lab=work/f'face-v{version}-lab'
    root=lab/'runtime'
    exe=root/'age-asset.exe'
    path=work/f'AGE-Face-{version}-local.zip'
    # Deliberately avoid walking the lab. No reference images, scans, models
    # from other subjects, development binaries or optional dependencies.
    members={k+'/'+f:root/k/'source'/f for k in ACTORS for f in FILES}
    if write and not path.exists():
        with ZipFile(path,'x',compression=ZIP_STORED) as z:
            for name,file in members.items():
                z.writestr(ZipInfo(name),file.read_bytes())
    proof=dict(archive=digest(path),bytes=path.stat().st_size,renderer=digest(exe),files={},frames={})
    with TemporaryDirectory(dir=lab) as tmp,ZipFile(path) as z:
        require(z.namelist()==list(members),f'Unexpected V{version} archive contents')
        for name,file in members.items():
            dest=Path(tmp)/name
            dest.parent.mkdir(exist_ok=True)
            dest.write_bytes(z.read(name))
            require(digest(dest)==digest(file),'Archive member changed '+name)
            proof['files'][name]=digest(dest)
        for k in ACTORS:
            where=Path(tmp)/k
            run=call(exe,where,'check',FILES[0],where/'test','--ssaa',2)
            prior=read_json(root/k/'runtime.json')
            require(run['passed'] and run['ssaa']==2 and prior['renderer']==proof['renderer']
                    and len(run['shots'])==len(prior['shots'])==6,f'V{version} archive playback failed')
            for shot,ref in zip(run['shots'],prior['shots']):
                checksum=digest(where/'test'/shot['file'])
                require(shot['name']==ref['name'] and checksum==ref['sha256']
                        and shot['lod'][k][0]['level']==ref['level'],f'V{version} archive replay drift')
                proof['frames'][k+'/'+shot['file']]=checksum
    require(len(proof['frames'])==12,'Missing archive shots')
    save(lab/'archive.json',proof,write)
    print(path,proof['bytes'],len(proof['frames']),'frames matched')


def review(work,write,version=12):
    root=work/f'face-v{version}-lab/runtime'
    data={}
    for k in ACTORS:
        out=root/k
        stats=read_json(out/'runtime.json')
        checks=read_json(out/'contacts.json')
        require(stats['levels'][0]['sha256']==checks['full'] and
                stats['levels'][1]['sha256']==checks['medium'] and checks['times']==59 and
                checks['oral']['pairs']==checks['orbital']['skin_crossings']==0,
                f'V{version} contact regression')
        for name,medium in [('auto','medium.af9'),('patch','medium-patch.af9')]:
            stats[name+'_disk']=sum((out/f).stat().st_size for f in
                ('full.af9',medium,'stage.age3d.at',name+'.age3d.at'))
        stats['orbital_pairs']=checks['orbital']['pairs']
        data[k]=stats
    # Reuse the matching V10 distance labels, bookmarks and keyboard controls.
    changes=[
        ('AGE HUMAN　 /　10',f'AGE HUMAN　 /　{version}'),
        ('原生压缩与自动分级',f'V{version} 发型双档实机复评'),
        ('<a id="file">',f'<nav><a href="../../AGE-Face-{version}-local.zip">本地双人包 ↗</a>'
         '<a href="../archive.json">解包验证 ↗</a><a href="../hair/index.html">发型对照 ↗</a></nav><a id="file">'),
        ('中档模型保留下牙与眼部材质，减少毛发与面部加密点。',
         '中档降低发束、碎发和发髻的采样密度。两档的脸部顶点、蒙皮、动画、贴图及口眼接触记录一致。'),
        ("'远景','返回阈值带','近景恢复','再次离开'",
         "'远景 · 左嘴角','回程 · 右嘴角','近景 · 提上唇','远景 · 降下唇'"),
        ("' 路形变。';",
         "' 路形变。59 个采样时刻均无口区相交和眼周皮肤自交。计入附件后，眼周相交峰值为 '+fmt(d.orbital_pairs)+' 对。';"),
        ('本机 AGE 运行验证。','本机双人包仅含 F1 与 M1 的 AF9、差量补丁、Atom 场景及舞台，需配套 AGE 运行。')
    ]
    html=PAGE
    for old,new in changes:
        require(old in html,'Runtime template drift '+old)
        html=html.replace(old,new)
    html=html.replace('__DATA__',json.dumps(data,ensure_ascii=True,allow_nan=False))
    record(root/'index.html',html.encode('utf8'),write)
    print(root/'index.html')


def main(version=12):
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    args=cli.parse_args()
    work=args.work.resolve()
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs=[pool.submit(actor,work,k,args.write,args.replay,version) for k in ACTORS]
        for job in jobs:
            job.result()
    archive(work,args.write,version)
    review(work,args.write,version)
    root=work/f'face-v{version}-lab/runtime'
    rejection_checks(root/'age-asset.exe',root)


if __name__=='__main__':
    main()
