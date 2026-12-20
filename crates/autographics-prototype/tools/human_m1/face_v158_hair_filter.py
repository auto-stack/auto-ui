"""Optional footprint correction for overhanging V15.8 frontal fibre tips."""
from argparse import ArgumentParser
from pathlib import Path
import json
import numpy as np
from scipy.ndimage import gaussian_filter

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v14_hair_review import COUNT, STEP
from face_v152_capture import source,run_view
from face_v152_runtime import seal
from face_v153 import scene, validate_prefix
from face_v153_stability import SCENE, VIEWS
from face_v154 import PLAN as REFS
from face_v158_hair import Scalp, SPEC, chart,unit
from face_v158_hair_stability import ROOT,measure_pan
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require


def filter_roots(bare,old,k):
    doc,buf=parse(old)
    source,_=parse(bare)
    attr=doc['meshes'][0]['primitives'][0]['attributes']
    n=source['accessors'][attr['POSITION']]['count']
    def array(name):
        return channel(doc,buf,attr[name]).copy()
    require(doc['nodes'][0]['name']==k and source['nodes'][0]['name']==k,'Different actor')
    p=(array('POSITION').astype(float)-CENTRES[k])*1000.
    s=Scalp(p[:n],k,read_json(SPEC)[k])
    d=unit(p[n:]-s.center)
    m=s.margin(d)
    uv=array('TEXCOORD_0')
    dye=array('COLOR_0')
    a=np.abs(np.arctan2(d[:,0],d[:,2]))
    theta=np.arctan2(d[:,0],d[:,2])
    bins=np.linspace(-1.20,1.20,81)
    lift=np.linalg.norm(p[n:]-s.center,axis=1)-s.radius(d)
    profile=np.array([np.percentile(m[(abs(theta-c)<.025)&(lift>.08)],2.1) for c in bins])
    margin=m-np.interp(theta,bins,gaussian_filter(profile,.83))
    w=smooth(1.14,.89,a)*smooth(7.,2.9,margin)
    weight=.47*smooth(5.5,-2.4,margin)
    warm=np.array([.69,.38,.27]) if s.female else np.array([.56,.29,.18])
    local=weight[:,None]*warm+(1.-weight[:,None])*s.c['tint']
    dye[n:]=dye[n:]*(1.-w[:,None])+local*w[:,None]
    uv[n:][w>.32]=chart(.077,.027)
    require(np.isfinite(dye).all() and np.isfinite(uv).all(),'Invalid gradients')
    out=repack(doc,buf,{attr['COLOR_0']:dye,attr['TEXCOORD_0']:uv})
    validate_prefix(bare,out)
    result,payload=parse(out)
    require(all(doc[n]==result[n] for n in ('meshes','animations','nodes','skins','materials')),
            'Unexpected model drift')
    changed={i for i in range(len(doc['accessors']))
             if not np.array_equal(channel(doc,buf,i),channel(result,payload,i))}
    require(changed=={attr['TEXCOORD_0'],attr['COLOR_0']},'Modified geometry or animation')
    return out,dict(affected=int((w>.0).sum()))


def evaluate(k,write=False,replay=False):
    path=ROOT/'actors'/k
    old=(path/'styled'/(k+'.glb')).read_bytes()
    bare=(path/'bare'/(k+'.glb')).read_bytes()
    model_blob,stats=filter_roots(bare,old,k)
    files=source(WORK,k)
    stage=files['stage']
    mode='filtered'
    dest=ROOT/'stability'/k/mode
    model=dest/(k+'.glb')
    record(model,model_blob,write)
    record(dest/'stage.age3d.at',stage.read_bytes(),write)
    rig=scene(files,k,'studio',REFS[k]['yaw'])
    rig['shots']=[r for r in rig['shots'] if r['name'] in VIEWS]
    exe=seal(WORK)
    view=run_view(exe,dest,'studio',rig,write,replay)
    main=read_json(path/'styled'/'capture.json')
    for n,frame in view['frames'].items():
        require(frame['mask']==main['views']['studio']['frames'][n]['mask'],'Changed silhouette')
    save(dest/'capture.json',dict(renderer=digest(exe),model=digest(model),views=dict(studio=view),
        source=main['model'],stats=stats),write)
    return measure_pan(k,mode,exe,rig,stage,model,dest,write,replay)


def run(write=False,replay=False):
    baseline=read_json(ROOT/'stability/report.json')
    rows={}
    for k in SCENE:
        prior=baseline['actors'][k]['styled']
        require(prior['model']==digest(ROOT/'actors'/k/'styled'/(k+'.glb')),'Stale comparison')
        candidate=evaluate(k,write,replay)
        require(all(prior[n]==candidate[n] for n in ('scene','stage','renderer','adapter','backend')),
                'Different controls')
        rows[k]=dict(styled=prior,filtered=candidate)
    save(ROOT/'stability/filtered.json',dict(actors=rows,count=COUNT,step_px=STEP,
        added=len(rows)*COUNT*len(VIEWS)*2,total=len(rows)*2*COUNT*len(VIEWS)*2,
        protocol='Matched V15.8, equal geometry. Local colour and UV footprint only.'),write)

    data={k:{m:item['windows'] for m,item in group.items()} for k,group in rows.items()}
    body=json.dumps(data,allow_nan=False,sort_keys=True,separators=(',',':')).replace('<',r'\u003c')
    template=Path(__file__).with_name('face_v158_hair_stability.html').read_text(encoding='utf8')
    template=(template.replace('15.8 发丝微移','15.8 发根抗闪试验')
              .replace('发丝微移复核','发根抗闪试验').replace('report.json','filtered.json')
              .replace('同一时刻的 V15.7 和 V15.8 完整头模。','同一份 V15.8 头模，只调整发根顶点色和纹理坐标。')
              .replace('V15.8','V15.8 抗闪').replace('V15.7','V15.8 主版')
              .replace('同一份 V15.8 抗闪 头模','同一份 V15.8 头模')
              .replace('styled','filtered').replace('baseline','styled'))
    record(ROOT/'stability/filtered.html',template.replace('@@DATA@@',body).encode('utf8'),write)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--replay',action='store_true')
    run(**vars(cli.parse_args()))
