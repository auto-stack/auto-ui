"""Assemble the local review using original AGE frames. Never copy capture photos."""
from argparse import ArgumentParser
import json
from pathlib import Path

from bake import WORK
from face_v10 import PEOPLE,REAL,save
from face_v9_surface_review import record
from mv_measure import digest,read_json
from verify import require

HERE=Path(__file__).parent


def build(work,write):
    lab=work/'face-v10-lab'
    d=read_json(lab/'comparison.json')
    engine=digest(lab/'runtime/age-asset.exe')
    replay=read_json(lab/'replay.json')
    require(replay['engine']==engine and len(replay['frames'])==147,'Wrong renderer')
    files={}
    def pin(rel):
        files[rel]=digest(lab/rel)
    for name in ['comparison.json','replay.json','lights/lighting.json','camera/report.json',
                 'blind/report.json','blind/confirm.json','blind/frames.json','blind/confirm-frames.json',
                 'runtime/f1/runtime.json','runtime/m1/runtime.json','runtime/age-asset.exe',
                 'camera/index.html','runtime/index.html','blind/index.html']:
        pin(name)
    labels={'f1':'F1　成年女性','m1':'M1　成年男性','028':'028　同人拟合','081':'081　同人拟合'}
    studies=read_json(HERE/'nose_studies.at')
    labels.update({k:k.upper()+'　'+studies[k]['label'] for k in 'abc'})
    cases={}
    for k,a in PEOPLE.items():
        info=d['actors'][k]
        rel='actors/'+k+'/'
        folder=lab/rel
        for meta in ('contact','capture','model'):
            pin(rel+meta+'.json')
        cap=read_json(folder/'capture.json')
        model=read_json(folder/'model.json')
        checks=read_json(folder/'contact.json')
        require(cap['renderer']==engine and cap['source']==checks['glb']==model['glb']==digest(folder/(a+'.glb')),
                'Actor changed')
        for name,sha in cap['png'].items():
            f=rel+'frames/'+name+'.png'
            pin(f)
            require(sha==files[f]==replay['frames']['v10/'+k+'/'+name+'.png']['new'],'Stale shot')
        for name in ('front','left','profile','smile','open','blink'):
            prior='../'+info['prior']+'/'+name+'.png'
            pin(prior)
            require(files[prior]==replay['frames']['v9/'+k+'/'+name+'.png']['prior'],'Wrong V9 shot')
        if k not in REAL:
            for mode in (['flat','bare'] if a==k else ['bare']):
                case=mode+'/'+k+'/'
                check=read_json(lab/case/'capture.json')
                require(check['renderer']==engine,'Stale control')
                for name,sha in check['png'].items():
                    f=case+'frames/'+name+'.png'
                    pin(f)
                    require(sha==files[f],'Changed control')
        cases[k]=dict(label=labels[k],prior='../'+info['prior'],actor=a,real=k in REAL,
                      motion=info['motion'],gap=checks['closed_mm'],matched=info['matched'])
    for k,v in read_json(lab/'lights/lighting.json')['cases'].items():
        for f,sha in v['files'].items():
            pin('lights/'+f)
            require(files['lights/'+f]==sha,'Material study drift')
    plate='../face-v9-lab/surface/refs/adult-face.png'
    pin(plate)
    require(files[plate]==read_json(work/'face-v9-lab/surface/whole.json')['reference_sha256'],'Plate drift')
    for k in 'abc':
        pin('../face-v8-review/studies/'+k+'.png')
    camera=read_json(lab/'camera/report.json')
    require(camera['renderer_sha256']==engine,'Camera render build drift')
    for a in ('f1','m1'):
        run=read_json(lab/'runtime'/a/'runtime.json')
        require(run['renderer']==engine and run['levels'][0]['sha256']==read_json(lab/'actors'/a/'model.json')['glb'],
                'Wrong runtime actor')
    payload=dict(plate=plate,cases=cases,optics=d['optics'],camera=camera['summary']['stages'],
                 box={a:{v:q['box'] for v,q in views.items()} for a,views in d['reference'].items()})
    src=HERE/'face_v10_review.html'
    html=src.read_text(encoding='utf-8').replace('__REVIEW__',json.dumps(payload,ensure_ascii=False,
               allow_nan=False,separators=(',',':')).replace('<',r'\u003c'))
    record(lab/'index.html',html.encode(),write)
    pin('index.html')
    save(lab/'evidence.json',dict(version=10,renderer=engine,files=files),write)
    print(len(files),'inputs verified',flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    build(args.work.resolve(),args.write)
