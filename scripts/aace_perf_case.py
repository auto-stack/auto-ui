"""Measure one prepared calc case. No compiler or cargo subprocesses."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import time
from statistics import median

CASES = ('add', 'precedence', 'decimal', 'fraction', 'word', 'root',
         'digit', 'preview', 'equal', 'mode')


def run(project, folder, case, n):
    start = time.perf_counter()
    folder.mkdir(parents=True)
    exe = project / 'probe.exe'
    binding = json.loads((project / 'probe.json').read_bytes())
    if hashlib.sha256(exe.read_bytes()).hexdigest() != binding['probe']:
        raise RuntimeError("probe does not match its manifest")
    env = {k: v for k, v in os.environ.items() if not k.startswith(('AUTOUI_', 'AUTO_VM_', 'AACE_PERF_'))}
    env.update(AUTO_VM_STORAGE_FILE=str(folder/'profile.json'), AACE_PERF_CASE=case,
               AACE_PERF_N=str(n), AACE_PERF_OUT=str(folder/'samples.json'))
    with (folder/'process.log').open("wb") as log:
        subprocess.run([exe], cwd=folder, env=env, timeout=8.7, check=True,
                       stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
    data = json.loads((folder/'samples.json').read_bytes())
    if data['n'] != n or data['case'] != case or len(data['result']['ns']) != n:
        raise RuntimeError("missing samples")
    t = data['result']['ns']
    rows = list(zip(*t)) if isinstance(t[0], list) else [t]
    p50 = [median(a) for a in rows]
    p95 = [sorted(a)[math.ceil(.95*n)-1] for a in rows]
    report = dict(case=case, n=n, binding=binding, wall=time.perf_counter()-start, p50=p50, p95=p95)
    (folder/'result.json').write_text(json.dumps(report, indent=2), encoding='utf8')
    return report


if __name__ == '__main__':
    arg = argparse.ArgumentParser(description=__doc__)
    arg.add_argument("probe", type=Path)
    arg.add_argument("folder", type=Path)
    arg.add_argument("case", choices=CASES)
    arg.add_argument("n", type=int)
    opts = arg.parse_args()
    if opts.n <= 0:
        arg.error("n must be positive")
    print(run(opts.probe.resolve(), opts.folder.resolve(), opts.case, opts.n)['p50'])
