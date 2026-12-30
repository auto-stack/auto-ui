"""Exercise one already prepared desktop projection with real Iced Tree::diff."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(probe, folder, reuse):
    started = time.perf_counter()
    folder.mkdir(parents=True)
    exe = probe / 'probe.exe'
    binding = json.loads((probe / 'probe.json').read_bytes())
    if (binding["mode"] != "time" or digest(exe) != binding["probe"]
            or digest(Path(__file__).with_suffix(".rs")) != binding["grid"]):
        raise ValueError("prepare the current time probe before running")
    output = folder / "samples.json"
    env = {k:v for k,v in os.environ.items() if not k.startswith(("AUTOUI_", "AUTO_VM_", "AACE_PERF_"))}
    env.update(AACE_PERF_GRID=str(int(reuse)), AACE_PERF_OUT=str(output),
               AUTO_VM_STORAGE_FILE=str(folder / 'profile.json'))
    with (folder / "process.log").open("wb") as log:
        subprocess.run([exe], cwd=folder, env=env, check=True, timeout=8.7,
                       stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
    data = json.loads(output.read_bytes())
    if len(data["ns"]) != 50 or bool(data["counts"][1]) != reuse:
        raise ValueError("incorrect projection control")
    data.update(binding=binding, reuse=reuse, elapsed=time.perf_counter()-started)
    (folder/'result.json').write_text(json.dumps(data, indent=2), encoding='utf8')
    return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("probe", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--reuse", action="store_true")
    args = parser.parse_args()
    print(run(args.probe.resolve(), args.out.resolve(), args.reuse)["counts"])
