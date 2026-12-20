"""Frozen V9 synthetic review only. Reopen, extract, hash-check, and replay on AGE."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile,ZipInfo,ZIP_DEFLATED

from bake import AGE,WORK,call
from face_v6_views import pair
from face_v8_whole import ANGLES
from mv_measure import digest,read_json
from pack_face_v8 import check_capture
from verify import require


KEYS=('f1','m1','a','b','c')
PHASES=('before','after')
# These are deliberately versioned release manifests. Their hash chains cover
# the synthetic GLBs, the executable, and the exact V8 and V9 portrait PNGs.
# Arbitrary changes to a local report cannot introduce another fitted person.
V8='3bc9abf1fc04c8b6b1b63f8847607eddf5b3af3eca01f081eec8025328c6defd'
V9='64921d39a3d5f9171c0d7cf4bdd5faeb4e9c6af0f4a51515c999be831b2b0e1c'
PAGE='3dd9ef883caf9e5c7f1253ff854ca355b6ce92a95967f9967393bf8a3725dba9'
CREDIT='8ad06a80d804d67661a19906ad4d60e1e6bbf1770493af2710316092b1a30c62'
NOTICE='893e000430b1d32e09aab7ff42d9c32200694f8387dd2f4cca85b053dd006afb'

README=r"""# AGE Human · 面部 V9 合成角色复评

完整解压，再离线打开 whole.html。可切换五组角色与六个视角或表情。点图联动放大，拖动平移，Esc 复位。测点开关显示分区、轮廓或表情采样范围。

- F1、M1 对应两名成年合成角色。A 沿用 F1，B 和 C 沿用 M1 的整脸参考。三种鼻型没有各自独立的整脸目标。
- 静态视图并列显示原始 AI 灰模、V8 实机、V9 实机。正面和斜面以脸宽为标尺，侧面以头高为标尺。误差变化取 V9 减 V8，负数表示改善。斜面存在机位差异。
- 微笑、张口、眨眼只比较实机和各版中性帧。对照图均为独立 AGE 渲染，无真人拟合任务的照片、扫描、身份参数或结果。
- V9 新增沿眼角倾角和唇峰走向的支撑环、眉毛纤维、角膜隆起及预计算正视虹膜折射。运行时高光仍由 AGE 材质产生。正视预计算无法完全还原侧视折射。
- whole.json 包含五组整脸量测。surface.json 记录 V9 网格、体积、渲染器与场景。contacts.json 记录接触检测。附件之间允许眉丝重叠、睫毛根部插入及眼球与眼睑相接。采样无法证明任意时刻没有可见穿透。

## Windows x64 实机回看

在解压目录打开 PowerShell。before 为 V8，after 为 V9。可以换用 f1、m1、a、b 或 c。用 Tab 切换镜头，Esc 退出。

    .\age-asset.exe view before/f1_whole.age3d.at
    .\age-asset.exe view after/f1_whole.age3d.at
    .\age-asset.exe view after/m1_whole.age3d.at
    .\age-asset.exe view after/a_whole.age3d.at

以下命令将六张新渲染结果写到新目录，与归档的原图逐一对比。

    .\age-asset.exe check after/f1_whole.age3d.at replay/f1 --baseline whole/after/f1 --ssaa 2

包内包含 10 个场景、60 帧基准。SHA256SUMS.txt 记录除清单自身之外的所有文件。来源、授权和研究限制见 CREDITS.md、NOTICES.md。本包限内部复评。
"""

CHANGES="""# AGE Human M1 · Face V9 synthetic review

AGE adapted the five synthetic V8 character GLBs. Changes include periocular
and vermilion support loops, refraction precomputed for the frontal view,
procedural brow fibres, adjusted eyelid and lip motion, regional optics,
and newly rendered synthetic portraits. The single adult comparison plate
is synthetic. Prior licences and use restrictions remain in effect.
This archive excludes the separate V9 real-person fitting study, including
all fitting outputs, calibrated measurements, photos and scan geometry.
The V8 and earlier notices below describe their original releases.

"""


def listed():
    names={'README.md','CREDITS.md','NOTICES.md','age-asset.exe','whole.html','whole.json',
           'surface.json','contacts.json','refs/adult-face.png','SHA256SUMS.txt'}
    for phase in PHASES:
        names.add(phase+'/stage.age3d.at')
        for k in KEYS:
            names.add(phase+'/'+k+'.glb')
            names.add(phase+'/'+k+'_whole.age3d.at')
            for frame in ('report.json',*[v+'.png' for v in ANGLES]):
                names.add(f'whole/{phase}/{k}/'+frame)
    return names


def entries(work,exe):
    work=work.resolve()
    base=work/'face-v8-review'
    root=work/'face-v9-lab/surface'
    require(digest(base/'report.json')==V8,'V8 release changed')
    old=read_json(base/'report.json')
    previous=old['files_sha256']
    files={}
    def add(name,path,expected):
        require(name not in files and not path.is_symlink() and path.is_file(),'Invalid entry '+name)
        if name!='age-asset.exe':
            require(path.resolve()==path,'Indirect file '+name)
        require(digest(path)==expected,'Changed '+name)
        files[name]=(path,expected)
    def generated(name,data):
        files[name]=(data,sha256(data).hexdigest())
    add('surface.json',root/'surface.json',V9)
    record=read_json(root/'surface.json')
    add('whole.html',root/'whole.html',PAGE)
    add('whole.json',root/'whole.json',record['whole_sha256'])
    add('contacts.json',root/'contacts.json',record['contacts_sha256'])
    add('age-asset.exe',exe,record['renderer_sha256'])
    report=read_json(root/'whole.json')
    add('refs/adult-face.png',root/'refs/adult-face.png',report['reference_sha256'])
    add('NOTICES.md',base/'NOTICES.md',NOTICE)
    credit=(base/'CREDITS.md').read_bytes()
    require(sha256(credit).hexdigest()==CREDIT,'Changed credits')
    generated('CREDITS.md',CHANGES.encode()+credit)
    generated('README.md',README.encode())
    require(report['version']==record['version']==9 and
            record['renderer_sha256']==old['renderer_sha256'],'Expected V9')
    for phase in PHASES:
        stage=base/'after' if phase=='before' else root/'after'
        add(phase+'/stage.age3d.at',stage/'stage.age3d.at',previous['stage.age3d.at'])
        for k in KEYS:
            actor,old_asset=pair(base,k,True)
            current=record['cases'][k]
            require(actor==current['actor'],'Mismatched actor')
            source=old_asset if phase=='before' else root/'after'
            name=k+'_whole.age3d.at'
            add(phase+'/'+name,source/name,current['scene_sha256'])
            field='source_sha256' if phase=='before' else 'glb_sha256'
            glb=k+'.glb'
            add(phase+'/'+glb,source/glb,current[field])
            baseline=f'whole/{phase}/{k}'
            original=f'whole/after/{k}'
            if phase=='before':
                rel=(old_asset/glb).relative_to(base).as_posix()
                require(previous[rel]==current[field],'Changed V8 GLB '+k)
                add(baseline+'/report.json',base/original/'report.json',previous[original+'/report.json'])
            else:
                add(baseline+'/report.json',root/baseline/'report.json',current['report_sha256'])
            check_capture(read_json(files[baseline+'/report.json'][0]),ANGLES,baseline)
            for view in ANGLES:
                frame=baseline+'/'+view+'.png'
                stamp=report['files_sha256'][frame]
                if phase=='before':
                    require(stamp==previous[original+'/'+view+'.png'],'Changed V8 portrait')
                add(frame,root/frame,stamp)
    generated('SHA256SUMS.txt',''.join(f'{files[n][1]}  {n}\n' for n in sorted(files)).encode())
    require(set(files)==listed() and len(files)==102,'Unexpected package content')
    return files


def replay(folder,files):
    for name,(_,expected) in files.items():
        require(digest(folder/name)==expected,'Extraction mismatch '+name)
    count=0
    for phase in PHASES:
        for key in KEYS:
            scene=f'{phase}/{key}_whole.age3d.at'
            base=f'whole/{phase}/{key}'
            out='verification/'+base
            result=call(folder/'age-asset.exe',folder,'check',scene,out,'--baseline',base,'--ssaa',2)
            check_capture(result,ANGLES,base)
            for shot in result['shots']:
                require(shot['inspection']['baseline_mae']==0,'Replay difference '+scene)
            count+=len(result['shots'])
            print(scene,len(result['shots']),'replayed',flush=True)
    require(count==60,'Incomplete replay')
    print('10 scenes / 60 frames, maximum RGB MAE 0',flush=True)


def package(work,exe,archive,verify=False):
    files=entries(work,exe)
    if not verify:
        with ZipFile(archive,'x') as bundle:
            for name,(src,expected) in files.items():
                data=src if isinstance(src,bytes) else src.read_bytes()
                require(sha256(data).hexdigest()==expected,'Changed while packaging '+name)
                info=ZipInfo(name)
                info.create_system=3
                info.external_attr=(0o100755 if name=='age-asset.exe' else 0o100644)<<16
                bundle.writestr(info,data,compress_type=ZIP_DEFLATED,compresslevel=5)
    with ZipFile(archive) as bundle:
        require(bundle.namelist()==list(files),'Unexpected ZIP paths')
        for name,(_,expected) in files.items():
            require(sha256(bundle.read(name)).hexdigest()==expected,'Archive mismatch '+name)
        print(archive,len(files),'items',archive.stat().st_size,'bytes',digest(archive),flush=True)
        with TemporaryDirectory() as tmp:
            bundle.extractall(tmp)
            replay(Path(tmp).resolve(),files)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--exe',type=Path,default=AGE)
    cli.add_argument('--archive',type=Path)
    cli.add_argument('--verify',action='store_true',help='Replay an existing archive without overwriting it')
    args=cli.parse_args()
    package(args.work,args.exe,args.archive or args.work/'AGE-Face-09.zip',args.verify)
