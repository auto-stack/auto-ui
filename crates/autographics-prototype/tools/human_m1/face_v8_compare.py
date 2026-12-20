"""Compare paired AGE V7/V8 whole portraits to the original M1 adult AI plate."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from scipy import ndimage as nd

from bake import WORK, write_json
from face_observe import MODEL_SHA256, VERSION, observe
from mv_measure import digest, read_json, reference_mask, region, rgb

HERE = Path(__file__).parent
VIEWS = {'front':'face', 'left':'oblique', 'profile':'profile'}
ACTIONS = ('smile','open','blink')
PHASES = ('before','after')
GROUPS = dict(eyes=('ipd','eye_width','eye_open','brow_height'),
              nose=('nose_width','eye_nose'), mouth=('mouth_width','lip_height','eye_mouth'),
              jaw=('jaw_width','chin_width','eye_chin','nose_chin'))
# Profile samples run from 20% to 97% of crown-to-chin height, inclusive.
BANDS = dict(forehead=(20,39), brow=(40,50), nose=(51,72), mouth=(73,86), chin=(87,97))


def bases():
    studies = read_json(HERE/'nose_studies.at')
    return dict(f1='f1', m1='m1', **{k:studies[k]['actor'] for k in 'abc'})


def profile(mask):
    """Leftmost contour, accepting both the loose M1 crop and the tighter V8 rig."""
    rows = np.flatnonzero(mask.sum(1)>2)
    if len(rows)<150 or not rows[0]:
        raise ValueError('Missing or cropped crown')
    top = int(rows[0])
    x = nd.gaussian_filter1d(np.argmax(mask,axis=1).astype(float), max(1.,len(mask)*.0028))
    right = mask.shape[1]-np.argmax(mask[:,::-1],axis=1)
    span = len(mask)-top
    lo,hi = top+round(.33*span),top+round(.71*span)
    tip = lo+int(np.argmin(x[lo:hi]))
    width = np.percentile((right-x)[top+round(.18*span):tip+1],90)
    if not .30*mask.shape[1]<width<1.74*(tip-top) or tip in (lo,hi-1):
        raise ValueError('Unusable profile width or tip')
    aft = np.arange(tip+round(.189*width),min(len(mask),tip+round(.56*width)))
    rise = aft[x[aft]-x[tip]>.223*width]
    if not len(rise):
        raise ValueError('Missing chin transition')
    chin = int(rise[0])
    height = chin-top
    face = mask[top:chin+1]
    if (not .53<(tip-top)/height<.78 or not face.any(1).all()
            or face[:,[0,-1]].any() or height<150):
        raise ValueError('Incomplete left-facing profile')
    # Keep vertical placement errors. Do not warp any band onto its counterpart.
    curve = np.interp(top+np.arange(20,98)*height/100,np.arange(len(mask)),x)
    setback = (curve-x[tip])/height
    if setback[30]<.01 or abs(setback).max()>.32:
        raise ValueError('Unstable profile')
    return dict(top=top,chin=chin,height_px=height,tip=[float(x[tip]),tip],
                tip_fraction=(tip-top)/height,features={str(i):float(v) for i,v in enumerate(setback,20)})


def portrait(a,view):
    if view=='profile':
        return profile(reference_mask(a,False))
    obs = observe(a,VIEWS[view])
    if not obs['ok'] or view=='left' and obs['yaw_deg']>=0:
        raise ValueError(f"{view}: {obs['reason'] or 'wrong yaw direction'}")
    return obs


def references(path):
    plate, = [p for p in read_json(HERE/'multiview.at')['plates'] if p['file']=='adult-face.png']
    if digest(path)!=plate['sha256']:
        raise ValueError('Changed adult AI plate')
    a = rgb(path)
    refs = {}
    for i,key in enumerate(plate['rows']):
        refs[key] = {}
        for view,slot in VIEWS.items():
            j = plate['views'].index(slot)
            box = [plate['x'][j],plate['y'][i],plate['x'][j+1],plate['y'][i+1]]
            refs[key][view] = dict(box=box,**portrait(region(a,box),view))
    return refs


def errors(view,ref,before,after):
    groups = GROUPS if view!='profile' else {k:[str(i) for i in range(lo,hi+1)]
                                              for k,(lo,hi) in BANDS.items()}
    names = [n for group in groups.values() for n in group]
    def score(obs):
        residual = {n:100*(obs['features'][n]-ref['features'][n]) for n in names}
        def mae(keys):
            return float(np.mean([abs(residual[k]) for k in keys]))
        return dict(signed_pp=residual,mae_pp=mae(names),regions_pp={k:mae(g) for k,g in groups.items()})
    b,a = score(before),score(after)
    out = dict(before=b,after=a,delta_pp=a['mae_pp']-b['mae_pp'],
               region_delta_pp={k:a['regions_pp'][k]-b['regions_pp'][k] for k in groups})
    if view=='profile':
        out['signed_tip_height_pp'] = [100*(o['tip_fraction']-ref['tip_fraction']) for o in (before,after)]
    else:
        out['yaw_gap_deg'] = [abs(o['yaw_deg']-ref['yaw_deg']) for o in (before,after)]
    return out


def action(rest,image,neutral):
    """RGB change in fixed neutral windows supplements expression landmark response."""
    if rest.shape!=image.shape:
        raise ValueError('Expression frame extent changed')
    pts,w = neutral['points'],neutral['width_px']
    windows = {}
    for name,dx,dy in [('eye_l',.135,.085),('eye_r',.135,.085),('mouth_center',.25,.17)]:
        x,y = pts[name]
        box = [round(x-dx*w),round(y-dy*w),round(x+dx*w),round(y+dy*w)]
        diff = region(image,box).astype(float)-region(rest,box)
        windows[name] = dict(box=box,mae_rgb=float(np.abs(diff).mean()/255))
    obs = observe(image,'face')
    result = dict(windows=windows,observed=obs['ok'],reason=obs['reason'],
                  identical_to_front=np.array_equal(image,rest))
    if obs['ok']:
        def values(data):
            p = data['points']
            corner = (p['mouth_l'][1]+p['mouth_r'][1])/2
            return dict(lid_gap=data['features']['eye_open']*data['width_px'],
                        lip_gap=p['lip_lower'][1]-p['lip_upper'][1],
                        corner_lift=p['mouth_center'][1]-corner,
                        mouth_width=data['features']['mouth_width']*data['width_px'])
        base,pose = values(neutral),values(obs)
        result.update(delta_pp={k:100*(v-base[k])/w for k,v in pose.items()},scatter=obs['scatter'])
    return result


def evaluate(root,source=None):
    source = source or root.parent/'multiview/refs/adult-face.png'
    refs = references(source)
    files,people = {},{}
    for key,actor in bases().items():
        measurements,motion = {},{}
        extent = None
        for phase in PHASES:
            images = {}
            for view in (*VIEWS,*ACTIONS):
                rel = f'whole/{phase}/{key}/{view}.png'
                images[view] = rgb(root/rel)
                files[rel] = digest(root/rel)
                extent = extent or images[view].shape
                if images[view].shape!=extent:
                    raise ValueError(rel+': frame extent changed')
            measurements[phase] = {v:portrait(images[v],v) for v in VIEWS}
            motion[phase] = {v:action(images['front'],images[v],measurements[phase]['front']) for v in ACTIONS}
        score = {v:errors(v,refs[actor][v],*(measurements[p][v] for p in PHASES)) for v in VIEWS}
        people[key] = dict(actor=actor,reference_role='adult' if key==actor else 'base_only',
                           dimensions=list(extent[1::-1]),neutral=measurements,errors=score,motion=motion)
    return dict(version=8,files_sha256=files,reference_sha256=digest(source),reference=refs,people=people,
                protocol=dict(plate='M1 adult-face.png, uncalibrated synthetic neutral portraits. '
                              'A/B/C share adult bases and have no independent full-face targets.',
                              units='Signed residual = AGE minus AI in percentage points. MAE over samples. '
                              'Delta = V8 minus V7. Keep rulers and views separate.',
                              landmarks='Projected cheek width per image. Left oblique is pose sensitive. '
                              'Scatter measures repeatability only.',groups={k:list(v) for k,v in GROUPS.items()},
                              profile='Horizontal setback from nose tip divided by crown-to-chin height. '
                              'Approximate bands at 1% intervals, inclusive. Tip height scored separately.',bands={k:list(v) for k,v in BANDS.items()},
                              expressions='Relative to each release neutral, divided by neutral cheek width. '
                              'RGB MAE in [0,1]. V7 blink time uses its neutral pose. '
                              'No AI expression target or physical closure claim.',
                              mediapipe=VERSION,model_sha256=MODEL_SHA256,
                              code_sha256={n:digest(HERE/n) for n in ('face_v8_compare.py','face_observe.py',
                                                                     'mv_measure.py','multiview.at','nose_studies.at')}))


def main():
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('directory',nargs='?',type=Path)
    cli.add_argument('--root',type=Path)
    cli.add_argument('--source',type=Path,help='Original adult-face.png')
    mode = cli.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--verify',action='store_true')
    args = cli.parse_args()
    root = args.root or args.directory or WORK/'face-v8-review'
    out = root/'whole.json'
    result = evaluate(root,args.source)
    if args.verify or (out.exists() and not args.write):
        if read_json(out)!=result:
            raise ValueError('Whole portrait evidence changed')
    else:
        write_json(out,result)
    for key,data in result['people'].items():
        print(key,data['reference_role'],*(f"{v} {d['before']['mae_pp']:.3f} -> {d['after']['mae_pp']:.3f} pp"
                                            for v,d in data['errors'].items()))


if __name__=='__main__':
    main()
