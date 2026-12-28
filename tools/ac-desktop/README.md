# Windows AC desktop pilot

Build a standalone Windows x64 AutoCalc from its unchanged source tree.
The default AC path reads the view declarations, invokes the native package
compiler and statically links the result to the window. It never invokes
Node, Auto CLI, A2R, a web frontend, or a runtime compiler. The program
contains native AutoUI/Iced controls and the linked AC application code.

## Prepare offline build inputs

Use Python 3.10+, a matching MSVC Rust toolchain and Windows SDK resource
compiler. Supply the Cargo release directory of a compatible AutoUI desktop
SDK with the matching static library outputs under `build`, Windows import
libraries in the local Cargo registry, and one rlib per required dependency
under `deps`. The common crates are auto_ui_runtime, auto_host_runtime and
serde_json. AC uses tempfile for atomic state persistence. The optional
legacy dynamic backend also uses libloading and sha2.

In the AutoLang worktree build the tool and the static-host runtime.
Use a dedicated Cargo target directory. Do not mix freestanding and
static-host archives.

```powershell
cargo build --offline --locked --release -p ace-native --bin ac-native
cargo build --offline --locked --profile runtime-release -p ace-text-runtime -p ace-collections-runtime --features ace-collections-runtime/static-host
```

Set the path variables below to your checkout, compiler output, runtime
output, SDK, resource compiler and an unused directory outside the project.
In the AutoUI worktree run the following.

```powershell
$common = @('--project', "$root/auto-calc", '--sdk', $sdk, '--rc', $rc)
python -B tools/ac-desktop/build.py @common --out "$out/ac" --ac "$target/release/ac-native.exe" --runtime "$target/runtime-release"
```

The result is `$out/ac/bin/auto-calc.exe`. Deploy only that executable.
Each invocation requires a fresh output directory. The driver records the
calls, source hashes, view inventory and ac.static/1 link receipt alongside
the build. Assembly checks source, overlay, theme, field and call signatures,
and each COFF and library digest. Rust code receives direct symbol references.
No application DLL is embedded or extracted. Windows system libraries still
load normally.

For the A2R control supply Node, Auto CLI and a matching AutoUI tool that
includes the grouping fix. It runs the existing product emitter in a staging
directory. Both builds share the desktop SDK, icon, Rust release flags and
the Calc desktop entry.

```powershell
$emitter = @('--root', $root, '--auto', $auto, '--ui-tool', $uiTool)
python -B tools/ac-desktop/build.py @common @emitter --out "$out/a2r"
```

The previous loadable-component experiment is available with `--ac` plus
`--dynamic`, the emitter parameters, and the old in-process runtime archive.

## Contract and limits

- `native_view.py` handles the Calc declarations directly. It resolves
  computed types from source functions and literal branches and emits
  typed native widgets, styles, actions, named and keyboard dispatch,
  theme metadata, and state snapshots. The standalone root is scrollable.
  Source functions and computed expressions execute in AC.
- The adapter supports the single App widget, simple scalar fields,
  single-payload messages, literal storage keys, one-line computed values
  and current Calc declarative grammar. It is separate from the A2R path.
  It does not implement the entire Auto language or change default builds
  of other applications.
- The in-process runtime has one active root per image. An initial event
  and stale shared clones refresh the full component. Otherwise the AC write
  bitmap selects field reads. Only changed values invalidate their dependent
  cached getters. The storage version avoids querying the store on ordinary
  input and merges changes into existing local JSON after successful writes.
  Storage touches may include redundant writes. Crashes never cause the
  application to retry through an interpreter.

## Verification

```powershell
python -B -m unittest discover -s tools/ac-desktop -p "test*.py"
python -B -c "import subprocess as sp; sp.run([r'$out/ac/bin/auto-calc.exe', '--self-check'], check=True, timeout=8)"
```

The executable self-check uses isolated storage and verifies keys, decimal
and scientific calculations, input routing, programmer expressions, a real
view build and restoration. For a deeper test compile the generated source
with `static_guest_tests.rs` as a child module, `--test --cfg ac_sync_metrics`
and the same static response file. Use a fresh AUTO_VM_STORAGE_FILE and
run the already prepared binary. The local plan records the integration
harness and results. `--benchmark` replaces main with `measure.rs` for
measurement only. Do not ship those instrumented executables.
