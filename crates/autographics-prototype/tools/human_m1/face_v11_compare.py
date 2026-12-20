"""Paired AGE portrait evaluation. Keep detector, contour and optical tests separate."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from scipy.ndimage import gaussian_filter

from bake import WORK
from face_v8_compare import references,portrait,errors
from face_v9_lights import BOXES
from face_v10 import save
from face_v11 import CONFIG,ACTORS,MODES,LIGHTS,signed,inputs
from mv_measure import read_json,digest,rgb
from verify import require


def reflection(a,k):
    # Fixed studio pixels chosen around the neutral V10 mouth. Count
    # low-chroma bright pixels, not a metric of physical lip closure.
    y=777 if k=='f1' else 785
    t=a[y-12:y+12,448:576].astype(float)
    require(t.shape==(24,128,3),'Mismatched lip crop')
    lum=t@[.2126,.7152,.0722]
    count=(lum>70.)&(t[:,:,2]>.86*t[:,:,0])
    return dict(box=[448,y-12,576,y+12],bright=int(count.sum()),pixels=int(count.size))


def texture(a):
    luma=a.astype(float)@[.2126,.7152,.0722]
    response=gaussian_filter(luma,.52)-gaussian_filter(luma,2.1)
    return {name:float(response[y:y1,x:x1].std()) for name,(x,y,x1,y1) in
        dict(cheek=(300,551,381,625),forehead=(458,328,566,386),chin=(470,847,550,882)).items()}


def regional(first,second):
    require(first.shape==second.shape==(768,1024,3),'Relighting dimensions')
    d=np.abs(first.astype(float)-second).mean(2)
    return {k:float(d[y:h,x:w].mean()) for k,(x,y,w,h) in BOXES.items()}


def check_pair(values):
    require(values['old']['material']==values['geometry']['material'] and
            values['old']['geometry']!=values['geometry']['geometry'] and
            len({values[m]['geometry'] for m in ('geometry','features','bare')})==1,
            'Mismatched surface controls')


def compare(work,lab,write=False):
    plate=work/'face-v9-lab/surface/refs/adult-face.png'
    require(digest(plate)==CONFIG['reference'],'AI plate drift')
    refs=references(plate)
    engine=digest(lab/'runtime/age-asset.exe')
    result=dict(version=11,renderer=engine,reference=refs,people={})
    for k in ACTORS:
        root=lab/'actors'/k
        data=read_json(root/'renders.json')
        require(data['renderer']==engine,'Unpaired renderer')
        oldrig=read_json(inputs(work,k)/'portrait.json')
        assets=read_json(root/'build.json')['assets']
        check_pair(assets)
        row=dict(neutral={},projection={},seam={},texture={},lighting={},measurements={})
        for mode in MODES:
            dest=root/mode
            rec=data['cases'][mode]
            model=dest/(k+'.glb')
            require(engine==rec['renderer'] and rec['source']==assets[mode]['sha256']==digest(model),
                    'Unverified model '+mode)
            require(all(assets[mode][key]==v for key,v in signed(model.read_bytes()).items()),'Hash mismatch')
            rig=read_json(dest/'portrait.json')
            require(rig['environment']==oldrig['environment'] and rig['shots'][:15]==oldrig['shots'] and
                    rig['width']==rig['height']==CONFIG['size'] and rec['world']==digest(dest/'portrait.age3d.at'),
                    'Camera or illumination drift')
            row['neutral'][mode]={}
            row['projection'][mode]={}
            for name in CONFIG['views']:
                if name=='profile' and mode not in LIGHTS:
                    continue
                src=dest/'frames'/(name+'.png')
                require(rec['png'][name]==digest(src),'Changed render')
                a=rgb(src)
                if name=='front':
                    row['seam'][mode]=reflection(a,k)
                    row['texture'][mode]=texture(a)
                obs=portrait(a,name)
                row['neutral'][mode][name]=obs
                reference=refs[k][name]
                score=errors(name,reference,row['neutral']['old'][name],obs)
                out=score['after']
                if name!='profile':
                    out.update(yaw=obs['yaw_deg'],width_px=obs['width_px'],yaw_gap=score['yaw_gap_deg'][1])
                row['projection'][mode][name]=out
            print(k,mode,[round(v['mae_pp'],3) for v in row['projection'][mode].values()],
                  'seam',row['seam'][mode]['bright'],flush=True)
        for light in CONFIG['lights']:
            frames={}
            for mode in LIGHTS:
                test=data['lights'][mode][light]
                path=root/mode/('sun_'+light)/(light+'.png')
                require(test['png']==digest(path),'Illumination image drift')
                frames[mode]=rgb(path)
            row['lighting'][light]=dict(geometry=regional(frames['old'],frames['geometry']),
                    eye_lip=regional(frames['geometry'],frames['features']),
                    skin=regional(frames['features'],frames['bare']))
        # A cheek-width change under identical geometric projection
        # measures landmark drift caused by material or groom alone.
        for name in ('front','left'):
            q=row['projection']
            row['measurements'][name]=dict(reference_width=refs[k][name]['width_px'],
                skin_width_delta_px=q['bare'][name]['width_px']-q['features'][name]['width_px'],
                hair_width_delta_px=q['styled'][name]['width_px']-q['bare'][name]['width_px'])
        result['people'][k]=row
    save(lab/'comparison.json',result,write)
    return result


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    work=args.work.resolve()
    compare(work,work/'face-v11-lab',args.write)
