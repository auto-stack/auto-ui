# Windows AC desktop pilot

`build.py` accepts the unchanged AutoCalc 2.1.1 project and emits a native
`bin/auto-calc.exe`. This is a local pilot for one root component on Windows x64.
The script does not install the program or publish it.

## Prerequisites

Prepare Python 3.10+, Node, the MSVC toolchain, Windows SDK resource compiler,
the Auto CLI and AutoUI emitter, and a compatible prebuilt release SDK. Point
`--sdk` at the Cargo release directory, with one matching rlib per dependency,
the native library outputs in `build`, and the corresponding Windows import
libraries under the local Cargo registry. Build the SDK with the same rustc
as the app. The pilot reuses the SDK from the offline A2R build. The extra
rlibs for AC are libloading, sha2 and tempfile. Supply a fresh output directory
outside the input checkout.

In the AutoLang worktree prepare the compiler and the two support libraries.
The examples use PowerShell 7 and the default Cargo target directory.

```powershell
cargo build --offline --locked --release -p ace-native --bin ac-native
cargo build --offline --locked --profile runtime-release -p ace-text-runtime -p ace-collections-runtime --features ace-collections-runtime/in-process
```

Run this in the AutoUI worktree. Set the path variables to match the local
installation. Choose a new output path for every build.

```powershell
$common = @('--project', "$root/auto-calc", '--root', $root,
  '--sdk', $sdk, '--auto', "$root/auto-man/target/debug/auto.exe",
  '--ui-tool', $uiTool, '--rc', $rc)
python -B tools/ac-desktop/build.py @common --out "$out/ac" --ac "$lang/target/release/ac-native.exe" --runtime "$lang/target/runtime-release"
python -B tools/ac-desktop/build.py @common --out "$out/a2r"
```

`--ac` selects Cranelift speed optimization for application logic. Omitting it
builds the original A2R baseline. Both use the same static Rust UI emitter,
icon, theme and release link settings. The app's existing emitter normalizes
input bindings and scrolling in its own staging directory. AC reads the original
`src/front` tree directly. The AC adapter discards generated Rust handlers,
getters and free calculation functions before rustc. All user messages and
computed properties go to the AC component. The host retains generated widget
construction, message types, named dispatch and keyboard routing. The receipt
binds original source hashes, build-only input and native image identity.

The final PE contains both the receipt and a native module. At startup the
host materializes this image in a unique temporary directory, checks its
SHA-256 and ABI and uses the Windows loader. Normal shutdown unloads the
module before deleting the directory. An abrupt process kill may leave
temporary files. Deploy only the file under `bin`. Source, build tools and
the development VM are unnecessary at runtime.

## Verification

```powershell
python -B -m unittest discover -s tools/ac-desktop -p test_bindings.py
python -B -c "import subprocess as sp; sp.run([r'$out/ac/bin/auto-calc.exe', '--self-check'], check=True, timeout=8)"
```

The self-check uses an isolated storage file. It covers keyboard routing,
text input, decimal and scientific evaluation, bitwise calculations, a view
build and mode/history restoration. For real ABI tests precompile
`guest_tests.rs` using `rustc --test`, the three rlibs serde_json, sha2,
libloading and the absolute `AUTO_AC_RECEIPT` path. Place the matching module
beside the resulting test binary and run with `AC_TEST_WANT_STORAGE=1`.
Never include an instrumented `--benchmark` build in distribution.
It replaces main with `measure.rs`. Set `AUTO_VM_STORAGE_FILE` to a new
scratch path on every invocation and pass a workload and repeat count.

## Scope

Bindings target the existing Calc emitter contract and its single-line
computed expressions, simple state and payload types and literal storage keys.
They do not form a general Auto parser. The current entry, mode logic,
self-check and resource names are Calc-specific. Unsupported message or state
shapes, unknown inputs, projection cycles and mismatched modules are errors.
The AC build still requires the Rust UI emitter on the build machine.
Neither the compiler nor the UI plugin selection is changed globally.
