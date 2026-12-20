"""Fixed anatomical windows for descriptive comparisons to uncalibrated AI plates."""
from argparse import ArgumentParser

import numpy as np
from scipy.ndimage import gaussian_filter, map_coordinates

from face_v10 import save
from face_v154 import ROOT, PLAN, folder, ACTORS
from face_v154_glint import CENTERS, REFS, centroid
from mv_measure import digest, read_json, rgb
from verify import require

# Manually marked in 627 px cells. Oblique origin is the near eye. These are
# approximate registrations, not camera intrinsics or 3D landmark truth.
PHOTO = dict(f1=[(327,292), (285,289), (327,295), (327,294)],
             m1=[(328,274), (296,284), (328,278), (328,278)])
OBLIQUE = dict(f1=(482,505), m1=(518,498))
NAMES = ('front', 'turn', 'left', 'right')
LAYOUT = ('studio', 'studio', 'left', 'right')
EXTRA = ('soft','soft','west','east')


def windows(turn):
    # Rectangles relative to frontal pupil spacing. Texture measurements
    # stay inside the cheeks and the hair cap, away from flyaways and lips.
    if turn:
        return dict(hair=[(.25,-1.38,.24,.10)], cheek=[(.15,.46,.14,.14)],
                    orbit=[(0.,0.,.24,.135)])
    return dict(hair=[(s*.45,-1.39,.17,.095) for s in [-1,1]],
                cheek=[(s*.61,.47,.135,.145) for s in [-1,1]],
                orbit=[(s*.5,0.,.245,.135) for s in [-1,1]])


def sample(img, origin, scale, turn):
    """Average luminance and band-pass SD at 124 samples per frontal IPD."""
    y = img @ [.2126,.7152,.0722]
    require(np.isfinite(y).all() and 0<=y.min() and y.max()<=255., 'Image range')
    if scale>124:
        y = gaussian_filter(y, .5*np.sqrt((scale/124.)**2-1.))
    out = {}
    for key, boxes in windows(turn).items():
        samples = []
        for cx,cy,rx,ry in boxes:
            w,h = round(124*rx),round(124*ry)
            v,u = np.mgrid[-h:h+1,-w:w+1]
            xx = origin[0]+(cx+u/124.)*scale
            yy = origin[1]+(cy+v/124.)*scale
            require(0<=xx.min() and xx.max()<img.shape[1] and 0<=yy.min() and yy.max()<img.shape[0],
                    'Window outside cell')
            patch = map_coordinates(y,[yy,xx],order=1)
            detail = gaussian_filter(patch,.55)-gaussian_filter(patch,2.25)
            samples.append([patch.mean(),detail.std(),patch.std()])
        luma,detail,sd = np.mean(samples,axis=0).tolist()
        out[key] = dict(mean=luma, detail=detail, sd=sd)
        if key=='cheek' and not turn:
            out[key]['balance'] = float(samples[0][0]-samples[1][0])
    return out


def compare(k, extra, target_mode='styled'):
    path = ROOT/'refs'/(k+'.png')
    sheet = rgb(path)
    require(digest(path)==PLAN[k]['sheet']==REFS[k][0] and sheet.shape==(1254,1254,3), 'Changed plate')
    x,y = CENTERS[k]
    ipd = 1024-2*x
    table = {}
    for i, name in enumerate(NAMES):
        turn = i==1
        py,px = divmod(i,2)
        target = sheet[py*627:(py+1)*627,px*627:(px+1)*627]
        ref = sample(target,PHOTO[k][i],124,turn)
        row = table[name] = dict(reference=ref)
        if not i:
            ref['glint'] = centroid(target, REFS[k][1])['mean128']
        for mode in ('prior',target_mode):
            for secondary in (False,True):
                if secondary:
                    cfg = extra['actors'][k][mode]
                    dest = ROOT/'portrait'/k/mode
                    light = EXTRA[i]
                else:
                    dest = folder(k,mode)
                    cfg = read_json(dest/'capture.json')
                    light = LAYOUT[i]
                key = ('photo_' if secondary else '')+mode
                tag = 'angle'+str(PLAN[k]['yaw']) if turn else 'front'
                png = dest/light/(tag+'.png')
                require(digest(png)==cfg['views'][light]['frames'][tag]['png'], 'Changed portrait')
                img = rgb(png)
                origin = OBLIQUE[k] if turn else (512,y)
                values = row[key] = sample(img,origin,ipd,turn)
                if not i:
                    values['glint'] = centroid(img, [[x,y],[1024-x,y]])['mean128']
                    values['glint_error'] = float(np.linalg.norm(np.subtract(values['glint'],ref['glint'])))
    summary = {}
    for mode in ('prior',target_mode,'photo_prior','photo_'+target_mode):
        summary[mode] = {}
        for region in ('hair','cheek','orbit'):
            summary[mode][region] = {}
            for metric in table['front']['reference'][region]:
                vals = [abs(row['reference'][region][metric]-row[mode][region][metric])
                        for row in table.values() if metric in row['reference'][region]]
                summary[mode][region][metric] = float(np.mean(vals))
    return dict(views=table, mean_absolute_gap=summary, reference=PLAN[k]['sheet'],
                photo_origins=PHOTO[k], age_origins=[(512,y),OBLIQUE[k]], age_ipd=ipd)


def run(write=False, finish=False):
    extra = read_json(ROOT/'portrait'/('finish.json' if finish else 'report.json'))
    actors = {k: compare(k, extra, 'finish' if finish else 'styled') for k in ACTORS}
    save(ROOT/('finish-reference.json' if finish else 'reference.json'),dict(actors=actors, front=windows(False), turn=windows(True),
         protocol='Manual eye anchors. 124 samples per frontal IPD. Encoded 8-bit Rec.709 luma. '
                  'Detail is SD of Gaussian differences at 0.55 and 2.25 samples. '
                  'Glint offset in percent IPD. Cheek balance uses the three frontal cells. '
                  'Uncalibrated lighting, identities and views. Descriptive only.'),write)
    for k,row in actors.items():
        print(k)
        for m,groups in row['mean_absolute_gap'].items():
            print(m,[(g,round(v['mean'],2),round(v['detail'],2)) for g,v in groups.items()],
                  round(groups['cheek']['balance'],2),round(row['views']['front'][m]['glint_error'],2))


if __name__=='__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--finish',action='store_true')
    cli.add_argument('--write',action='store_true')
    run(**vars(cli.parse_args()))
