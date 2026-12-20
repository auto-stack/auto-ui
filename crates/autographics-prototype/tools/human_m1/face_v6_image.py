"""Measure fixed, projected midface samples. No image synthesis, fitting or rescaling.

Protocol set using the five AI plates and V5 only. All distances are fractions
of the V5 image rulers. Side bands are height windows, not anatomical masks.
"""
from argparse import ArgumentParser
import json
from pathlib import Path
from statistics import fmean

import numpy as np
from scipy import ndimage as nd
from scipy.signal import find_peaks

from bake import write_json
from mv_measure import digest, read_json, rgb
from nose_contours import EDGE_LEVELS, PROFILE_SIGMA, THRESHOLDS, _recover
from nose_fit import box
from nose_measure import measure, _contour, _pair
from nose_v5_review import cases
from verify import require


HEIGHTS = np.arange(61)/32.
OFFSETS = np.arange(-4,5)/10.
BANDS = dict(profile=dict(nose=(0,32), philtrum=(32,48), upper_lip=(48,60),
                          midface=(32,60), total=(0,60)), front=dict(lip_line=(0,8)))
RULER = dict(profile="tip_to_base_vertical", front="opening_center_distance")
SOURCES = ("reference", "before", "after")
BLURS = (1., .8, 1.25)


def protocol():
    return dict(development="AI reference plates and V5 only", ruler=RULER,
                profile_heights=HEIGHTS.tolist(), front_offsets=OFFSETS.tolist(),
                inclusive_indices={v:{k:list(pair) for k,pair in bands.items()} for v,bands in BANDS.items()},
                profile="Left-facing silhouette. Horizontal setback from tip, positive right. "
                        "Fixed height bands approximate the nasal underside, philtrum and upper lip. "
                        "They are not anatomy labels or measurements of a 3D sagittal section.",
                front="Central dark lip seam, positive down from opening midpoint, in the opening frame. "
                      "No corner, mouth width, philtral column or tissue-depth measurement.",
                units="Curves in ruler fractions. Errors in ruler percentage points, mean absolute "
                      "sample difference against AI. Delta = V6 minus V5. No pooling across rulers.",
                perturbation="Delta ranges vary AI and AGE settings independently, using the "
                             "same setting for both AGE releases. Sensitivity checks, not confidence intervals.",
                profile_levels=list(EDGE_LEVELS), profile_sigma=PROFILE_SIGMA,
                opening_levels=list(THRESHOLDS), lip_blur_factors=list(BLURS),
                code_sha256={n:digest(Path(__file__).with_name(n)) for n in
                             ("face_v6_image.py","nose_contours.py","nose_measure.py")})


def _profile(edge, threshold, anchors):
    """Extend the frozen V5 edge crossing and smoothing to 1.875 nasal rulers."""
    if not anchors["ok"]:
        return None
    tip = anchors["points"]["tip"][1]
    span = anchors["ruler_px"]
    sigma = PROFILE_SIGMA*span
    pad = int(np.ceil(3*sigma))
    sample = tip+span*HEIGHTS
    rows = np.arange(tip-pad, int(np.ceil(sample[-1]))+pad+1)
    if sigma<1 or rows[0]<0 or rows[-1]>=len(edge):
        return None
    right = np.argmax(edge[rows]>threshold,axis=1)
    if np.any((right<=.055*edge.shape[1])|(right>=.84*edge.shape[1])):
        return None
    lo,hi = edge[rows,right-1], edge[rows,right]
    crossing = right-1+(threshold-lo)/(hi-lo)
    smooth = nd.gaussian_filter1d(crossing,sigma,truncate=3.)
    curve = np.interp(sample,rows,smooth)
    return (curve-curve[0])/span


def _seam(line):
    """One unambiguous dark seam with observable skin on both sides, no extrapolation."""
    valid = np.isfinite(line)
    if not valid.any() or not valid[:valid.sum()].all():
        return None
    line = line[valid]
    peaks = find_peaks(-line,prominence=16.)[0]
    found = [p for p in peaks if 25<=p<=135 and p+8<len(line)
             and line[p-14]-line[p]>=10 and line[p+8]-line[p]>=15]
    if len(found)!=1:
        return None
    i = found[0]
    a,b,c = line[i-1:i+2]
    offset = .5*(a-c)/(a-2*b+c) if a-2*b+c>1e-9 else 0.
    return (40+i+offset)/100.


def _front(grey, centers, blur):
    """Read a fixed central span in the rotated, normalized V5 opening frame."""
    left,right = centers
    dx = right-left
    dy = np.array([-dx[1],dx[0]])
    span = np.linalg.norm(dx)
    y = np.arange(40,191)/100.
    xy = .5*(left+right)+OFFSETS[:,None,None]*dx+y[:,None]*dy
    field = nd.gaussian_filter(grey, np.array([.011,.022])*span*blur)
    strips = nd.map_coordinates(field,xy[:,:,::-1].transpose(2,0,1),order=1,cval=np.nan)
    values = [_seam(line) for line in strips]
    if None in values or np.max(np.abs(np.diff(values)))>.08:
        return None
    return np.asarray(values)


def observe(image, view):
    if view not in BANDS:
        raise ValueError("Expected front or profile")
    anchors = measure(image,view)
    result = dict(ok=False, reason=anchors["reason"], ruler=RULER[view],
                  ruler_px=anchors["ruler_px"], points=anchors["points"], curve=None)
    if not anchors["ok"]:
        return result
    grey = image.astype(float)@[.2126,.7152,.0722]
    if view=="profile":
        w = grey.shape[1]
        bg = np.median(grey[:,round(.015*w):round(.055*w)])
        edge = nd.gaussian_filter1d(grey,max(1.,.002*w),axis=1)
        curves = [_profile(edge,bg+t,_contour(edge,bg+t)) for t in EDGE_LEVELS]
    else:
        centers = np.array([anchors["points"][name] for name in ("center_l","center_r")])
        field = nd.gaussian_filter(grey,max(.75,min(grey.shape)*.0025))
        seeds = _recover(field,centers)
        trials = [_pair(field,seeds,t) if seeds else None for t in THRESHOLDS]
        curves = [_front(grey,test[1],b) if test else None for test,b in zip(trials,BLURS)]
    if any(c is None or not np.isfinite(c).all() for c in curves):
        result["reason"] = "incomplete_profile" if view=="profile" else "lip_line_missing_or_ambiguous"
        return result
    spread = float(np.max(np.mean(np.abs(np.asarray(curves[1:])-curves[0]),axis=1)))
    result["sensitivity_pp"] = 100*spread
    if spread>(.12 if view=="profile" else .06):
        result["reason"] = "unstable_"+view
        return result
    result.update(ok=True,curve=curves[0].tolist(),variants=[c.tolist() for c in curves[1:]])
    return result


def compare(view, observations):
    item = dict(ok=False, reason="", errors={}, **observations)
    missing = [s+"="+observations[s]["reason"] for s in SOURCES if not observations[s]["ok"]]
    if missing:
        item["reason"] = ", ".join(missing)
        return item
    n = len(HEIGHTS) if view=="profile" else len(OFFSETS)
    curves = []
    for name in SOURCES:
        entry = observations[name]
        c = np.asarray([entry["curve"],*entry["variants"]],float)
        require(c.shape==(3,n) and np.isfinite(c).all() and entry["ruler"]==RULER[view],
                f"{view}: incompatible samples")
        curves.append(c)
    ref,before,after = curves
    for name,(start,last) in BANDS[view].items():
        # Three reference and three render settings. Pair the AGE threshold
        # across releases so different settings cannot decide the direction.
        def errors(v):
            diff = np.abs(ref[:,None,:]-v[None,:,:])
            return 100*diff[:,:,start:last+1].mean(axis=2)
        old,new = errors(before),errors(after)
        change = new-old
        item["errors"][name] = dict(before=float(old[0,0]),after=float(new[0,0]),
                                    delta=float(change[0,0]),
                                    delta_range_pp=[float(change.min()),float(change.max())])
    item["ok"] = True
    return item


def summary(data):
    groups = {}
    for view,bands in BANDS.items():
        used = [k for k,item in data.items() if item[view]["ok"]]
        means = {}
        for name in bands:
            pairs = [data[k][view]["errors"][name] for k in used]
            means[name] = {s:fmean(x[s] for x in pairs) if pairs else None
                           for s in ("before","after","delta")}
        groups[view] = dict(count=len(used), used=used, errors=means)
    return groups


def evaluate(root):
    root = Path(root)
    data, files = {}, {}
    frozen = read_json(root/"baseline.json") if (root/"baseline.json").is_file() else None
    for key,_,plate,folders in cases():
        pixels = rgb(root/plate)
        require(pixels.shape==(1024,1536,3), f"{key}: expected a six-slot AI plate")
        files[plate] = digest(root/plate)
        item = data[key] = {}
        for view in BANDS:
            x,y,r,b = box(view)
            rows = dict(reference=observe(pixels[y:b,x:r],view))
            for phase,folder in zip(SOURCES[1:],folders):
                path = f"{folder}/{key}/{view}.png"
                files[path] = digest(root/path)
                if frozen and phase=="before":
                    require(files[path]==frozen[key]["frames"][view], f"{key}/{view}: stale V5 frame")
                rows[phase] = observe(rgb(root/path),view)
            item[view] = compare(view,rows)
    return dict(version=6,protocol=protocol(),cases=data,summary=summary(data),files_sha256=files)


if __name__=="__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--write",action="store_true",help="Exclusively create midface.json")
    args = cli.parse_args()
    path = args.root/"midface.json"
    expected = None if args.write else read_json(path)
    result = evaluate(args.root)
    if args.write:
        write_json(path,result)
    else:
        require(result==expected,"Changed midface images or measurements")
    print(path,"written" if args.write else "verified",result["summary"])
