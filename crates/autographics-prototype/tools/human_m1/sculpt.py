"""Review-only changes to registered MPFB targets. Never writes a source fit."""
from functools import lru_cache
import gzip
from hashlib import sha256
import json
from pathlib import Path
import sys
from zipfile import ZipFile

import numpy as np
from scipy.sparse.csgraph import dijkstra

from surface import hm08, neighbours, smooth

RESEARCH = Path(__file__).resolve().parents[4]/"docs/research/human_m1"
sys.path.insert(0,str(RESEARCH))
import head as landmarks

SETTINGS = Path(__file__).with_name("revision.at")


@lru_cache(maxsize=1)
def basis():
    config = json.loads(SETTINGS.read_text(encoding="utf8"))
    if config["version"] != 1:
        raise ValueError("Unknown sculpt settings")
    groups = [*config["profiles"].values(),*[a["variants"] for a in config["people"].values()]]
    library = {}
    if sha256(landmarks.WHEEL.read_bytes()).hexdigest()!=landmarks.WHEEL_SUM:
        raise ValueError("MPFB source changed")
    with ZipFile(landmarks.WHEEL) as z:
        for name in sorted({k for g in groups for k in g}):
            d = np.zeros((landmarks.N,3))
            names = [side+name[4:] for side in ("l","r")] if name.startswith("both-") else [name]
            for key in names:
                path, = [p for p in z.namelist() if "/mpfb2/targets/" in p and p.endswith("/"+key+".target.gz")]
                table = np.loadtxt(gzip.decompress(z.read(path)).splitlines())
                table = table[table[:,0]<len(d)]
                d[table[:,0].astype(int)] += .1*table[:,1:]
            library[name] = d
    return config,library


def check_sample(key, case, source):
    expected = ("tracksuit" if key in ("c1","c2","s1","s2") else
                {"f1":"sport_two_piece","m1":"trunks","f2":"sport_two_piece","m2":"trunks"}[key])
    if case["age"]!=source["age_years"] or case["sex"]!=source["sex"]:
        raise ValueError("Review identity differs from fitted source")
    if case["wardrobe"]!=expected or (case["age"]<18 and expected!="tracksuit"):
        raise ValueError("Review wardrobe does not match sample")
    if case["age"]<18 and (case["head"]!="young" or case["variants"].keys()-{"head-oval","head-round","mouth-angles-up"}):
        raise ValueError("Unexpected child preset")


@lru_cache(maxsize=1)
def oral_field():
    # Distances along the skin prevent the opposing lip from being dragged along.
    p, f, *_ = hm08()
    g = neighbours(f,len(p)).tocoo()
    g.data = np.linalg.norm(p[g.row]-p[g.col],axis=1)
    ids = landmarks.LIP_LOOP
    up, down = [dijkstra(g.tocsr(), directed=False,indices=ii,min_only=True)
                for ii in (np.r_[ids[:9],ids[-8:]],ids[12:27])]
    return np.exp(-(down/.007)**2)-np.exp(-(up/.007)**2)


def measure(v):
    roi = landmarks.regions(landmarks.read_source(landmarks.WHEEL)[0])
    return {**landmarks.measure(v,roi),**landmarks.check_measures(v,roi)}


def lock_sections(rest, proposed, body, cage):
    """Keep the two adult survey girths independent from posture edits."""
    from body_fit import Tape
    from scipy.optimize import least_squares
    tape=Tape(body["faces"])
    ref=tape.read(rest,body)[0]
    x,y,_=cage.T
    waist=np.exp(-((y-1.088)/.107)**2)*smooth(.22,.145,np.abs(x))
    hip=np.exp(-((y-.858)/.091)**2)*smooth(.23,.19,np.abs(x))

    # Recover volume displaced by relaxed shoulders and arms. Use a broad
    # smoothed normal field away from face, hands, feet and measuring rings.
    from surface import normals,normalize
    direction=normals(proposed,body["faces"])
    adj=neighbours(body["faces"],len(y))
    for _ in range(12):
        direction=.5*(direction+adj@direction)
    gain=smooth(.10,.26,y)*smooth(1.505,1.391,y)*smooth(.725,.595,np.abs(x))
    growth=normalize(direction)*(gain*(1.-.80*waist)*(1.-.8*hip))[:,None]

    def apply(params):
        updated=proposed+params[2]*growth
        factor=waist*params[0]+hip*params[1]
        updated[:,0]+=proposed[:,0]*factor
        updated[:,2]+=(proposed[:,2]-.028)*factor
        return updated

    def error(params):
        return (tape.read(apply(params),body)[0][1:]-ref[1:])*[5.,1.,1.]

    fit=least_squares(error,[0.,0.,0.],bounds=([-.04,-.04,-.008],[.04,.04,.008]),max_nfev=16)
    restored=apply(fit.x)
    values=tape.read(restored,body)[0]
    if not fit.success or np.max(np.abs(values[2:]-ref[2:]))>.1 or abs(values[1]-ref[1])>.25:
        raise ValueError("Posture changed adult control volume, waist or hip")
    return restored,dict(waist_hip_before_mm=ref[2:].tolist(), waist_hip_after_mm=values[2:].tolist(),
                         volume_proxy_before_kg=float(ref[1]),volume_proxy_after_kg=float(values[1]),
                         section_corrections=fit.x[:2].tolist(),normal_offset_mm=float(1000*fit.x[2]))


def sculpt(key, body, head, source):
    settings, targets = basis()
    case = settings["people"][key]
    check_sample(key,case,source)
    cage,faces,_,_,_=hm08()
    if not np.array_equal(faces,body["faces"]):
        raise ValueError("Unregistered body")
    x,y,z = cage.T.astype(float)
    female = case["sex"]=="female"
    adult = case["head"] in ("oval","angular")
    child = case["age"]<18
    b,h = dict(body),dict(head)
    v = h["v"].astype(float)
    control = {**settings["profiles"][case["head"]],**case["variants"]}
    shift = np.zeros_like(v)
    for name,k in control.items():
        if not 0<=k<=1:
            raise ValueError("Out of range morph")
        shift += k*targets[name]
    arm_band = smooth(1.18,1.33,y)
    if adult:
        # Level the shoulders without flattening the natural lumbar curve.
        # Work in corresponding cage coordinates, independent of fitted stature.
        shoulder = smooth(1.16,1.38,y)*smooth(1.54,1.43,y)
        central = smooth(.235,.10,np.abs(x))
        shift[:,2] += .012*shoulder*central*smooth(.048,-.075,z)
        # Keep the nape under the occiput rather than pushing both back by
        # the same distance. A forward-projecting upper back obscures the neck.
        shift[:,2] -= (.019 if female else .014)*smooth(1.416,1.58,y)
        shift[:,2] += (.019 if female else .011)*np.exp(-((y-1.505)/.111)**2)*smooth(.012,-.044,z)*central
        shift[:,2] -= .009*shoulder*(1-central)
        shift[:,1] -= (.014 if female else .006)*shoulder*(1.-smooth(1.40,1.515,y))
        # Rotate both arms toward an easy A pose around the fitted shoulder joints.
        # Do not modify the trunk, the section planes or the crown.
        for sign,side in ((-1,"right"),(1,"left")):
            origin = body[side+"_shoulder"]
            radial = (v[:,0]-origin[0])*sign
            dy = v[:,1]-origin[1]
            weight = smooth(.125,.25,sign*x)*arm_band
            angle = np.deg2rad(14 if female else 12)
            shift[:,0] += sign*weight*((np.cos(angle)-1)*radial+np.sin(angle)*dy)
            shift[:,1] += weight*((np.cos(angle)-1)*dy-np.sin(angle)*radial)
            shift[:,2] -= .080*weight*smooth(.33,.75,np.abs(x))
    # Set shoulder slope and neck length independently of the facial landmarks.
    if adult:
        lateral=smooth(.031,.117,np.abs(x))
        root=smooth(1.33,1.49,y)*smooth(1.555,1.493,y)
        shift[:,1]-=(.030 if female else .014)*root*(1.-.78*lateral)
        if female:
            shift[:,1]-=.008*smooth(1.23,1.36,y)*smooth(1.56,1.50,y)*smooth(.27,.14,np.abs(x))
        # Redistribute the torso section rather than reducing it in both dimensions.
        waist=np.exp(-((y-1.092)/.128)**2)*smooth(.23,.18,np.abs(x))
        hips=np.exp(-((y-.910)/.108)**2)*smooth(.235,.19,np.abs(x))
        amount=(.088 if female else .038)*waist-(.061 if female else .023)*hips
        shift[:,0]-=v[:,0]*amount
        shift[:,2]+=(v[:,2]-.026)*amount*1.22
        if female:
            # Relax upper deltoids and keep the shoulder transition round.
            area=smooth(.135,.20,np.abs(x))*smooth(.46,.27,np.abs(x))*arm_band
            shift[:,1]-=.004*area
            shift[:,2]-=.11*(v[:,2]-.04)*area
            # Thin the upper arms around their local centreline, not the wrist.
            for sign in (-1,1):
                track=smooth(.135,.222,sign*x)*smooth(.675,.485,sign*x)*arm_band
                idx=np.flatnonzero(track)
                xx=x[idx]
                grid=np.arange(.14,.675,.017)*sign
                averages=np.array([np.median((v+shift)[(np.abs(x-level)<.021)&(arm_band>.9)],axis=0) for level in grid])
                axis=np.stack([np.interp(xx*sign,grid*sign,a) for a in averages.T],axis=1)
                shift[idx]-=.13*track[idx,None]*(v[idx]+shift[idx]-axis)
        # An arm and a leg are not at the same depth. A straighter wrist makes
        # their silhouettes separable even with a strict profile camera.
        shift[:,2]-=.032*smooth(.35,.67,np.abs(x))
    # Ease the feet toward hip width without translating the entire pelvis.
    shift[:,0]-=np.sign(x)*smooth(.84,.15,y)*(.056 if adult else .047)
    if not adult:
        # Fold the A-pose toward a relaxed stance; leave enough room to inspect
        # the outer torso even with the sweatshirt.
        for sign,side in ((-1,"right"),(1,"left")):
            origin=body[side+"_shoulder"]
            radial=(v[:,0]-origin[0])*sign
            dy=v[:,1]-origin[1]
            weight=smooth(.12,.26,sign*x)*arm_band
            angle=np.deg2rad(26.)
            shift[:,0]+=sign*weight*((np.cos(angle)-1)*radial+np.sin(angle)*dy)
            shift[:,1]+=weight*((np.cos(angle)-1)*dy-np.sin(angle)*radial)
            shift[:,2]-=.074*weight*smooth(.30,.75,np.abs(x))
    # Keep the brow and cheek transitions in the same family as the chosen
    # sculpt. The orbital rim, mouth and nose should not scale with skull width.
    center=v[landmarks.FIXED["nasion"]]
    ax=np.abs(v[:,0])
    relative=v[:,1]-center[1]
    mask=smooth(1.52,1.575,y)*smooth(1.76,1.69,y)
    around=smooth(.015,.05,ax)*mask
    if female and adult:
        shift[:,0]-=.053*v[:,0]*around
        shift[:,0]-=.028*v[:,0]*around*np.exp(-((relative+.075)/.041)**2)
        shift[:,0]+=.00145*np.sign(x)*smooth(.007,.018,np.abs(x))*smooth(.057,.035,np.abs(x))*np.exp(-(relative/.018)**2)
        shift[:,2]+=.0026*np.exp(-((ax-.041)/.021)**2-((relative+.026)/.019)**2)*smooth(.015,.056,z)
    if adult and not female:
        shift[:,0]-=.037*v[:,0]*around
        shift[:,2]+=.0034*np.exp(-((ax-.023)/.033)**2-((relative-.013)/.013)**2)*smooth(.01,.04,z)
    if child:
        shift[:,0]+=.0043*np.sign(x)*mask*np.exp(-((relative+.042)/.034)**2)*smooth(.023,.045,ax)
        shift[:,1]+=.004*smooth(-.068,-.103,relative)*smooth(-.141,-.105,relative)*mask
    # Keep the outer orbital and cheek transitions smooth.
    if adult:
        shift[:,2]+=(.004 if female else .012)*smooth(.005,-.081,z)*smooth(1.555,1.662,y)
        shift[:,2]+=.0035*np.exp(-((relative+.082)/.043)**2)*smooth(.043,.077,z)
    # Delicate bridge and tip and subtle variation of the resting mouth.
    front=smooth(.045,.07,z)
    shift[:,2]+=(.0025 if adult else .0018)*np.exp(-(x/.011)**2-((relative+.012)/.027)**2)*front
    shift[:,0]-=(.084 if female else .04)*v[:,0]*np.exp(-(x/.020)**2-((relative+.041)/.018)**2)*front
    shift[:,1]+=(.0013 if female else .0006)*np.exp(-((ax-.020)/.009)**2-((v[:,1]-v[520,1])/.012)**2)*front
    if adult:
        # Shorter edge-to-chin arc in the feminine preset, stronger mandibular
        # corner in the masculine one. Preserve the upper eye and mouth planes.
        if female:
            move=smooth(-.056,-.110,relative)*smooth(1.50,1.55,y)
            shift[:,1]+=.006*move
            shift[:,2]+=.002*move*front
        else:
            shift[:,0]+=.045*v[:,0]*around*np.exp(-((relative+.085)/.026)**2)
    soft=np.exp(-((ax-.020)/.014)**2-((relative+.024)/.021)**2)
    shift[:,2]+=(.0046 if female else .0033)*soft*smooth(.018,.052,z)
    # Soften the planar transitions around the cheek and eyelid margin.
    adj=neighbours(faces,len(v))
    zone=smooth(.006,.024,ax)*smooth(.071,.047,ax)*smooth(.011,.042,z)
    zone*=smooth(.011,-.017,relative)*smooth(-.080,-.049,relative)
    for _ in range(5):
        shift+=.35*zone[:,None]*(adj@(v+shift)-(v+shift))
    # Modest neutral lip seal. Match the inner heights while keeping the
    # upper and lower contour vertices distinct for animation.
    u = v+shift
    center = np.clip((u[520,1]-u[523,1]-.00024)*.5,0,.0012)
    shift[:,1] += center*oral_field()
    shift[:,1] -= ((v+shift)[:,1].max()-v[:,1].max())*head["neck_blend"]
    if adult:
        adj=neighbours(faces,len(v))
        region=smooth(1.36,1.466,y)*smooth(1.621,1.511,y)*smooth(.025,-.043,z)
        # Fair the cervical transition along template neighbours. No cross-body blur.
        for _ in range(7):
            shift+=.48*region[:,None]*(adj@(v+shift)-(v+shift))
    rest = v+shift
    # A change to the arm angles must not propagate into the lower limbs.
    if np.max(np.abs(shift[y<.60,1:]))>.0001:
        raise ValueError("Unexpected pose displacement in legs")
    if adult:
        rest,sections=lock_sections(v,rest,body,cage)
        shift=rest-v
    if abs(np.ptp(rest[:,1])-np.ptp(v[:,1])) > .0002 or not np.isfinite(rest).all():
        raise ValueError("Invalid height after shaping")
    for name in ("v","mouth","smile"):
        if name in h:
            h[name]=h[name]+shift
    # Shared corrections outside of the face must agree on both sides of the join.
    b["v"]=b["v"].astype(float)+shift
    h["eyes"], h["eye_radius"] = landmarks.eyes(rest)
    report = dict(variant=case, controls=control, height_mm=float(1000*np.ptp(rest[:,1])),
                  head_before_mm=measure(v),head_after_mm=measure(rest),
                  mouth_vertical_mm=float(1000*(rest[520,1]-rest[523,1])))
    if adult:
        def metrics(u):
            ear = u[[5478,12077],2].mean()
            upper = (np.abs(x)<.065)&(np.abs(y-1.37)<.025)
            return dict(ear_forward_from_shoulder_mm=float(1000*(ear-body["left_shoulder"][2])),
                        posterior_upper_torso_z_mm=float(1000*u[upper,2].min()))
        report.update(posture_before=metrics(v),posture_after=metrics(rest),section_check=sections)
        if female:
            # A homologous pair on the MPFB chest. This is a displacement check,
            # not a population norm or a measurement of the garment edge.
            report["chest_pair_spacing_mm"]=[float(1000*(u[8434,0]-u[1762,0])) for u in (v,rest)]
    return b,h,case,report
