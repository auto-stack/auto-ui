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
- The static runtime must provide the three context exports recorded in
  the receipt. Each `App::new()` creates a live root with its own state,
  cache, storage, and allocation arena. Clones share their original root.
  `App::open_at(path)` selects a JSON profile without changing the process
  environment. Give independent windows distinct paths to keep their saved
  profiles separate. Windows deliberately using the same path merge changed
  keys within the process. Already open peers keep their in-memory values
  until reopened. Simultaneous writes to the same key use the last save.
- Roots can move between threads. The runtime serializes native operations
  for the duration of a handler and its field reads, or an uncached getter.
  File writes and rendering occur outside that critical section. Dropping
  the last clone releases guest state and retires its runtime context.
- An initial event and stale clones refresh the full component. Otherwise the
  write bitmap selects field reads. Changed values invalidate their cached
  getters. Storage version checks avoid reading every key on ordinary input.

## Calendar A2R control

For a separate native control build, use an unchanged AutoCalendar checkout,
the same Windows SDK (also containing a2r_std and serde), Auto CLI, the
matching AutoUI tool, Pillow and the Windows resource compiler. The script
stages tracked inputs, uses Calendar's native generator and in-process event
repository, and defaults to the tiny-skia renderer unless ICED_BACKEND is
explicitly configured. The backend here is A2R.

```powershell
python -B tools/ac-desktop/calendar_a2r.py --root $root --project "$root/auto-calendar" --auto $auto --auto-ui-tool $uiTool --sdk $sdk --out "$out/calendar"
python -B -c "import subprocess as sp; sp.run([r'$out/calendar/bin/auto-calendar.exe', '--self-check'], check=True, timeout=8)"
```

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
run the already prepared binary. This exercises interleaved windows, storage
isolation, four worker threads, shared profiles and independent release.
The local plan records the integration
harness and results. `--benchmark` replaces main with `measure.rs` for
measurement only. Do not ship those instrumented executables.

## Multiple roots and the official view frontend

Each static instance has its own address, context lease and projection
cache. Cloning an instance keeps the same root. Give unrelated persistent
profiles different files. Storage versions and in-memory keys belong to
the active root. Calls into one static image are serialized.

Build the optional desktop frontend in the AutoUI tree and the event
compiler in the AutoLang tree with the same offline toolchain.

```powershell
cargo build --offline --release -p auto-ui-compiler --bin ac-surface
cargo build --offline --release -p ace-native --bin ac-store-bridge
```

For the static path above, append `--surface $env:AC_SURFACE_BIN` to
`build.py`. This uses the official dialect, AURA, native view builder
and source hashes. The scalar state and call adapter is still required.
The presence of a surface manifest does not imply a linkable AC program.

To check declaration coverage pass absolute paths to all front units and
imported components. The JSON contains one entry per widget. Do not pass a
build directory as a source glob.

```powershell
& $env:AC_SURFACE_BIN "$out/surface.json" @units
python -B test_surface.py -v
```

Set both AC_SURFACE_BIN and AC_BRIDGE_BIN to the built binaries for the
full offline regression set. The tests include an actual COFF build.

## Native Store interoperation

`calendar_a2r.py` stages the unmodified tracked Calendar sources, then
builds its merged native host. Point `$root` at the sibling checkouts
including auto-todo. Run the following twice with distinct output paths.
For the A2R control omit the last two arguments.

```powershell
python -B calendar_a2r.py --root $root --project "$root/auto-calendar" --auto $auto --auto-ui-tool $uiTool --sdk $sdk --out $out --ac-surface $env:AC_SURFACE_BIN --ac-bridge $env:AC_BRIDGE_BIN
```

`store_root.link_app_root` accepts the sibling components and helper
functions of an existing native host. It replaces the generated App
definition, emits a typed root from the original inputs and generates an
`events.obj` to link into that host. Pass the full input graph including
file-dialog, command-palette and pagination for Edit, and the navigation
filetree package for Jade. The caller must link the object in the same
compilation as the returned Rust source. See `surface.json` and
`events.json` in the output directory for the exact event partition.

By default every business handler must lower to AC Store operations.
`allow_native=True` explicitly permits whole handlers that use other
language features to remain with the native host. The manifest reports
every such handler and unused message declaration. The comparison modes retain
the native Store, helpers, service and child implementations. Benchmark
and label these targets separately from a standalone AC application.

## Static application and native Calendar host

The Calendar adapter also accepts a full AC application receipt. This
uses the same AutoUI graph, native repository and typed child controls.
The adapter removes both generated Rust message handlers and the entire
Rust Store implementation, preserves the model for projection, and binds
the AC state, events and list accessors at static link time. It still
uses the Calendar project's A2R host generator. The `ac-store-bridge`
event object is not part of this mode.

Prepare the compiler, static-host archives, AutoUI frontend and SDK as
above. Set `$version` from the unchanged Calendar `pac.at`, `$acNative`
to ac-native.exe, and `$runtime` to the matching static-host library
directory. Use distinct empty output locations for the package and EXE.

```powershell
$project = "$root/auto-calendar"
$flags = @("build-package", "$project/src/front", "--entry", "app::app",
    "--version", $version, "--release", "--static", "--output", $package,
    "--support-lib", "$runtime/ac_text_runtime.lib",
    "--support-lib", "$runtime/ace_collections_runtime.lib",
    "--theme", "$project/vendor/themes/themes.at",
    "--package", "workitemsfp=$root/auto-todo/src/front/components",
    "--package", "stylekit=$project/vendor/stylekit/src/front",
    "--back-api", "$project/src/back/api.at")
& $acNative @flags
python -B calendar_a2r.py --root $root --project $project --auto $auto --auto-ui-tool $uiTool --sdk $sdk --out $out --ac-surface $env:AC_SURFACE_BIN --ac-receipt "$package/app.acstatic.json"
& "$out/bin/auto-calendar.exe" --self-check
```

Use a clean temporary profile for the self-check. Require the process
to return zero, including destruction of every active root. The local
service routes call the merged native backend. AutoTodo integration
requires a separate configured service.


## Native Edit and Jade comparisons

`editor_desktop.py` builds Windows x64 release executables in a new output
directory. It stages tracked sources from `auto-jade` or
`auto-edit/specs/auto-edit`, including their local packages. The comparison modes
run the Rust emitter once at build time and embed the merged backend.
`ac-store` additionally builds an AC COFF object and generates the App
component through the AutoUI surface. Edit requires full event lowering.
Jade explicitly permits native handlers. Inspect `surface.json` for the
emitted handler sets. Both comparison modes retain the native Store.

Use a matching local SDK with the code editor, AutoDown and native dialog
features. `$runtime` holds the matching `libauto_ui_runtime.rlib` and
`libautodown_core.rlib`. The versioned Windows file service for Jade comes
from the host runtime. If the SDK contains several log versions, select
the rlib used by that SDK. Supply the application's original Windows icon.

```powershell
$common = @("--root", $root, "--sdk", $sdk, "--runtime", $runtime,
    "--auto", $auto, "--ui-tool", $uiTool, "--rc", $rc, "--log-lib", $logLib)
$bridge = @("--ac-surface", $surface, "--ac-bridge", $bridgeTool)
python -B editor_desktop.py edit a2r @common --icon $editIcon --out "$out/edit-a"
python -B editor_desktop.py edit ac-store @common @bridge --icon $editIcon --out "$out/edit-m"
python -B editor_desktop.py jade a2r @common --host $hostLib --icon $jadeIcon --out "$out/jade-a"
python -B editor_desktop.py jade ac-store @common @bridge --host $hostLib --icon $jadeIcon --out "$out/jade-m"
```

The executable lives under `bin`. `build.json` records source hashes,
the generator and timings. `--emit-only` stops before rustc. Release
builds use the synchronous production entry and default to Tiny Skia
when the caller does not specify an Iced renderer.

## Static editor host validation

The static guest adapter accepts collection and text-only context families.
A text context cannot own a row list. The generated editor host restricts
dispatch to the declared synchronous subset in the package receipt.
Table 8 adds editor operations, including one extended frame with eleven
arguments. Table 9 adds open and save dialogs. Build the test executable from
`editor_host_tests.rs` against the same runtime as `editor_ops_tests.rs`.
For a linked root, use `emit_root.py` and include `editor_host.rs` and
`ac_root.rs` as sibling modules alongside `__native_editor_ops`. Use the
matching editor bridge, outline and anchor implementations in that module.
The editor host rejects unimplemented services. For combined editor and backend requests, supply both the API contract and native implementation.

To exercise a native guest against the real registry, build
`fixtures/editor-root` as a release static package with entry `app::app`
and both matching runtime libraries. Run the emitter on its receipt,
set `AC_EDITOR_OUT` to the resulting absolute directory and compile
`editor_link_probe.rs` with the editor SDK, serde_json, autodown_core
and the generated `@link.rsp`. Run the executable in a clean profile.
The probe changes one of two live roots, verifies text and JSON replies,
drops that root and checks the remaining state. It does not test sharing
a single editor key across independent operating system windows.

## Static editor integration

`editor_desktop.py edit ac-static` and the corresponding Jade command
accept the same SDK, project and icon arguments as the comparisons.
Supply `--ac-surface` plus `--ac-native` and `--support-dir` to compile the
application and its local dependencies directly from the staged project.
The support directory contains the matching AC text and collection libraries.
To reuse a separately verified release package, substitute `--ac-receipt`
for the compiler and support directory. For example, with the variables
from the native comparisons above, use

```powershell
$static = @("--ac-surface", $surface, "--ac-native", $acNative, "--support-dir", $acLibs)
python -B editor_desktop.py edit ac-static @common @static --icon $editIcon --out "$out/edit-static"
python -B editor_desktop.py jade ac-static @common @static --host $hostLib --icon $jadeIcon --out "$out/jade-static"
```

This experimental target requires the typed
native controls and backend. It checks module hashes before linking and
has no fallback to an A2R Store. The target can fail at package generation,
projection or runtime. A generated manifest alone does not qualify an
application for release. Omitted handlers, including an absent initialization
dependency, block linking. Verify the actual window and file workflow before
using any result outside the test profile.

Table 10 uses `desktop_services.txt` and `editor_desktop_ops.rs`. Compile
`editor_desktop_ops_tests.rs` as a test with the editor SDK in an isolated
profile. The additional extension slots are used only by services 75 and
88. Use a dedicated temporary plugin directory. No installed provider is
needed for the catalog and missing-provider tests.

For the combined API regression, compile `fixtures/editor-api` with the
Edit project's original `src/back/api.at` as `--back-api`. Run
`emit_root.py` with `--api` pointing to that contract and `--native` to
the matching generated Rust source. Stage the original `fsys` and
`api_impl` modules in `backend.rs` next to the emitted files. Compile
`editor_api_probe.rs` with `AC_EDITOR_OUT` set to this directory and use
the same linker response and editor SDK as the other linked probe. Run
from a fresh temporary directory. It checks Unicode file creation, update,
readback, registered editor text, second-root isolation and rejected
external or wrong-method requests.

## Independent Calendar, Edit and Jade builds

Build `ac-native` and `ac-services` from the matching `ace-native` release,
then build `ac-surface` from `auto-ui-compiler`. The Windows x64 desktop SDK
uses `auto-native-std`. The registry portion of `auto-generation-core`
can be built without web generation. Use matching AutoUI, language, host,
editor and AutoDown libraries built with the same Rust toolchain.

Run in this directory. Supply a precompiled x64 icon/version resource for
the chosen app. The output directory must be fresh. The workspace contains
sibling application checkouts and their imported packages.

```powershell
python -B independent.py calendar --workspace $workspace `
    --ac-native $native --ac-services $services --ac-surface $surface `
    --support $staticLibDir --sdk $cargoReleaseDir --runtime $uiLibDir `
    --host $hostRlib --autodown $autoDownRlib --resource $appRes --out $output
```

The other profiles are `edit` and `jade`. The build records source hashes,
timings, tool arguments and executable hash under the output directory.
Only the resulting EXE is needed for the desktop checks. Calendar accepts
`--self-check` and uses a temporary data root for that check.

AC emits native App and Store objects plus a native service object. AutoUI
generates typed controls, child components and frontend helpers from its
own parsed declarations. The host is compiled with rustc. Each local
request calls a statically linked endpoint with its own value stack.
The service ABI checks object and source hashes, supported operations,
arities, and route signatures. A new operation needs an implementation
and an import declaration. This service path currently covers the three
tested trees with flat back modules and synchronous GET/POST contracts.
Arbitrary async services and other targets require additional coverage.
Older adapter paths are retained for compatibility.

The independent path validates the full static receipt before choosing
the Rust adapters needed by public events and native children. It archives
the verified COFF set with the toolchain's rust-lld so only reachable
members need to enter the EXE. The archive is a build input only.

Each root has its own state and projection cache. List accessors get
bounded capacity hints from the previous image. Hints do not establish
identity or equality. Each row is reread, with one checked retry for
growth, before comparing the actual bytes. Several Stores may reuse a field name.
The static package must qualify shared names by type. Child aliases
resolve by type within their module and dispatch to the owning root.
Duplicate fields within a type, mismatched declarations, ambiguous
unqualified access and missing event signatures fail generation.

Set `AC_SERDE_JSON_RLIB` to the absolute path of the SDK's serde_json rlib
to compile and run the native list accessor tests on x64 Windows.
Set `AC_SURFACE_BIN` and `AC_BRIDGE_BIN` and run
`python -B -m unittest discover` for the offline desktop suite.

Use a matching ac-services with --routes support. independent.py writes
every exposed route into routes.json, including dynamically selected
endpoints. The service compiler checks the complete source first, then
retains the transitive calls and required constants. Without --routes the
compiler keeps the complete module set. Do not derive the set from a
benchmark trace. The static ABI also supports checked record arguments
and serialized record state. See the native code generation semantics
in docs/specs/runtime/native-codegen-semantics.md.

For a smaller host use `independent.py --compact-host` with the same
build inputs. It uses Rust `opt-level=z` and a single codegen unit for
the host, which may increase compile time. Default builds retain
`opt-level=s` and eight units. Neither choice changes the AC backend.
Service builds keep intrinsic arms required by the verified imports.
An unrecognized pattern stays in the binary. Nested service arguments
borrow caller slots until modified. Writes and checks remain synchronous.
