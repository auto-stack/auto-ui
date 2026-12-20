"""Build and verify five V8/V9 portraits on the exact frozen AGE cameras."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import json

from bake import AGE,WORK,call,write_json
from face_v6_views import KEYS,pair
from face_v8_compare import evaluate
from face_v8_gallery import PAGE
from face_v8_whole import ANGLES
from face_v9_surface import bake
from mv_measure import read_json,digest,rgb
from verify import require


def record(path,data,write):
    if write and not path.exists():
        path.parent.mkdir(exist_ok=True,parents=True)
        with path.open("xb") as dst:
            dst.write(data)
    require(path.is_file() and path.read_bytes()==data,'Changed V9 evidence '+str(path))


def gallery(report):
    labels=dict(f1='成年女性',m1='成年男性')
    studies=read_json(Path(__file__).with_name('nose_studies.at'))
    labels.update({k:studies[k]['label'] for k in 'abc'})
    payload=dict(labels=labels,people=report['people'],reference=report['reference'])
    raw=json.dumps(payload,ensure_ascii=False,allow_nan=False,separators=(',',':'))
    template=PAGE.replace('V8','V9').replace('V7','V8').replace('FACE / 08','FACE / 09')
    start=template.index('<nav ')
    end=template.index('</nav>',start)
    nav=('<nav aria-label="审阅导航"><a href="whole.html" aria-current="page">整脸</a>'
         '<a href="surface.json">网格与实机记录</a><a href="contacts.json">接触记录</a></nav>')
    template=template[:start]+nav+template[end+6:]
    template=template.replace("，可另看<a href='studies.html'>鼻型专图</a>",'')
    return template.replace('__PORTRAITS__',raw.replace('<',r'\u003c'))


def capture(root,base,exe,key,frozen,write):
    actor,source=pair(base,key,True)
    folder=root/'after'
    ref=source/(key+'.glb')
    def check(path):
        refname=path.relative_to(base).as_posix()
        require(digest(path)==frozen['files_sha256'][refname],'Invalid V8 record '+refname)
    check(ref)
    blob,stats=bake(ref.read_bytes(),actor)
    record(folder/ref.name,blob,write)
    scene=key+'_whole.age3d.at'
    check(source/scene)
    require(digest(source/'stage.age3d.at')==frozen['files_sha256']['stage.age3d.at'],'Changed stage')
    for name in (scene,'stage.age3d.at'):
        record(folder/name,(source/name).read_bytes(),write)
    before=root/'whole/before'/key
    out=root/'whole/after'/key
    for view in ANGLES:
        original=base/'whole/after'/key/(view+'.png')
        check(original)
        record(before/original.name,original.read_bytes(),write)
    if write and not (out/'report.json').exists():
        call(exe,folder,'check',scene,out,'--ssaa',2)
    live=call(exe,folder,'validate',scene)
    recorded=read_json(out/'report.json')
    previous=read_json(base/'whole/after'/key/'report.json')
    require(live['passed'] and recorded['passed'] and live['stats']==recorded['stats'] and
            all(recorded[n]==previous[n] for n in ('ssaa','adapter','backend','size')) and
            [s['name'] for s in recorded['shots']]==list(ANGLES),'Unexpected AGE capture')
    for shot in recorded['shots']:
        name=shot['name']
        require(shot['file']==name+'.png' and shot['subjects'][actor]>0 and
                not shot['inspection']['failures'] and rgb(out/shot['file']).shape==(1024,1024,3),
                'Missing V9 subject or failed frame')
    print(key,stats['vertices'],stats['triangles'],len(blob),flush=True)
    return dict(actor=actor,stats=stats,glb_sha256=sha256(blob).hexdigest(),bytes=len(blob),
                source_sha256=digest(ref),scene_sha256=digest(folder/scene),
                report_sha256=digest(out/'report.json'),backend=recorded['backend'],adapter=recorded['adapter'])


def run(work,exe,write=False,assets_only=False):
    root=work/'face-v9-lab/surface'
    base=work/'face-v8-review'
    frozen=read_json(base/'report.json')
    require(frozen['version']==8 and digest(exe)==frozen['renderer_sha256'],'Unexpected reference/AGE binary')
    plate=Path('refs/adult-face.png')
    record(root/plate,(base/plate).read_bytes(),write)
    data={key:capture(root,base,exe,key,frozen,write) for key in KEYS}
    if assets_only:
        return
    contacts=read_json(root/'contacts.json')
    for key,case in data.items():
        require(all(case[n]==contacts[key][n] for n in ('glb_sha256','source_sha256')),
                'Contact drift '+key)
    report=evaluate(root,root/plate)
    report['version']=9
    report['protocol'].update(units='Delta = V9 minus V8, in percentage points of the respective ruler.',
                              expressions='Each release relative to its own neutral. No AI motion targets.')
    old=read_json(base/'whole.json')
    for key,person in report['people'].items():
        require(person['neutral']['before']==old['people'][key]['neutral']['after'],'V8 landmarks changed')
        require(all(not s['identical_to_front'] for s in person['motion']['after'].values()),
                'Missing expression '+key)
        print(key,[(k,round(v['before']['mae_pp'],3),round(v['after']['mae_pp'],3))
                   for k,v in person['errors'].items()])
    if write and not (root/'whole.json').exists():
        write_json(root/'whole.json',report)
    require(report==read_json(root/'whole.json'),'V9 comparison changed')
    evidence=dict(version=9,renderer_sha256=digest(exe),cases=data,
                  contacts_sha256=digest(root/'contacts.json'),whole_sha256=digest(root/'whole.json'))
    if write and not (root/'surface.json').exists():
        write_json(root/'surface.json',evidence)
    require(evidence==read_json(root/'surface.json'),'V9 assets changed')
    record(root/'whole.html',gallery(report).encode('utf-8'),write)
    return evidence


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--exe',type=Path,default=AGE)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--assets-only',action='store_true',help='Bake and capture before contact audit')
    args=cli.parse_args()
    run(args.work.resolve(),args.exe.resolve(),args.write,args.assets_only)
