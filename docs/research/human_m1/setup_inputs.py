"""Prepare the offline Anny and HM08 inputs. The default mode is read-only.

python -B docs/research/human_m1/setup_inputs.py --check
python -B docs/research/human_m1/setup_inputs.py --install

--install fetches only missing files. Use a Python 3.14 x64 CPU environment
for the pinned dependencies. If the base stack is missing, --install creates
a dedicated virtual environment. Use the printed interpreter in later steps.
This helper does not install the optional FLAME or SMPL family models.
"""
import argparse
import hashlib
from importlib import metadata
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from urllib.request import urlopen
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[3]
DEPS = ROOT / "artifacts/age-human-m1/deps/anny"
P4 = ROOT / "artifacts/age-p4/source"
WHEEL = DEPS / "anny-0.6.2-py3-none-any.whl"
DIGEST = "bad70bdc2be0dfa9880d60129c3a1339678f08f493184f637dc2825c3e27b8d2"
URL = ("https://files.pythonhosted.org/packages/5d/da/"
       "f0c21b55e0880e19dc109fc7f414447e2e78101068ebf6368ede77b1c958/" + WHEEL.name)
UPSTREAM = ("https://raw.githubusercontent.com/makehumancommunity/makehuman/"
            "a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data/")
# Byte for byte with the raw CC0 inputs of age-hm08-bake.py. Do not normalize EOL.
SOURCES = {
    "3dobjs/base.obj": (1749303, "8e761e6624b8f54536409135d1636da63b32486a90d4897f84e121d144f6fb4c"),
    "rigs/default.mhskel": (117790, "99f179bce0aa850b45d4191a1d0d234c5851f881c057439470ded3bddf729a24"),
    "rigs/default_weights.mhw": (897521, "0f3641d651ae3d00ad6b4ccee43142edb109d3bd909d27d9e4139ef1beed8625"),
}
TARGET = DEPS / "py"
RUNTIME = DEPS / "runtime"
PYTHON = RUNTIME / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
LOCAL = {"roma": "1.8.1", "safetensors": "0.8.0", "trimesh": "5.2.5", "warp-lang": "1.20.1"}
BASE = {"numpy": "2.5.1", "scipy": "1.18.0", "torch": "2.14.0+cpu",
        "Pillow": "12.3.0", "requests": "2.34.2", "PyYAML": "6.0.3"}


def materialize(path, size, expected, url, install, bundled=None):
    if path.exists():
        if path.stat().st_size != size or hashlib.sha256(path.read_bytes()).hexdigest() != expected:
            raise ValueError(f"{path} differs from the pinned input. Preserve it and inspect separately.")
        return
    if not install:
        raise FileNotFoundError(f"Missing {path}. Use --install to fetch missing inputs.")
    if bundled is None:
        with urlopen(url, timeout=150) as source:
            data = source.read(size+1)
    else:
        data = bundled
    if len(data) != size or hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"Incorrect size or SHA-256 for {url}")
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as handle:
        handle.write(data)


def pip(python, *args):
    subprocess.run([str(python), "-B", "-m", "pip", "--isolated", "--disable-pip-version-check",
                    "install", "--no-cache-dir", "--only-binary=:all:", "--no-compile",
                    "--index-url", "https://pypi.org/simple", *args], check=True)


def runtime(install):
    python = PYTHON if PYTHON.is_file() else Path(sys.executable)
    # Query package metadata only, without activating or importing the model.
    def missing(interpreter):
        code = ("from importlib import metadata as m; import json,sys; "
                "d={p.name.lower() for p in m.distributions() if p.name}; "
                "print(json.dumps([s for s in sys.argv[1:] if s.lower() not in d]))")
        return json.loads(subprocess.check_output([str(interpreter), "-B", "-c", code, *BASE]))
    absent = missing(python)
    if not absent:
        return python
    if not install:
        raise ValueError(f"Missing Python dependencies {absent}. Use --install to create an isolated environment.")
    if not PYTHON.is_file():
        subprocess.run([sys.executable, "-B", "-m", "venv", str(RUNTIME)], check=True)
    pip(PYTHON, "--extra-index-url", "https://download.pytorch.org/whl/cpu",
        *(f"{k}=={v}" for k, v in BASE.items()))
    if missing(PYTHON):
        raise ValueError("Incomplete CPU runtime")
    return PYTHON


def verify_package(directory, wheel):
    packages = {p.name: p.version for p in metadata.distributions(path=[str(directory)])}
    for name, version in {"anny": "0.6.2", **LOCAL}.items():
        if packages.get(name) != version:
            raise ValueError(f"{name}=={version} required in {directory}. Leave mismatched installs intact.")
    count = 0
    for member in wheel.namelist():
        if member.startswith("anny/") and not member.endswith("/"):
            if (directory/member).read_bytes() != wheel.read(member):
                raise ValueError(f"{member} differs from the pinned wheel")
            count += 1
    return count


def prepare(install):
    materialize(WHEEL, 47711600, DIGEST, URL, install)
    with ZipFile(WHEEL) as wheel:
        for rel, (size, digest) in SOURCES.items():
            # The same base.obj ships as part of the verified CC0 MPFB2 data.
            data = wheel.read("anny/data/mpfb2/"+rel) if rel == "3dobjs/base.obj" else None
            materialize(P4/Path(rel).name, size, digest, UPSTREAM+rel, install, data)
        python = runtime(install)
        if install and not TARGET.exists():
            with tempfile.TemporaryDirectory(dir=DEPS) as stage:
                staged = Path(stage) / "py"
                pip(python, "--no-deps", "--target", str(staged), str(WHEEL),
                    *(f"{k}=={v}" for k, v in LOCAL.items()))
                verify_package(staged, wheel)
                staged.rename(TARGET)
        count = verify_package(TARGET, wheel)
    print(json.dumps(dict(verified_anny_files=count, wheel_sha256=DIGEST,
                          verified_cc0_files=len(SOURCES), python=str(python)), indent=2))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = cli.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Offline read-only verification (default)")
    mode.add_argument("--install", action="store_true", help="Prepare missing inputs from the pinned sources")
    prepare(cli.parse_args().install)
