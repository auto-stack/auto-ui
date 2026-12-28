"""Build the Windows x64 AutoCalc pilot. All inputs are read-only, outputs are local."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time
from bindings import adapt, overlay, projections

HERE = Path(__file__).resolve().parent


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def write(p, text):
    p.write_bytes(text.encode("utf8"))


def read(p):
    return p.read_text(encoding='utf-8-sig')


def link(lib, native, ac, run, exe):
    deps = ['auto_ui_runtime', 'auto_host_runtime', 'serde_json']
    if ac:
        deps += ['libloading', 'sha2', 'tempfile']
    args = ['rustc', '--edition=2021', '--crate-name', 'auto_calc', '-Awarnings',
            '-Copt-level=s', '-Cstrip=symbols', '-Ccodegen-units=16', '-Cembed-bitcode=no',
            f'-Ldependency={lib}/deps', '-Clink-arg=/STACK:67108864', f'-Clink-arg={native}/calc.res']
    for name in deps:
        dep, = (lib/'deps').glob(f'lib{name}-*.rlib')
        args.extend(['--extern', f'{name}={dep}'])
    paths = {d.parent for d in (lib/'build').glob('*/out/**/*.lib')}
    paths.update(d.parent for d in (Path.home()/'.cargo/registry/src').glob(
        '*/windows_x86_64_msvc-*/lib/windows.*.lib'))
    args.extend(f'-Lnative={d}' for d in sorted(paths))
    run('link', args+[native/'src/main.rs', '-o', exe], native)


def ac_entry(project):
    entry = read(project/'desktop/entry.rs')
    storage = entry[entry.index('fn native_storage('):entry.index('fn check_native(')]
    main = entry[entry.index('fn main('):]
    # Init of the real component syncs the AC setting directly.
    main = main.replace('    theme::set_dark_mode(App::new().dark_mode);\n', '')
    return '\n'.join([read(HERE/'host.rs'), storage, read(HERE/'check.rs'), main])


def assemble(native, src, module, project, env):
    path = native/'src/main.rs'
    binding = read(path)
    receipt = module/'app.acmod.json'
    env.update(AUTO_AC_RECEIPT=str(receipt), AUTO_AC_LIBRARY=str(module/'app.acmod.dll'))
    data = json.loads(read(receipt))
    build = data['build']
    if (build['profile'], build['opt_level'], build['target']) != (
            'release', 'speed', 'x86_64-pc-windows-msvc') or not data.get('storage_exports'):
        raise ValueError("need optimized AC package with storage")
    expected = {"app::" + f.stem: sha(f) for f in (project/"src/front").glob("*.at")}
    if not expected or {m["key"]: m["source_sha256"] for m in data["modules"]} != expected:
        raise ValueError("AC module does not match the input graph")
    if sha(module/'app.acmod.dll') != data["module"]["sha256"]:
        raise ValueError("AC image does not match its receipt")
    program = adapt(binding, projections(src, binding), src, data)
    shutil.copyfile(HERE/'guest.rs', native/'src/guest.rs')
    write(path, program + ac_entry(project))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for key in ('project', 'out', 'sdk', 'auto', 'ui-tool', 'root', 'rc'):
        p.add_argument('--'+key, required=True, type=lambda v: Path(v).resolve(strict=False))
    p.add_argument('--ac', type=Path, help="ac-native.exe. Omit for A2R baseline")
    p.add_argument('--runtime', type=Path, help="directory containing AC release .lib files")
    p.add_argument('--benchmark', action='store_true', help='instrumented build, never for distribution')
    a = p.parse_args()
    if a.ac and not a.runtime:
        p.error('--ac requires --runtime')
    project, out = a.project, a.out
    if out == project or project in out.parents:
        p.error('build outside of project')
    version = re.search(r'(?m)^version:\s*"([^"]+)"', read(project/'pac.at'))[1]
    out.mkdir(parents=True, exist_ok=False)
    exe = out/'bin/auto-calc.exe'
    exe.parent.mkdir()
    env = dict(os.environ, CARGO_PKG_VERSION=version, RUST_MIN_STACK='33554432',
               CARGO_NET_OFFLINE='true', AUTO_WEB_ROOT=str(a.root/'auto-web'), TEMP=str(out), TMP=str(out))
    calls = {}

    def run(label, call, cwd):
        t = time.perf_counter()
        with (out/(label+'.log')).open('wb') as log:
            proc = subprocess.run(call, stdout=log, stderr=subprocess.STDOUT, cwd=cwd, env=env)
        ms = (time.perf_counter()-t)*1000
        calls[label] = dict(command=list(map(str, call)), ms=ms, exit=proc.returncode)
        print(label, round(ms, 2), proc.returncode, flush=True)
        write(out/'calls.json', json.dumps(calls, indent=2))
        proc.check_returncode()

    start = time.perf_counter()
    run('emit', ['node', project/'scripts/build-portable-inputs.mjs', '--autostack-root', a.root,
                 '--build-root', out, '--emit-only', '--auto', a.auto, '--auto-ui-tool', a.ui_tool], out)
    native = out/'native'
    source = native/'src/main.rs'
    run('icon', [a.rc, '/nologo', '/fo', 'calc.res', 'calculator.rc'], native)
    ui_hash = sha(source)
    front = project/'src/front'
    if a.ac:
        src = read(front/'app.at')
        module = out/'module'
        overlay_path = out/'computed.json'
        write(overlay_path, json.dumps(overlay(projections(src, read(source))), ensure_ascii=False))
        run('ac', [a.ac.resolve(), 'build-package', front, '--entry', 'app::app', '--version', version,
                   '--release', '--output', module, '--support-lib', a.runtime.resolve()/'ac_text_runtime.lib',
                   '--support-lib', a.runtime.resolve()/'ace_collections_runtime.lib',
                   '--theme', project/'vendor/themes/themes.at', '--overlay', overlay_path], out)
        assemble(native, src, module, project, env)
    if a.benchmark:
        code = read(source)
        if code.count('fn main()') != 1:
            raise ValueError("can't instrument this entry")
        write(source, code.replace('fn main()', 'fn original_main()') + '\n' + read(HERE/'measure.rs'))
    link(a.sdk, native, bool(a.ac), run, native/'auto-calc.exe')
    (native/'auto-calc.exe').rename(exe)
    summary = dict(compile_ms=(time.perf_counter()-start)*1000, exe_bytes=exe.stat().st_size,
                   exe_sha256=sha(exe), ui_sha256=ui_hash, instrumented=a.benchmark,
                   inputs={str(f): sha(f) for f in sorted(front.glob('*.at'))},
                   rustc=subprocess.check_output(['rustc','-V'], text=True).strip())
    write(out/'build.json', json.dumps(summary, indent=2))
    print('built', exe, round(summary['compile_ms']), summary['exe_bytes'])


if __name__ == '__main__':
    main()
