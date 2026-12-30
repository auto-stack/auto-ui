"""Explicit, serial release preparation for the three desktop targets."""
from pathlib import Path
import json, subprocess, sys, time, os, platform, hashlib
import psutil

def read(p):
    return json.loads(p.read_bytes())

def save(p, obj):
    p.write_text(json.dumps(obj, ensure_ascii=False, indent=2)+"\n",encoding="utf8")

def prepare(ui, source, folder, target, sdk, front, core, rounds):
    keys = ('AAV','AAC','AA2R')
    folder.mkdir(parents=True, exist_ok=True)
    env = {k:v for k,v in os.environ.items() if not k.startswith(('AUTOUI_','AUTO_VM_','AAC1047_','AAC1055_'))}
    env.update(CARGO_NET_OFFLINE='true', PYTHONUTF8='1')
    machine = dict(system=platform.platform(),cpu=platform.processor(),logical=psutil.cpu_count(),
                   ram=psutil.virtual_memory().total, rust=subprocess.check_output(['rustc','-Vv']).decode(),
                   sdk=read(sdk/'sdk-manifest.json')['sdk_digest'])
    identity = folder/'machine.json'
    if identity.exists() and read(identity) != machine:
        raise ValueError("refusing to mix machine or toolchain configurations")
    save(identity,machine)
    log = folder/'builds.json'
    series = read(log) if log.exists() else []
    sample = 0
    for row in range(rounds):
        for backend in keys[row%3:]+keys[:row%3]:
            out=folder/f'r{row+1}'/backend
            argv=[sys.executable,'-B',ui/'scripts/aace_app.py','--frontend',front,'--source',source,
                  '--sdk',sdk,'--target',target,'--out',out,'--backend',backend.lower(),'--jobs','3']
            if backend=='AAV':
                argv.extend(['--vm-src',core])
            argv=list(map(str,argv))
            sample += 1
            if sample <= len(series):
                previous = series[sample-1]
                if (previous['argv']!=argv or
                    previous['sha256']!=hashlib.sha256((out/'bin/auto-calc.exe').read_bytes()).hexdigest()):
                    raise ValueError('completed sample changed, use a new folder')
                continue

            def busy():
                return [p.pid for p in psutil.process_iter(['name'])
                        if p.info['name'] in ('cargo.exe','rustc.exe','aac1053-compile.exe','aa2r.exe')]
            wait=time.perf_counter()
            while True:
                idle=psutil.cpu_percent(.4)
                # This is an explicit performance run on a shared workstation.
                # Long-lived, low-CPU foreign jobs are logged, not killed.
                if idle < 48 and (not busy() or time.perf_counter()-wait >= 15): break
                time.sleep(.5)
            with open(folder/f'{row+1}-{backend}.log','wb') as f:
                start=time.perf_counter()
                proc=subprocess.Popen(argv,cwd=ui,env=env,stdout=f,stderr=subprocess.STDOUT)
                other=set()
                while proc.poll() is None:
                    try: proc.wait(timeout=1)
                    except subprocess.TimeoutExpired:
                        try:
                            children={p.pid for p in psutil.Process(proc.pid).children(recursive=True)}
                            candidates=set(busy())-children
                            if candidates:
                                children.update(p.pid for p in psutil.Process(proc.pid).children(recursive=True))
                                other.update(pid for pid in candidates-children if psutil.pid_exists(pid))
                        except psutil.Error: pass
                elapsed=time.perf_counter()-start
            if proc.returncode: raise RuntimeError(argv)
            meta=read(out/'build.json')
            sources=[u['source_sha256'] for u in read(out/'code/units.json')['units']]
            if series:
                assert sources==series[0]['sources'] and meta['package']==series[0]['package']
            meta.update(row=row+1,argv=argv,wall_s=elapsed,wait_s=start-wait,before_cpu=idle,
                        concurrent=sorted(other),sources=sources)
            series.append(meta)
            save(folder/'builds.json',series)
            print(row+1,backend,'%.3f'%elapsed,meta['bytes'],sorted(other),flush=True)


if __name__=='__main__':
    prepare(Path(__file__).resolve().parents[1],*(Path(a).resolve() for a in sys.argv[1:7]),int(sys.argv[7]))
