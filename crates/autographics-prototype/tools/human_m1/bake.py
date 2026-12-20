"""Build clothed M1 comparison assets, Atom worlds and real AGE screenshots."""
import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess

import numpy as np

from fusion import combine
from hybrid import hybrid
from transfer import transfer
from gltf import emit

ROOT = Path(__file__).resolve().parents[4]
WORK = ROOT / "artifacts/age-human-m1"
AGE = ROOT / "crates/autographics-prototype/target/release/age-asset.exe"
IDS = ("f1","m1","f2","m2")
NOTICE = ("AGE M1 test. Body and head adapted from MakeHuman / MPFB2 (CC0), "
          "Anny 0.6.2. Jaw morph derived from Face Units by Mika Suominen (CC0).")


OPEN_NOTICE = (" FLAME 2023 Open, Max Planck Institute for Intelligent Systems, "
    "Li, Bolkart, Black, Li & Romero (2017), https://doi.org/10.1145/3130800.3130813 "
    "via Callable (08a9b3c6). CC BY 4.0 https://creativecommons.org/licenses/by/4.0/ "
    "https://flame.is.tuebingen.mpg.de/modellicense.html "
    "Changes: registered proportions and transferred surface controls, UVs and colors.")


def write_json(path, data):
    with path.open("x", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=2, allow_nan=False)
        f.write("\n")


def call(exe, root, *args):
    p = subprocess.run([str(exe), *map(str, args)], cwd=root, capture_output=True)
    if p.returncode:
        raise RuntimeError(f"age-asset {args}: {p.stderr.decode(errors='replace')} "
                           f"{p.stdout[-800:].decode(errors='replace')}")
    return json.loads(p.stdout)


def atom(exe, root, name, value):
    # Write the normalized world with the same Atom writer as other AGE assets.
    temp = root/(name+".json")
    write_json(temp, value)
    call(exe, root, "convert", temp.name, name+".age3d.at")


def stage():
    box = lambda mat, xyz, size: dict(mesh="block", material=mat, position=xyz, scale=size)
    pieces = [box("stone", [0,-.061,0], [23,.12,23])]
    for sign in [-1, 1]:
        pieces.append(box("wall", [0,4,sign*9], [20,12,.1]))
        pieces.append(box("wall", [sign*9,4,0], [.1,12,20]))
    return dict(version=1, meshes=dict(block=dict(kind="box")), root=pieces,
                materials=dict(stone=dict(color=[.09,.108,.125],roughness=.90,emission=[.024,.029,.036]),
                               wall=dict(color=[.009,.012,.014],roughness=.96,
                                         emission=[.068,.085,.106])),
                shots=[dict(name="studio",eye=[0,1,4],target=[0,1,0],fov=30)])


def scene(actors, shots, team=False):
    def light(x,y,z,rgb,strength,range_m):
        return dict(position=[x,y,z],color=rgb,energy=strength,distance=range_m)
    env = dict(sun=[-.57,.68,.61],sun_color=[1.,.945,.875],sun_energy=1.28,
               density=0, exposure=1.06, shadow_radius=3.22 if team else 1.85,
               shadow_center=[0,1.0,0], shadow_size=2048,
               lights=[light(-2.2,2.8,2.1,[1,.94,.88],6.0,5.1),
                       light(2.2,1.8,1.55,[.74,.86,1],2.95,4.6),
                       light(.65,2.55,-1.55,[.83,.91,1.],6.7,4.3)])
    for s in shots:
        s["subjects"]=[a["id"] for a in actors]
    return dict(version=1,width=2048 if team else 880,height=928 if team else 1080,
                environment=env, shots=shots,
                entities=[dict(id="studio",asset=dict(source="stage.age3d.at"))]+actors)


def actor(name, offset=0.):
    return dict(id=name, asset=dict(source=name+".glb"), position=[offset,0,0],
                clip="probe")


def shot(name, az, el, center, distance, fov, time=0.):
    a,e = math.radians(az), math.radians(el)
    ray = np.array([math.sin(a)*math.cos(e), math.sin(e), math.cos(a)*math.cos(e)])
    return dict(name=name, eye=(center+distance*ray).tolist(), target=list(center),
                fov=fov,time=time)


def cameras(head, registration):
    # Do not change focal length to conceal shape changes between individuals.
    full = np.array([0., .870, .033])
    top = head["v"][:,1].max()
    portrait = np.array([0.,top-.153,head["v"][237,2]-.091])
    views = [shot(name,az,0,full,4.,26.6) for name,az in
             [("front",0), ("quarter",45), ("side",90), ("back",180)]]
    for name,az,el,t in [("face",0,0,0),("oblique",45,0,0),("profile",90,0,0),
                         ("rear",180,0,0), ("high",25,26,0), ("low",25,-23,0),
                         ("turn",0,0,.6), ("talk",0,0,1.8), ("both",0,0,1.2)]:
        views.append(shot(name,az,el,portrait,1.15,20.1,t))
    if registration:
        views.extend([shot(name,0,0,portrait,1.15,20.1,t) for name,t in
                      [("expression",3.),("gaze",4.2),("reset",4.8)]])
    return views


def preflight(inputs, ids, registration, full_open=False, reference=None):
    def report(path):
        return json.loads((inputs / path).read_text(encoding="utf8"))

    def digest(path):
        return sha256(path.read_bytes()).hexdigest()

    fit = report("body/fit.json")
    heads = report("head/head-report.json")
    source = reference or ROOT / "docs/research/human_m1/cn-adults.at"
    if digest(source) != fit["sample_sha256"] or heads["data_sha256"] != fit["sample_sha256"]:
        raise ValueError("Measurement table changed since fitting")
    if full_open:
        if not registration:
            raise ValueError("Full Open and HM08-only modes conflict")
        manifest = report("head/full-open-report.json")
        basis = manifest["identity_validation"]
        if (digest(inputs / "head/open-controls.npz") != manifest["probe_sha256"]
                or manifest["model_sha256"] != "e75a0990728ba038c7da2a420ae4396f7ddd7781366c13026066c5b24f127623"
                or manifest["identity_count"] != 300 or manifest["expression_count"] != 100
                or basis["tested_axes"] != 300 or basis["rank"] != 300
                or basis["joint_rank"] != 400 or basis["reset_max_mm"] > 1.e-6):
            raise ValueError("Unverified full Open model or identity basis")
    elif registration:
        manifest = report("head/open-report.json")
        if (digest(inputs / "head/open-probes.npz") != manifest["probe_sha256"]
                or manifest["asset_sha256"] != "6bf7806912248fb0902dc461da6ca054428ff04461dd3e2c1705177ef85086ef"):
            raise ValueError("Unexpected Open model or control archive")
    for name in ids:
        body = fit["cases"][name]
        head = heads["cases"][name]
        if (body["accepted"] is not True or body["unmet"] or
                digest(inputs / "body" / (name+".npz")) != body["sha256"] or
                body["sha256"] != head["source_body_sha256"] or
                digest(inputs / "head" / (name+".npz")) != head["output_sha256"]):
            raise ValueError("Missing, rejected or stale fit for " + name)
    return fit["sample_sha256"]


def bake(exe, inputs, output, ids=IDS, ssaa=2, baseline=None, registration="transfer",
         full_open=False):
    source_hash = preflight(inputs,ids,registration,full_open)
    archive = "open-controls.npz" if full_open else "open-probes.npz"
    output.mkdir(parents=True,exist_ok=False)
    def check(name):
        source=name+".age3d.at"
        call(exe,output,"validate",source)
        args=["check",source,name]
        if ssaa == 2:
            args.extend(["--ssaa","2"])
        if baseline is not None:
            args.extend(["--baseline",baseline/name])
        report = call(exe,output,*args)
        if not report["passed"]:
            raise ValueError("Failed AGE check for "+name)
        print(name,report["adapter"], report["backend"], len(report["shots"]), "frames",flush=True)
        return len(report["shots"])

    notice = NOTICE + (OPEN_NOTICE if registration else "")
    if full_open:
        notice = notice.replace("via Callable (08a9b3c6)", "via the original Open release")
    atom(exe,output,"stage",stage())
    report = {"measurements_sha256":source_hash, "tool_sha256":sha256(exe.read_bytes()).hexdigest(),
              "ssaa":ssaa,"people":{}}
    if full_open:
        report["control_source"] = "FLAME 2023 Open, original release (pose probes only)"
    for key in ids:
        with np.load(inputs/"body"/(key+".npz"),allow_pickle=False) as body, \
                np.load(inputs/"head"/(key+".npz"),allow_pickle=False) as head:
            if registration:
                with np.load(inputs/"head"/archive,allow_pickle=False) as probes:
                    builder = hybrid if registration == "bridge" else transfer
                    # Preserve the first review set, including its original jaw motion.
                    controls = dict(head, legacy_jaw=True) if builder is transfer else head
                    surf,pivot,metrics,extras=builder(body,controls,probes)
            else:
                surf,pivot,metrics=combine(body,head)
                extras=[]
            glb = output/(key+".glb")
            emit(glb, key, surf, pivot, notice, extras)
            metrics.update(glb_bytes=glb.stat().st_size, sha256=sha256(glb.read_bytes()).hexdigest())
            atom(exe,output,key,scene([actor(key)],cameras(head,registration)))
            metrics["checked_frames"]=check(key)
            report["people"][key]=metrics
    if len(ids)==4:
        actors=[actor(key,(i-1.5)*1.075) for i,key in enumerate(ids)]
        cameras_team=[shot("lineup",0,0,np.array([0,.856,0]),6.4,19.8)]
        atom(exe,output,"team",scene(actors,cameras_team,True))
        report["team_frames"]=check("team")
    write_json(output/"geometry.json",report)
    (output/"CREDITS.md").write_text("# AGE M1\n\n"+notice+"\n\n"
        "https://github.com/naver/anny\nhttps://creativecommons.org/publicdomain/zero/1.0/\n"
        "\nSynthetic measurement tests. No original FLAME identity basis or real individual identity.\n"
        + ("\nFLAME 2023 Open © Max-Planck-Gesellschaft.\n" if registration else "")
        + ("https://github.com/callabledev/callable-lipsync/tree/08a9b3c6e31ee67f2362f2c4afc4666133f44c82/examples/browser/assets\n" if registration and not full_open else ""),
        encoding="utf-8")


if __name__ == "__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--inputs",type=Path,default=WORK)
    cli.add_argument("--one",choices=IDS)
    cli.add_argument("--ssaa",type=int,choices=[1,2],default=2)
    cli.add_argument("--baseline",type=Path)
    cli.add_argument("--hm08",action="store_true",help="Baseline with native Anny head")
    cli.add_argument("--bridge",action="store_true",help="Alternate welded Open head geometry")
    cli.add_argument("--full-open",action="store_true",
                     help="Require head_open.py results for pose transfer, keep the same Anny fit")
    q=cli.parse_args()
    if q.hm08 and (q.bridge or q.full_open):
        cli.error("Select only one head construction")
    bake(q.exe.resolve(),q.inputs.resolve(),q.output.resolve(),[q.one] if q.one else IDS,
         q.ssaa,q.baseline.resolve() if q.baseline else None,None if q.hm08 else ("bridge" if q.bridge else "transfer"),
         full_open=q.full_open)
