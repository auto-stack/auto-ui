"""Link a static AC root and native service object to the AutoUI desktop SDK."""
from pathlib import Path
import json
import re
import shutil
import editor_service
import emit_root
import linked_store
import rust_sidecar
import service_link

HERE = Path(__file__).resolve().parent


def entry(pac):
    def value(key, default):
        m = re.search(rf'^{key}:\s*"([^"]+)"', pac, re.M)
        return m[1] if m else default
    title = value("title_zh", value("title", value("name", "AutoUI")))
    window = value("window", "")
    settings = {"AUTO_VM_TITLE": title, "ICED_BACKEND": "tiny-skia"}
    if window:
        settings["AUTO_VM_WINDOW"] = window
    setup = '\n'.join(f'if std::env::var_os("{k}").is_none() {{ std::env::set_var("{k}", {json.dumps(v,ensure_ascii=False)}); }}'
                      for k, v in settings.items())
    return """
fn install_generated_ui_host() {
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();
}
fn main() -> auto_ui_runtime::ui::AppResult<()> {
    install_generated_ui_host();
""" + setup + """
    auto_ui_runtime::ui::iced::run_app::<App>()
}
"""


def calendar_desktop(source, project, version):
    """Match the desktop presentation and switches in Calendar's build-native.py.

    Its adapt() also rewrites A2R backend code and explicitly requires api_impl.
    Keep only the desktop presentation contract here. AC supplies the repository.
    """
    source = source.replace('format!("{}", wd)', 'wd.as_str().unwrap_or_default().to_owned()')
    source = source.replace(r'format!("{}\n{}", "●".to_string()', 'format!("{}  {}", "●".to_string()')
    source = source.replace('w-full min-h-screen bg-muted/30 text-foreground',
                            'w-full min-h-screen bg-background text-foreground')
    source = source.replace('border-primary bg-primary/5 rounded-lg items-stretch',
                            'border-primary bg-accent rounded-lg items-stretch')
    source = source.replace('self.store.wi_error.clone()',
                            'if self.store.wi_error.contains("WORK_ITEMS_FP_CRED") { '
                            '"请先连接 AutoTodo 行动项服务".to_owned() } else { self.store.wi_error.clone() }')
    setup = '    install_generated_ui_host();'
    source = source.replace(setup, setup + """
    if std::env::args().any(|arg| arg == "--self-check") { return calendar_self_check(); }
    if std::env::args().any(|arg| arg == "--version") { println!("{}", """ +
                            json.dumps('AutoCalendar ' + version) + """); return Ok(()); }
""")
    return source + '\n' + (project/'scripts/native-smoke.rs').read_text('utf-8-sig')


def link(surface, manifest, obj, project, inputs, out, *, async_services=False, async_read=()):
    out.mkdir(parents=True, exist_ok=True)
    package = json.loads(manifest.read_bytes())
    required = set()
    source = linked_store.linked_surface(surface, out, inputs, package, required_events=required)
    root = emit_root.generate(package, required_events=required)
    services = package.get('host_services', [])
    calendar = 'crate::calendar_host::bind' in root
    http = any(item['symbol'].startswith('auto.http.') for item in services)
    modules = ''
    if async_read:
        import async_ui
        if not calendar:
            raise ValueError('async reads require an HTTP-only desktop root')
        routes = service_link.declared_routes((project/'src/back/api.at').read_text('utf8'), True)
        reads = async_ui.bindings(async_read, package, routes)
        source = async_ui.wire(source, out, reads)
        async_services = True
    if async_services and not http:
        raise ValueError('async services require application HTTP imports')
    if http:
        if obj is None:
            raise ValueError('the desktop component imports a service, but no object was supplied')
        modules = service_link.stage(obj, project/'src/back', out, package, calendar,
                                     async_services=async_services, async_ui=bool(async_read))
    elif obj is not None:
        raise ValueError('unexpected service object for an application without API imports')
    (out/'ac_root.rs').write_text(root, 'utf8')
    args = emit_root.link_args(package, manifest.parent, out/'link.rsp')
    if services and not calendar:
        (out/'editor_host.rs').write_text(editor_service.adapter(package), 'utf8')
        modules += 'mod editor_host;\n'
        if 'mod __native_editor_ops {' not in source:
            ui = HERE.parents[1]/'crates/auto-ui-compiler/src/ui_gen'
            source += '\nmod __native_editor_ops {\n' + '\n'.join(
                (ui/f'editor_{name}.rs').read_text('utf8') for name in ('bridge','anchor','outline')) + '\n}\n'
        if package['host']['table_abi'] == 'ac.host.table/10':
            shutil.copyfile(HERE/'editor_desktop_ops.rs', out/'desktop_ops.rs')
            modules += '#[path="desktop_ops.rs"] mod __ac_desktop_ops;\n'
    prelude = """use auto_ui_runtime::ui::{Component, View};
mod ac_root;
"""
    result = prelude + modules + source + entry((project/'pac.at').read_text('utf8'))
    if calendar:
        result = calendar_desktop(result, project, package['build']['version'])
    if http:
        args.append('-Clink-arg=' + str(obj))
    return result, args


def sources(workspace, app):
    project = workspace / ('auto-' + app)
    if app == 'edit':
        project = project / 'specs/auto-edit'
    files = sorted((project / 'src/front').rglob('*.at'))
    theme = None if app == 'edit' else project / 'vendor/themes/themes.at'
    packages = {}
    tree = workspace / 'auto-lang/packages/blueprints/navigation/filetree'
    if app == 'calendar':
        todo = workspace / 'auto-todo/src/front/components'
        files.append(todo / 'fp_schedule_tasks_panel.at')
        packages.update(workitemsfp=todo, stylekit=project / 'vendor/stylekit/src/front')
    else:
        if app == 'edit':
            components = workspace / 'auto-ui/packages'
            for name in ('file-dialog', 'command-palette', 'pagination'):
                packages[name.replace('-', '_')] = components / name
            files.extend(components / p for p in (
                'file-dialog/file_dialog.at', 'command-palette/command_palette.at',
                'command-palette/palette_data.at', 'command-palette/palette_search.at',
                'pagination/pagination_control.at'))
        else:
            files.extend(tree / p for p in ('tree_util.at', 'tree_icon.at'))
        packages['bps.navigation.filetree'] = tree
    return project, files, packages, theme


def archive_objects(out, package):
    """Archive the verified COFF set so the linker selects reachable units.

    Rustc and LLVM Lib consume different response-file syntaxes. Only use
    the local, hash-checked paths written by emit_root.link_args.
    """
    import subprocess
    args = (out/'link.rsp').read_text('utf8').splitlines()
    count = len(package['link']['objects'])
    if not count or not all(arg.startswith('-Clink-arg=') for arg in args):
        raise ValueError('missing or malformed AC link inputs')
    paths = [arg.removeprefix('-Clink-arg=') for arg in args[:count]]
    if any('"' in path or not path.endswith('.obj') for path in paths):
        raise ValueError('expected verified AC COFF objects')
    sysroot = subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip()
    lld = Path(sysroot)/'lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe'
    if not lld.is_file():
        raise FileNotFoundError(lld)
    objects = out/'objects.rsp'
    objects.write_text(''.join(f'"{path}"\n' for path in paths), 'utf8')
    lib = out/'components.lib'
    subprocess.run([lld, '-flavor', 'link', '/lib', '/machine:x64',
                    '/out:' + str(lib), '@' + str(objects)], cwd=out, check=True)
    return ['-Clink-arg=' + str(lib), *args[count:]]


def host_profile(compact):
    # These settings affect only the Rust desktop adapter. The AC object
    # archive, service object and precompiled SDK stay byte-identical.
    return ['-Copt-level=z', '-Cstrip=symbols', '-Ccodegen-units=1'] if compact else [
        '-Copt-level=s', '-Cstrip=symbols', '-Ccodegen-units=8']


def flags(opts):
    deps = opts.sdk / 'deps'
    args = ['rustc', '--edition=2021', '--crate-name', 'auto_' + opts.app,
            '--cfg', 'feature="ui-iced"', '-Awarnings', '--error-format=short',
            '-Ldependency=' + str(deps), '-Ldependency=' + str(opts.runtime),
            '-Ldependency=' + str(opts.autodown.parent)]
    libs = {'auto_ui_runtime': opts.runtime / 'libauto_ui_runtime.rlib',
            'auto_host_runtime': opts.host, 'autodown_core': opts.autodown}
    for name in ('serde_json', 'serde', 'auto_val'):
        (libs[name],) = deps.glob('lib' + name + '-*.rlib')
    for name, path in libs.items():
        args.extend(['--extern', name + '=' + str(path.resolve(strict=True))])
    args += ['-Clinker=rust-lld.exe', *host_profile(getattr(opts, 'compact_host', False)),
             '-Cembed-bitcode=no', '-Clink-arg=/STACK:268435456', '-Clink-arg=/DEBUG:NONE',
             '-Clink-arg=/OPT:REF', '-Clink-arg=/OPT:ICF', '-Clink-arg=/SUBSYSTEM:WINDOWS',
             '-Clink-arg=/ENTRY:mainCRTStartup', '-Clink-arg=' + str(opts.resource)]
    native = {p.parent for p in (opts.sdk / 'build').glob('*/out/**/*.lib')}
    import os
    cargo = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo'))
    native.update(p.parent for p in cargo.glob('registry/src/*/windows_x86_64_msvc-*/lib/windows.*.lib'))
    return args + ['-Lnative=' + str(p) for p in sorted(native)]


def build(opts):
    import os
    import subprocess
    import time
    started = time.perf_counter()
    out = opts.out
    project, paths, packages, theme = sources(opts.workspace, opts.app)
    if out.is_relative_to(project):
        raise ValueError('the output directory must be outside the application')
    out.mkdir(parents=True, exist_ok=False)
    env = dict(os.environ, CARGO_NET_OFFLINE='true', TEMP=str(out), TMP=str(out),
               RUST_MIN_STACK=str(128 << 20), CARGO_MANIFEST_DIR=str(project))
    pac = project / 'pac.at'
    version = re.search(r'^version:\s*"([^"]+)"', pac.read_text('utf8'), re.M)[1]
    env['CARGO_PKG_VERSION'] = version

    def hashes():
        files = {pac, *paths, *(project / 'src/back').glob('*.at')}
        for pair in rust_sidecar.service_modules(project / 'src/back').values():
            files.update(pair)
        if opts.app == 'calendar':
            files.add(project / 'scripts/native-smoke.rs')
        for folder in packages.values():
            files.update(folder.rglob('*.at'))
        if theme:
            files.add(theme)
        return {str(p): service_link.digest(p) for p in sorted(files)}

    inputs = hashes()
    command = [opts.ac_native, 'build-package', project / 'src/front', '--entry', 'app::app',
               '--version', version, '--release', '--static', '--output', out / 'package']
    for name in ('ac_text_runtime.lib', 'ace_collections_runtime.lib'):
        command += ['--support-lib', opts.support / name]
    if theme:
        command += ['--theme', theme]
    for name, path in packages.items():
        command += ['--package', name + '=' + str(path)]
    command += ['--back-api', project / 'src/back/api.at']
    times = {}

    def run(name, cmd):
        t = time.perf_counter()
        (out / (name + '.json')).write_text(json.dumps(list(map(str, cmd)), indent=2), 'utf8')
        subprocess.run(cmd, env=env, cwd=out, check=True)
        times[name] = time.perf_counter() - t

    run('components', command)
    manifest = out / 'package/app.acstatic.json'
    pkg = json.loads(manifest.read_bytes())
    if any(m['source_sha256'] not in inputs.values() for m in pkg['modules']):
        raise ValueError('untracked source in static component package')
    obj = None
    if any(s['symbol'].startswith('auto.http.') for s in pkg.get('host_services', [])):
        # Keep every declared endpoint, including those selected dynamically.
        api = (project / 'src/back/api.at').read_text('utf8')
        endpoints = sorted({'api.' + name for _, _, name, _ in
                            service_link.declared_routes(api, opts.app == 'calendar')})
        routes = out / 'routes.json'
        routes.write_text(json.dumps(endpoints), encoding='utf8')
        run('services', [opts.ac_services, project / 'src/back', out / 'back',
                         '--routes', routes])
        obj = out / 'back.obj'
    t = time.perf_counter()
    source, extra = link(opts.ac_surface, manifest, obj, project, paths, out,
                         async_services=getattr(opts, 'async_services', False),
                         async_read=getattr(opts, 'async_read', ()))
    code = out / 'desktop.rs'
    code.write_text(source, 'utf8')
    times['ui'] = time.perf_counter() - t
    if inputs != hashes():
        raise ValueError('application inputs changed during build')
    exe = out / ('auto-' + opts.app + '.exe')
    # All original inputs have already passed the receipt hash checks.
    if extra[0] != '@' + str(out/'link.rsp'):
        raise ValueError('unexpected static link response file')
    t = time.perf_counter()
    archived = archive_objects(out, pkg)
    times['archive'] = time.perf_counter() - t
    run('link', flags(opts) + archived + extra[1:] + [code, '-o', exe])
    times['total'] = time.perf_counter() - started
    report = dict(app=opts.app, version=version, profile='release', inputs=inputs,
                  host_flags=host_profile(getattr(opts, 'compact_host', False)),
                  seconds=times, sha256=service_link.digest(exe), bytes=exe.stat().st_size)
    if getattr(opts, 'async_read', ()):
        report['async_read'] = opts.async_read
    if getattr(opts, 'async_services', False) or getattr(opts, 'async_read', ()):
        report['async_services'] = True
    (out / 'build.json').write_text(json.dumps(report, indent=2), 'utf8')
    print(exe, times)


if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('app', choices=('calendar', 'edit', 'jade'))
    for opt in ('workspace', 'ac-native', 'ac-services', 'ac-surface', 'support',
                'sdk', 'runtime', 'host', 'autodown', 'resource', 'out'):
        parser.add_argument('--' + opt, type=lambda x: Path(x).resolve(), required=True)
    parser.add_argument('--compact-host', action='store_true',
                        help='optimize Rust host glue for size with a single codegen unit')
    parser.add_argument('--async-services', action='store_true',
                        help='expose an opt-in FIFO worker API for owned application HTTP requests')
    parser.add_argument('--async-read', action='append', default=[], metavar='EVENT=/path',
                        help='suspend a read-only UI event at its single declared GET')
    build(parser.parse_args())
