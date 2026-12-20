"""Opt-in offline FLAME 2023 Open controls and geometry probe.

Expects a legitimate Open release and an independently recorded SHA-256.
No network, no alternate model, no textures, and no inference from photos.
Model © Max-Planck-Gesellschaft. Li et al., SIGGRAPH Asia 2017.
https://flame.is.tuebingen.mpg.de/modellicense.html (Open Model only)
"""
from __future__ import annotations

import argparse
from hashlib import sha256
import io
import json
from pathlib import Path
import pickle
from zipfile import ZipFile

import numpy as np
from scipy.spatial.transform import Rotation

MODEL = "flame2023_Open.pkl"
# Independent Open release fingerprint from the Argus Mask preflight record.
# https://github.com/smk762/argus-mask/blob/main/lam/preflight.py#L17
OPEN_HASH = "e75a0990728ba038c7da2a420ae4396f7ddd7781366c13026066c5b24f127623"
LICENSE = "https://flame.is.tuebingen.mpg.de/modellicense.html"
ORIGINAL = "https://download.is.tue.mpg.de/download.php?domain=flame&sfile=FLAME2023Open.zip"
PAPER = "https://doi.org/10.1145/3130800.3130813"
LIMIT = 160 * 1024 * 1024


class _Record:
    """Inert carrier for numeric legacy fields. No SciPy or Chumpy unpickling."""
    def __setstate__(self, attrs):
        if not isinstance(attrs, dict):
            raise ValueError("invalid numeric record")
        self.fields = attrs


def _binary(data, codec):
    if codec != "latin1" or not isinstance(data,str):
        raise ValueError("expected latin1 array buffer")
    return data.encode("latin1")


def _legacy(cls, parent, state):
    if cls is not _Record or parent is not object or state is not None:
        raise ValueError("unexpected legacy record")
    return _Record()


class _NumericReader(pickle.Unpickler):
    """Allow only the expected numeric constructors from a trusted pinned file."""
    def find_class(self, module, name):
        allowed = {
            ("numpy", "ndarray"): np.ndarray,
            ("numpy", "dtype"): np.dtype,
            ("_codecs", "encode"): _binary,
            ("chumpy.ch", "Ch"): _Record,
            ("builtins", "object"): object, ("__builtin__", "object"): object,
            ("copyreg", "_reconstructor"): _legacy, ("copy_reg", "_reconstructor"): _legacy,
        }
        for prefix in ("numpy.core", "numpy._core"):
            allowed[prefix+".multiarray", "_reconstruct"] = np._core.multiarray._reconstruct
            allowed[prefix+".multiarray", "scalar"] = np._core.multiarray.scalar
            allowed[prefix+".numeric", "_frombuffer"] = np._core.numeric._frombuffer
        for prefix in ("scipy.sparse.csc", "scipy.sparse._csc"):
            allowed[prefix, "csc_matrix"] = _Record
        if (module, name) not in allowed:
            raise pickle.UnpicklingError(f"unexpected constructor {module}.{name}")
        return allowed[module, name]


def unpack(path, expected):
    """Validate an explicitly supplied local Open release before decoding it."""
    if not path.is_file():
        raise FileNotFoundError(f"Open model missing. See {ORIGINAL}")
    if path.stat().st_size > LIMIT:
        raise ValueError("release exceeds local input budget")
    src = path.read_bytes()
    if sha256(src).hexdigest() != expected.lower():
        raise ValueError("release SHA-256 does not match")
    if path.name.casefold() == "flame2023open.zip":
        with ZipFile(io.BytesIO(src)) as archive:
            candidates = [i for i in archive.infolist() if
                          Path(i.filename).name.casefold()==MODEL.casefold()]
            if len(candidates) != 1 or candidates[0].file_size > LIMIT:
                raise ValueError("need exactly one FLAME 2023 Open model member")
            payload = archive.read(candidates[0])
    elif path.name.casefold() == MODEL.casefold():
        payload = src
    else:
        raise ValueError("supply FLAME2023Open.zip or "+MODEL)
    if payload.lstrip()[:1] == b"<":
        raise ValueError("expected an Open model, received a web page")
    if sha256(payload).hexdigest()!=OPEN_HASH:
        raise ValueError("unrecognised FLAME Open version, refusing to decode")
    decoded = _NumericReader(io.BytesIO(payload), encoding="latin1").load()
    if not isinstance(decoded,dict):
        raise ValueError("missing FLAME numeric data")
    return decoded, sha256(payload).hexdigest()


def numeric(a, shape, *, index=False):
    if isinstance(a, _Record):
        a = a.fields.get("x")
    if not isinstance(a, np.ndarray) or a.shape != shape or a.dtype.kind not in ("iu" if index else "f"):
        raise ValueError(f"expected numeric array {shape}")
    if not np.isfinite(a).all():
        raise ValueError("non-finite model data")
    return a.astype(np.int64 if index else float, copy=False)


def joint_regressor(record):
    if not isinstance(record,_Record):
        return numeric(record,(5,5023))
    fields = record.fields
    if fields["_shape"] != (5,5023):
        raise ValueError("wrong joint regressor dimensions")
    n = len(fields["data"])
    ptr = numeric(fields["indptr"],(5024,),index=True)
    ids = numeric(fields["indices"],(n,),index=True)
    values = numeric(fields["data"],(n,))
    if ptr[0]!=0 or ptr[-1]!=n or (np.diff(ptr)<0).any() or ids.min()<0 or ids.max()>=5:
        raise ValueError("invalid sparse column pointers")
    out = np.zeros((5,5023))
    np.add.at(out, (ids, np.repeat(np.arange(5023), np.diff(ptr))), values)
    return out


class OpenHead:
    """Identity, expression and pose are independent input channels."""
    def __init__(self, raw):
        self.base = numeric(raw["v_template"],(5023,3))
        self.faces = numeric(raw["f"],(9976,3),index=True)
        self.shape = numeric(raw["shapedirs"],(5023,3,400))
        self.identity_count = 300
        self.pose = numeric(raw["posedirs"],(5023,3,36))
        self.weights = numeric(raw["weights"],(5023,5))
        self.reg = joint_regressor(raw["J_regressor"])
        tree = numeric(raw["kintree_table"],(2,5),index=True)
        if not np.array_equal(tree[0,1:], [0,1,1,1]) or not np.array_equal(tree[1],np.arange(5)):
            raise ValueError("unexpected root, neck, jaw, eye kinematics")
        if self.faces.min()<0 or self.faces.max()>=5023 or not np.allclose(self.weights.sum(1),1):
            raise ValueError("unexpected face indices or skin weights")
        if not .1 < np.ptp(self.base[:,0]) < .32:
            raise ValueError("unexpected head scale")

    def forward(self, *, identity=(), expression=(), jaw=0., gaze=0., turn=0.):
        """Finite vectors in model units. Jaw, gaze and neck yaw in radians."""
        coefs = np.zeros(self.identity_count+100)
        for start, cap, value in [(0,self.identity_count,identity),(self.identity_count,100,expression)]:
            arr = np.asarray(value,float)
            if arr.ndim != 1 or len(arr)>cap or not np.isfinite(arr).all():
                raise ValueError("invalid identity or expression vector")
            coefs[start:start+len(arr)] = arr
        if not np.isfinite([jaw,gaze,turn]).all():
            raise ValueError("invalid pose")
        v = self.base + self.shape @ coefs
        joints = self.reg @ v
        local = Rotation.from_rotvec([[0,0,0],[0,turn,0],[jaw,0,0],[0,gaze,0],[0,gaze,0]]).as_matrix()
        v = v + self.pose @ (local[1:]-np.eye(3)).ravel()
        rot, joint_pos = local.copy(), joints.copy()
        for k, parent in enumerate([0,1,1,1],1):
            rot[k] = rot[parent] @ local[k]
            joint_pos[k] = joint_pos[parent] + rot[parent] @ (joints[k]-joints[parent])
        offset = joint_pos - (rot @ joints[...,None])[...,0]
        return np.einsum("nj,jab,nb->na", self.weights, rot, v, optimize=True) + self.weights @ offset

    def verify(self):
        """Probe every identity axis, then the four public comparison poses."""
        if self.identity_count != 300:
            raise ValueError("full verification requires the original 300 identity axes")
        neutral = self.forward()
        if not np.allclose(neutral,self.base,atol=1e-7):
            raise ValueError("rest pose does not reproduce the template")
        validation = self._verify_identity(neutral)
        cases = {"identity":{"identity":[1.]}, "emotion":{"expression":[1.4]},
                 "mouth":{"jaw":.12}, "gaze":{"gaze":.24}, "turn":{"turn":.23}}
        joints = self.reg @ neutral
        states = {"v":neutral, "faces":self.faces, "joints":joints,
                  "eyes":joints[[4,3]], "weights":self.weights}
        controls = {}
        for tag, params in cases.items():
            p = self.forward(**params)
            reset = self.forward()
            if not np.isfinite(p).all() or not np.array_equal(reset,neutral):
                raise ValueError(f"{tag} changed the neutral state")
            mm = 1000*np.linalg.norm(p-neutral,axis=1)
            if mm.max() < 1.e-4:
                raise ValueError(f"{tag} inactive")
            controls[tag] = {
                "inputs":params, "rms_mm":np.sqrt(np.mean(mm**2)), "max_mm":mm.max(),
                "reset_max_mm":1000*np.linalg.norm(reset-neutral,axis=1).max(),
                "mean_mm_by_joint":(mm @ self.weights/self.weights.sum(axis=0)).tolist(),
                "count_over_001mm":int((mm>.001).sum())}
            states[tag] = p
        return states, controls, validation

    def _verify_identity(self, neutral):
        # Compare actual one-hot responses with their declared blend directions.
        # A zero-pose LBS pass multiplies the rest points by the skin row sums.
        # Normalize each response for rank tests so PCA tail scale has no effect.
        basis = self.shape.reshape(-1, 400)
        lengths = np.linalg.norm(basis, axis=0)
        if not np.isfinite(lengths).all() or np.any(lengths == 0):
            raise ValueError("inactive identity or expression axis")
        scaled = basis / lengths
        gram = scaled.T @ scaled
        eigen_threshold = 1.e-10
        rank = int(np.count_nonzero(np.linalg.eigvalsh(gram[:300,:300]) > eigen_threshold))
        if rank != 300:
            raise ValueError(f"dependent identity axes, rank {rank}")
        joint_rank = int(np.count_nonzero(np.linalg.eigvalsh(gram) > eigen_threshold))
        if joint_rank != 400:
            raise ValueError(f"dependent identity or expression axes, joint rank {joint_rank}")

        row_sum = self.weights.sum(1)[:, None]
        rms, reset_max, response_max = [], 0., 0.
        for i, unit in enumerate(np.eye(300)):
            delta = self.forward(identity=unit) - neutral
            reset = self.forward() - neutral
            expected = self.shape[:,:,i] * row_sum
            error_mm = 1000*np.linalg.norm(delta-expected,axis=1).max()
            drift_mm = 1000*np.linalg.norm(reset,axis=1).max()
            if not np.isfinite(error_mm) or error_mm > 1.e-8:
                raise ValueError(f"identity {i} disagrees with declared shape axis")
            if not np.isfinite(drift_mm) or drift_mm != 0.:
                raise ValueError(f"identity {i} failed to reset")
            rms.append(1000*np.linalg.norm(delta)/np.sqrt(len(delta)))
            if rms[-1] <= 0.:
                raise ValueError(f"identity {i} inactive")
            reset_max = max(reset_max, drift_mm)
            response_max = max(response_max, error_mm)
        # Independently exercise the boundary channels (299 and 300) and both signs.
        beta, psi = np.zeros(300), np.zeros(100)
        beta[[0,299]] = [.25,-.7]
        psi[[0,99]] = [1.4,-.5]
        mixed = self.forward(identity=beta,expression=psi)
        expected = neutral + (self.shape @ np.r_[beta,psi]) * row_sum
        mix_error = 1000*np.linalg.norm(mixed-expected,axis=1).max()
        if not np.isfinite(mix_error) or mix_error > 1.e-8 or not np.array_equal(self.forward(),neutral):
            raise ValueError("identity/ expression boundary mismatch")
        return {"tested_axes":len(rms), "rank":rank, "joint_rank":joint_rank,
                "normalized_gram_eigenvalue_threshold":eigen_threshold,
                "axis_rms_mm":rms, "reset_max_mm":reset_max,
                "response_error_max_mm":response_max, "mixed_error_max_mm":mix_error}


def probe(path, expected, out_dir):
    raw, model_digest = unpack(path,expected)
    mesh, metrics, validation = OpenHead(raw).verify()
    out_dir.mkdir(parents=True,exist_ok=True)
    archive = out_dir/"open-controls.npz"
    np.savez_compressed(archive,**mesh)
    report = {"release":"FLAME 2023 Open", "source":ORIGINAL, "release_sha256":expected.lower(),
              "model_sha256":model_digest, "copyright":"Max-Planck-Gesellschaft",
              "probe_sha256":sha256(archive.read_bytes()).hexdigest(),
              "identity_count":300, "expression_count":100, "identity_validation":validation,
              "joint_order":["root","neck","jaw","left_eye","right_eye"],
              "terms":LICENSE, "license":"https://creativecommons.org/licenses/by/4.0/",
              "citation":PAPER, "changes":"Independent numerical evaluation of head controls; no texture.",
              "vertex_count":len(mesh["v"]), "triangles":len(mesh["faces"]), "controls":metrics}
    target = out_dir/"full-open-report.json"
    target.write_text(json.dumps(report,indent=2,allow_nan=False)+"\n",encoding="utf8")
    print("Verified 300 identity axes and four comparison poses.", target)


if __name__=="__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("model",type=Path)
    cli.add_argument("--sha256",required=True,help="Digest of the supplied Open ZIP or PKL")
    cli.add_argument("--out",type=Path,default=Path(__file__).resolve().parents[3]/"artifacts/age-human-m1/head")
    args = cli.parse_args()
    probe(args.model,args.sha256,args.out)
