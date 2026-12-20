"""Post-hoc M1 depth control. Local development sample only. No new panel I/O."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256
from tempfile import TemporaryDirectory
from pathlib import Path

import numpy as np

from bake import WORK, call
from face_v9_surface_review import record
from face_v10 import render, save
from face_v10_check import audit, readback
from face_v11 import TARGETS
from face_v12_projection import ROWS, mesh, project, matrix, rig, kind_for, score, edges, reference
from face_v12_measure import depth, validate
import face_v12_real_eval as old
from face_v13 import inputs, PLAN, shape, eyes, skin, hair
from mv_measure import read_json, digest
from verify import require

K = 'm1'
LAB = WORK / 'face-v13-lab'
BASE = LAB / 'actors' / K
ROOT = LAB / 'equal'
DEST = ROOT / K
ENGINE = LAB / 'runtime/age-asset.exe'
NAMES = ('front','angle31','left','profile')
MODES = ('bare','m1')


def bake(write):
    prior = inputs(WORK, K)
    original = read_json(BASE / 'build.json')
    spec = original['shape']['params']
    require(spec['upper_z'] == -.9 and spec['lower_z'] == -2.55, 'Baseline parameter mismatch')
    params = dict(spec, upper_z=spec['lower_z'])
    before = (prior / 'bare/m1.glb').read_bytes()
    shaped, stats = shape(WORK, K, before, params=params)
    require(stats['params'] == params and stats['modes'] == original['shape']['modes'] and
            stats['training'] == original['shape']['training'], 'Changed PCA inference')
    print('M1 depth control', params, flush=True)
    ocular, eye = eyes(shaped, K)
    bare, maps = skin(ocular, K)
    styled, groom = hair(bare, K)
    p, f = mesh(bare, K)
    q, g = mesh(styled, K)
    require(np.array_equal(p, q[:len(p)]) and np.array_equal(f, g[:len(f)]) and
            g[len(f):].min() >= len(p), 'Groom modified facial geometry')
    for a,b in zip(readback(before,K,names=TARGETS)[-1],readback(styled,K,names=TARGETS)[-1]):
        require(np.array_equal(a,b), 'Animation drift')
    assets = {}
    for mode, data in zip(MODES,(bare,styled)):
        dest = ROOT / mode
        record(dest / 'm1.glb', data, write)
        record(dest / 'stage.age3d.at', (prior / 'bare/stage.age3d.at').read_bytes(), write)
        assets[mode] = sha256(data).hexdigest()
    save(ROOT / 'build.json',dict(source=digest(BASE / 'build.json'),assets=assets,shape=stats,
                                 eye=eye,skin=maps,hair=groom),write)


def check():
    prior = inputs(WORK, K)
    require(digest(ENGINE) == PLAN['age13_sha256'], 'Renderer drift')
    data = read_json(ROOT / 'build.json')
    require(data['source'] == digest(BASE / 'build.json') and
            all(data['assets'][mode] == digest(ROOT/mode/'m1.glb') and
                digest(ROOT/mode/'stage.age3d.at') == PLAN['stage_sha256'] for mode in MODES),
            'Stale depth control')
    return prior


def contact(run):
    check()
    path = DEST / 'm1.glb'
    file = ROOT / 'contacts.json'
    if run:
        ref = WORK / 'face-v9-lab/surface/after/m1.glb'
        data = audit(path.read_bytes(),K,ref.read_bytes(),names=TARGETS)
        data['source'] = digest(path)
        save(file,data,True)
    out = read_json(file)
    require(out['source'] == digest(path), 'Changed contact input')
    for region in ('oral','orbital'):
        d = out[region]
        require(len(d['poses']) == 59, 'Incomplete contact probe')
    return dict(passed=not any(out['oral']['peak_counts'].values()) and
                all(not any(out[k]['peak_flips'].values()) and not out[k]['degenerate'] and
                    not out[k]['peak_counts']['skin_skin'] for k in ('oral','orbital')) and
                all(0.<lo<=hi<.26 for lo,hi in out['closed_mm'].values()),
                oral=out['oral']['peak_counts'], orbital=out['orbital']['peak_counts'],
                closed_mm=out['closed_mm'], file=digest(file))


def capture(write, replay=False):
    prior = check()
    cfg = read_json(prior / 'bare/portrait.json')
    shots = {r['name']:r for r in cfg['shots']}
    cfg['shots'] = [shots[n] for n in NAMES]
    result = {}
    for mode in MODES[::-1]:
        dest = ROOT / mode
        rec = render(ENGINE,dest,cfg,write,masks=True)
        print(mode, rec['adapter'], list(rec['png']), flush=True)
        if replay:
            with TemporaryDirectory(dir=ROOT) as temp:
                output = call(ENGINE,dest,'check','portrait.age3d.at',temp,'--ssaa',2,'--masks','subjects')
                require(output['passed'] and rec['png']=={s['name']:digest(Path(temp)/s['file'])
                        for s in output['shots']},'PNG replay mismatch')
        result[mode] = rec
    require(result[K]['world']==result['bare']['world'],'Different cameras')
    return result


def development():
    check()
    cfg = old.plan()
    paired = read_json(LAB/'real/development.json')
    require(paired['subjects'] == cfg['test'], 'Unexpected panel')
    dev = {k:old.measure(p,f,cfg) for k,p,f in old.meshes() if k in cfg['test']}
    require(list(dev)==cfg['test'], 'Development split changed')
    values = {}
    for key, path in [('v12',old.actor_file('v12',K)),('v13',old.actor_file('v13',K)),
                      ('equal',ROOT/'bare/m1.glb')]:
        values[key] = old.measure(*old.actor_mesh(path,K),cfg)
    out = {k:{} for k in values}
    for label,baseline in paired['measures'].items():
        panel = np.stack([d[label] for d in dev.values()])
        variants = np.stack([d[label] for d in values.values()])
        meta, scores, _ = old.compare(panel,variants)
        require(meta['common']==baseline['common']==meta['requested'], 'Missing visibility')
        for key,item in zip(out,scores):
            if key!='equal':
                require(item['per_subject']==baseline['items'][key+'/m1']['per_subject'],'Changed baseline')
            out[key][label]=item['mae']
    for key,d in out.items():
        d['yaw']=(d['minus45']+d['plus45'])/2.
        d['front']=(d['front_neg']+d['front_pos'])/2.
        print(key, {n:round(v,4) for n,v in d.items()},flush=True)
    return out


def review(result, write):
    title='M1 · 上下脸等深度复测'
    rows=[]
    for tag,label in [('m1','完整造型'),('bare','无发')]:
        for view,angle in zip(NAMES,['正面','31°','45°','90°']):
            trio=[('../actors/m1/'+('styled12' if tag==K else 'old'),'V12'),
                  ('../actors/m1/'+('styled' if tag==K else 'bare'),'V13'),(tag,'V13 等深度')]
            row='<h3>'+label+' · '+angle+'</h3><div>'
            for src,ver in trio:
                url=src+'/frames/'+view+'.png'
                require((ROOT/url).is_file(), 'Missing comparison image')
                row+='<figure><a href="'+url+'"><img alt="'+ver+'" src="'+url+'"></a><figcaption>'+ver+'</figcaption></figure>'
            rows.append(row+'</div>')
    def table(records):
        values='<table><thead><tr><th>项目</th><th>V12</th><th>V13</th><th>V13 等深度</th></tr></thead><tbody>'
        for key,measures in records.items():
            values+='<tr><td>'+key+'</td>'+''.join(f'<td>{n:.3f}</td>' for n in measures)+'</tr>'
        return values+'</tbody></table>'
    stats=result['development']
    fields=dict(front='正面',yaw='双侧 45°',profile='90°',orbit='眼周',cheek='颊部',chin='颏部')
    dev=table({label:[stats[k][name] for k in ('v12','v13','equal')] for name,label in fields.items()})
    ai=table({label:[result['outlines'][name][k] for k in ('v12','v13','equal')]
              for name,label in zip(NAMES,['正面','31°','45°','90°'])})
    status='通过' if result['contact']['passed'] else '存在未通过项'
    page=f"""<!doctype html><html lang="zh-CN"><meta charset="utf-8"><title>{title}</title>
<meta name="viewport" content="width=device-width,initial-scale=1">
<style>body{{margin:20px auto;padding:0 15px;max-width:1260px;background:#141a20;color:#eff4f6;font:15px/1.6 system-ui}}
div,section{{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}}section{{grid-template-columns:1fr 1fr}}
figure{{margin:0;background:#24303a;border-radius:6px;overflow:hidden}}img{{width:100%;display:block}}
figcaption{{padding:6px 9px}}p{{color:#b9c6d1}}a{{color:#a0eedb}}th,td{{text-align:right;border-bottom:1px solid #425160;padding:5px}}
th:first-child,td:first-child{{text-align:left}}table{{width:100%;font-variant-numeric:tabular-nums}}
@media(max-width:720px){{section{{grid-template-columns:1fr}}div{{gap:3px}}figcaption{{font-size:12px;padding:4px}}}}
</style><h1>{title}</h1>
<p>开发组追加实验，未改封存角色，仅将 M1 上脸配准深度从 −0.90 改为 −2.55 mm，与下脸一致。
同一套主成分、眼部、皮肤及发型参数重新烘焙。59 个时刻的口眼检查{status}，仍有眼窝及附件接合穿插。</p>
<p><a href="report.json">测量数据</a>　<a href="contacts.json">接触记录</a>　<a href="m1/portrait.age3d.at">AGE 场景</a>　<a href="m1/m1.glb">完整造型</a></p>
<section><article><h2>旧 16 人开发组</h2><p>鼻尖对齐，名义毫米。新 16 人未参与。</p>{dev}</article>
<article><h2>参考图轮廓</h2><p>固定 V11 投影框，无发轮廓差占头高的百分点。</p>{ai}</article></section>
{''.join(rows)}</html>"""
    record(ROOT/'index.html',page.encode(),write)


def run(write, replay):
    if write and not (ROOT/'build.json').exists():
        bake(True)
    with ProcessPoolExecutor(max_workers=2) as pool:
        check_contacts=pool.submit(contact,write and not (ROOT/'contacts.json').exists())
        metrics=pool.submit(development)
        frames=capture(write,replay)
        lines=outlines()
        result=dict(note='M1 post-hoc. V12 development subjects only.',build=digest(ROOT/'build.json'),
                    source=digest(LAB/'real/development.json'),development=metrics.result(),outlines=lines,
                    contact=check_contacts.result(),frames=frames)
    save(ROOT/'report.json',result,write)
    review(result,write)
    require(result['contact']['passed'],'Contact regression')




def outlines():
    prior = check()
    reference_v12 = read_json(prior/'measurement.json')
    base = read_json(BASE/'measurement.json')
    p,f=mesh((ROOT/'bare/m1.glb').read_bytes(),K)
    edge=edges(f[(p[:,1]>-106.)[f].all(1)])
    q,g=mesh((DEST/'m1.glb').read_bytes(), K)
    result = {}
    masks = {}
    for mode in MODES:
        frames = ROOT/mode/'frames'
        masks[mode]={s['name']:digest(frames/s['subject_masks'][K])
                     for s in read_json(frames/'report.json')['shots']}
    for name in NAMES:
        data=reference_v12['views'][name]
        angle=data['angle']
        kind=kind_for(angle)
        ref=reference(WORK,K,kind)
        cam=matrix(K,rig(K,angle))
        xy,z=project(p,cam)
        metrics=score(xy,edge,np.array(data['frame']),ref,kind)
        for key in ('xy','signed_pp'):
            metrics.pop(key)
        iou={'bare':validate(ROOT/'bare', K,name,depth(xy,z,f)>0,masks['bare'][name]),
             'styled':validate(DEST,K,name,depth(*project(q,cam),g)>0,masks[K][name])}
        result[name]=dict(v12=data['cases']['bare']['mae_pp'],
                          v13=base['views'][name]['cases']['bare']['mae_pp'],
                          equal=metrics['mae_pp'],details=metrics,iou=iou)
        print(name,result[name],flush=True)
    return result


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--write', action='store_true')
    cli.add_argument('--replay', action='store_true')
    args=cli.parse_args()
    run(args.write,args.replay)
