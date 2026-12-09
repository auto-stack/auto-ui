//! PLAN-1103: the generated-world **A2R** producer.
//!
//! Input is the behavior-assembly **combined source** (transport + API
//! provider + author world + entry) the AC world lane already consumes. The
//! checked Auto package is lowered by `ace-a2x-rust` into a Rust cdylib:
//! module globals become statics, the module init chain becomes
//! `a2r.world.main.v1`, and every `Frame` entry gets an `i32`-word wrapper.
//! No interpreter/VM runs the world; the Play host keeps its queue/GPU.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ace_a2x_core::Ty;
use ace_a2x_rust::{lower_language_program, print_program};
use ace_core::source::ast::TypeWord;
use ace_core::source::packages::{
    PackageModuleInput, GENERATED_WORLD_CAPABILITY, PACKAGES_CAPABILITY,
};
use ace_core::source::SourceProfile;
use ace_core::verify::ModuleGlobalsPlan;
use ace_native::acmod::generated_world::{Frame, ScalarKind, WORLD_ENTRY};
use serde::{Deserialize, Serialize};

pub(super) const A2R_WORLD_ABI: &str = "a2r.world/1";

#[derive(Deserialize, Serialize)]
struct Receipt {
    abi: String,
    source_sha256: String,
    module_sha256: String,
    entries: Vec<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn arg_count(frame: Frame) -> usize {
    match frame {
        Frame::Call => 0,
        Frame::CallInt | Frame::CallFloat => 1,
        Frame::Read(count) => count,
        Frame::Scalar { args, .. } | Frame::Transaction { args, .. } => args.len(),
    }
}

fn result_kind(frame: Frame) -> Option<ScalarKind> {
    match frame {
        Frame::Read(_) => Some(ScalarKind::Int),
        Frame::Scalar { result, .. } => result,
        Frame::Transaction { result, .. } => Some(result),
        Frame::Call | Frame::CallInt | Frame::CallFloat => None,
    }
}

fn arg_expr(ty: Ty, words: &mut usize) -> Option<String> {
    let index = *words;
    let expr = match ty {
        Ty::I32 | Ty::I8 | Ty::U8 | Ty::U32 => format!("p{index}"),
        Ty::Bool => format!("(p{index} != 0)"),
        Ty::F32 => format!("f32::from_bits(p{index} as u32)"),
        Ty::I64 | Ty::U64 => format!(
            "((p{index} as u32 as u64) | ((p{} as u32 as u64) << 32))",
            index + 1
        ),
        Ty::F64 => format!(
            "f64::from_bits((p{index} as u32 as u64) | ((p{} as u32 as u64) << 32))",
            index + 1
        ),
        _ => return None,
    };
    *words += if matches!(ty, Ty::I64 | Ty::U64 | Ty::F64) {
        2
    } else {
        1
    };
    Some(expr)
}

fn result_body(ty: Ty, call: &str) -> Option<(String, &'static str)> {
    Some(match ty {
        Ty::Unit => (
            format!("match {call} {{ Ok(_) => 0, Err(_) => -1 }}"),
            "i32",
        ),
        Ty::I32 | Ty::I8 | Ty::U8 | Ty::U32 | Ty::I64 | Ty::U64 => (
            format!("match {call} {{ Ok(v) => v as i64, Err(_) => i64::MIN }}"),
            "i64",
        ),
        Ty::F32 | Ty::F64 => (
            format!("match {call} {{ Ok(v) => v.to_bits() as i64, Err(_) => i64::MIN }}"),
            "i64",
        ),
        Ty::Bool => (
            format!("match {call} {{ Ok(v) => v as i64, Err(_) => i64::MIN }}"),
            "i64",
        ),
        _ => return None,
    })
}

/// Build an A2R module for a self-contained generated world (mixed regions).
pub fn build_generated_world(
    source: &str,
    frames: &BTreeMap<String, Frame>,
    out: &Path,
) -> Result<(), String> {
    build(source, frames, out, &BTreeMap::new(), &[])
}

/// Build the A2R world cdylib for an assembled behavior source.
///
/// `source` is the behavior-assembly combined source; `tables` and
/// `float_locals` are the same facts the AC world build consumes.
pub(super) fn build(
    source: &str,
    frames: &BTreeMap<String, Frame>,
    out: &Path,
    tables: &BTreeMap<String, ScalarKind>,
    float_locals: &[&str],
) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let caps = [
        PACKAGES_CAPABILITY,
        GENERATED_WORLD_CAPABILITY,
        "ac.runtime.text.v1",
    ]
    .map(str::to_owned);
    let table_types: BTreeMap<String, TypeWord> = tables
        .iter()
        .map(|(name, kind)| {
            (
                name.clone(),
                match kind {
                    ScalarKind::Int => TypeWord::Int,
                    ScalarKind::Float => TypeWord::Float,
                },
            )
        })
        .collect();
    let bound = ace_core::source::packages::bind_generated_world_with_locals(
        PackageModuleInput {
            package: "world".into(),
            version: "1.0.0".into(),
            id: "generated".into(),
            source: source.into(),
            provider: None,
        },
        WORLD_ENTRY,
        &caps,
        ace_core::source::cst::FrontBudget::WORK_OWNED_64MIB,
        &table_types,
        float_locals,
    )
    .map_err(|e| format!("{}: {}", e.diagnostic.code, e.diagnostic.message))?;
    let resolved = ace_core::source::adapter::resolve_auto_package(&bound.program, &caps)
        .map_err(|ds| format!("{ds:?}"))?;
    ace_core::source::typecheck_with(&resolved, SourceProfile::Auto)
        .map_err(|ds| format!("{ds:?}"))?;
    let parts = ace_core::source::adapter::emit_resolved_packages_parts_profile(
        &resolved,
        &bound,
        "packages",
        SourceProfile::Auto,
    )
    .map_err(|ds| format!("{ds:?}"))?;
    let mut checked =
        ace_core::verify::verify_auto_language(parts.bundle).map_err(|ds| format!("{ds:?}"))?;
    checked.set_module_globals(ModuleGlobalsPlan {
        init_order: bound.init_order.clone(),
        init_fns: bound
            .module_init_order
            .iter()
            .filter_map(|key| bound.module_init_fns.get(key).cloned())
            .collect(),
        facts: bound
            .globals
            .iter()
            .map(|(symbol, decl)| ace_core::verify::GlobalFact {
                symbol: symbol.clone(),
                name: decl.name.clone(),
                mutable: decl.mutable,
            })
            .collect(),
    });
    let view =
        ace_a2x_core::SemanticView::from_checked(&checked).map_err(|e| format!("view: {e:?}"))?;
    let app_start = view
        .functions()
        .iter()
        .find(|f| f.source_name.ends_with("_app_start"))
        .map(|f| f.source_name.clone())
        .ok_or_else(|| "generated world has no app_start".to_string())?;
    let program = lower_language_program(&view, &app_start).map_err(|e| format!("lower: {e:?}"))?;

    let mut lib = String::from(
        "// AUTO-GENERATED by ace-a2x-rust (A2R generated world) — DO NOT EDIT.\n\
         #![allow(unused_variables, unused_mut, dead_code, non_upper_case_globals, non_snake_case)]\n",
    );
    if program.coll {
        lib.push_str(&ace_a2x_rust::coll::language_runtime_source(&program.marks));
    } else {
        lib.push_str(&ace_a2x_rust::record_text_runtime_source(&program.marks));
    }
    lib.push_str(&print_program(&program));

    let mut init_calls = String::new();
    for name in &program.init_fns {
        init_calls.push_str(&format!("    let _ = {name}()?;\n"));
    }
    lib.push_str(&format!(
        "#[export_name = \"a2r.world.main.v1\"]\npub extern \"C\" fn a2r_world_main() -> i32 {{\n    \
         match (|| -> A2xResult<i32> {{\n{init_calls}        Ok(0)\n    }})() {{ Ok(_) => 0, Err(_) => -1 }}\n}}\n\n"
    ));

    let mut entries = vec!["main".to_string()];
    for (name, frame) in frames {
        let Some(function) = program
            .functions
            .iter()
            .find(|f| f.name.ends_with(&format!("_{name}")))
        else {
            return Err(format!("world frame `{name}` has no lowered function"));
        };
        let mut words = 0usize;
        let mut args = Vec::with_capacity(function.params.len());
        for param in &function.params {
            let expr = arg_expr(param.ty, &mut words).ok_or_else(|| {
                format!("world frame `{name}` param type `{}`", param.ty.as_str())
            })?;
            args.push(expr);
        }
        let expected = arg_count(*frame);
        if words != expected {
            return Err(format!(
                "world frame `{name}` takes {expected} carrier(s), lowered {}",
                words
            ));
        }
        let call = format!("{}({})", function.name, args.join(", "));
        let (body, ret) = result_body(function.result, &call).ok_or_else(|| {
            format!(
                "world frame `{name}` result type `{}`",
                function.result.as_str()
            )
        })?;
        let params: Vec<String> = (0..expected).map(|i| format!("p{i}: i32")).collect();
        let prelude = if name == "_ag_tick" {
            "a2x_coll_reset_budget(); "
        } else {
            ""
        };
        lib.push_str(&format!(
            "#[export_name = \"a2r.world.{name}.v1\"]\npub extern \"C\" fn a2r_world_{name}({}) -> {ret} {{\n    {prelude}{body}\n}}\n\n",
            params.join(", ")
        ));
        entries.push(name.clone());
    }
    let stem = "world.a2rmod";
    let rs_path = out.join(format!("{stem}.rs"));
    std::fs::write(&rs_path, &lib).map_err(|e| e.to_string())?;
    let dll_name = format!("{stem}.dll");
    let rs_name = format!("{stem}.rs");
    let dll_path = out.join(&dll_name);
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let mut cmd = std::process::Command::new(rustc);
    cmd.args([
        "--edition",
        "2021",
        "--crate-name",
        "a2r_world",
        "--crate-type",
        "cdylib",
        "-C",
        "opt-level=2",
        "-C",
        "debuginfo=0",
        "-C",
        "strip=debuginfo",
    ])
    .arg("--remap-path-prefix")
    .arg(format!("{}=a2r", out.display()));
    #[cfg(windows)]
    cmd.args(["-C", "link-arg=/DEBUG:NONE"]);
    let compiled = cmd
        .args(["-o", &dll_name, &rs_name])
        .current_dir(out)
        .output()
        .map_err(|e| format!("spawn rustc: {e}"))?;
    if !compiled.status.success() {
        return Err(format!(
            "world rustc failed:\n{}",
            String::from_utf8_lossy(&compiled.stderr)
        ));
    }
    let bytes = std::fs::read(&dll_path).map_err(|e| e.to_string())?;
    let receipt = Receipt {
        abi: A2R_WORLD_ABI.to_string(),
        source_sha256: sha256_hex(source.as_bytes()),
        module_sha256: sha256_hex(&bytes),
        entries,
    };
    std::fs::write(
        out.join(format!("{stem}.json")),
        serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

type Call0 = extern "C" fn() -> i32;
type Call1 = extern "C" fn(i32) -> i32;
type Call2 = extern "C" fn(i32, i32) -> i32;
type Call3 = extern "C" fn(i32, i32, i32) -> i32;
type Call4 = extern "C" fn(i32, i32, i32, i32) -> i32;
type Read0 = extern "C" fn() -> i64;
type Read1 = extern "C" fn(i32) -> i64;
type Read2 = extern "C" fn(i32, i32) -> i64;
type Read3 = extern "C" fn(i32, i32, i32) -> i64;
type Read4 = extern "C" fn(i32, i32, i32, i32) -> i64;

pub struct A2rWorld {
    copy: PathBuf,
    library: Option<libloading::Library>,
    calls: BTreeMap<String, (Frame, String)>,
    initialized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arg {
    Int(i32),
    Float(f32),
}

#[allow(dead_code)]

impl A2rWorld {
    pub fn open(
        dir: &Path,
        source: &str,
        frames: &BTreeMap<String, Frame>,
    ) -> Result<Self, String> {
        let receipt_text =
            std::fs::read_to_string(dir.join("world.a2rmod.json")).map_err(|e| e.to_string())?;
        let receipt: Receipt = serde_json::from_str(&receipt_text).map_err(|e| e.to_string())?;
        if receipt.abi != A2R_WORLD_ABI {
            return Err(format!("a2r.world.mismatch: abi `{}`", receipt.abi));
        }
        if receipt.source_sha256 != sha256_hex(source.as_bytes()) {
            return Err("a2r.world.mismatch: source differs".into());
        }
        let dll = dir.join("world.a2rmod.dll");
        let bytes = std::fs::read(&dll).map_err(|e| e.to_string())?;
        if sha256_hex(&bytes) != receipt.module_sha256 {
            return Err("a2r.world.mismatch: module bytes differ".into());
        }
        if receipt.entries.len() != frames.len() + 1 {
            return Err("a2r.world.mismatch: frame count differs".into());
        }
        let copy = dir.join(format!(
            "world.{}.{}.a2rmod.dll",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::copy(&dll, &copy).map_err(|e| e.to_string())?;
        let library = unsafe { libloading::Library::new(&copy) }
            .map_err(|e| format!("load {}: {e}", copy.display()))?;
        let mut calls = BTreeMap::new();
        for (name, frame) in frames {
            let ordinal = receipt
                .entries
                .iter()
                .position(|entry| entry == name)
                .ok_or_else(|| format!("a2r.world.mismatch: missing `{name}`"))?;
            calls.insert(
                name.clone(),
                (*frame, format!("a2r.world.{}.v1", receipt.entries[ordinal])),
            );
        }
        Ok(Self {
            copy,
            library: Some(library),
            calls,
            initialized: false,
        })
    }

    pub fn result_kind(&self, name: &str) -> Result<Option<ScalarKind>, String> {
        if name == "main" {
            return Ok(None);
        }
        self.calls
            .get(name)
            .map(|(frame, _)| result_kind(*frame))
            .ok_or_else(|| format!("unknown generated entry {name:?}"))
    }

    pub fn invoke(&mut self, name: &str, args: &[Arg]) -> Result<Option<Arg>, String> {
        let is_init = name == "main";
        if is_init == self.initialized {
            return Err("generated world requires main exactly once".into());
        }
        let (frame, symbol) = if is_init {
            (Frame::Call, "a2r.world.main.v1".to_string())
        } else {
            self.calls
                .get(name)
                .cloned()
                .ok_or_else(|| format!("unknown generated entry {name:?}"))?
        };
        let expected = arg_count(frame);
        if args.len() != expected {
            return Err(format!("incorrect arguments for {name:?}"));
        }
        let words: Vec<i32> = args
            .iter()
            .map(|arg| match arg {
                Arg::Int(value) => *value,
                Arg::Float(value) => value.to_bits() as i32,
            })
            .collect();
        let address = unsafe {
            self.library
                .as_ref()
                .expect("world library")
                .get::<*const ()>(symbol.as_bytes())
                .map_err(|e| format!("symbol `{symbol}`: {e}"))?
                .into_raw()
        };
        let (status, value) = if result_kind(frame).is_some() {
            let value = unsafe {
                match words.as_slice() {
                    [] => std::mem::transmute::<_, Read0>(address)(),
                    [a] => std::mem::transmute::<_, Read1>(address)(*a),
                    [a, b] => std::mem::transmute::<_, Read2>(address)(*a, *b),
                    [a, b, c] => std::mem::transmute::<_, Read3>(address)(*a, *b, *c),
                    [a, b, c, d] => std::mem::transmute::<_, Read4>(address)(*a, *b, *c, *d),
                    _ => return Err("generated entry carries too many words".into()),
                }
            };
            (if value == i64::MIN { -1 } else { 0 }, value)
        } else {
            let status = unsafe {
                match words.as_slice() {
                    [] => std::mem::transmute::<_, Call0>(address)(),
                    [a] => std::mem::transmute::<_, Call1>(address)(*a),
                    [a, b] => std::mem::transmute::<_, Call2>(address)(*a, *b),
                    [a, b, c] => std::mem::transmute::<_, Call3>(address)(*a, *b, *c),
                    [a, b, c, d] => std::mem::transmute::<_, Call4>(address)(*a, *b, *c, *d),
                    _ => return Err("generated entry carries too many words".into()),
                }
            };
            (status, 0)
        };
        if status != 0 {
            return Err(format!("generated entry {name:?} returned {status}"));
        }
        self.initialized = true;
        Ok(result_kind(frame).map(|kind| match kind {
            ScalarKind::Int => Arg::Int(value as i32),
            ScalarKind::Float => Arg::Float(f32::from_bits(value as u32)),
        }))
    }

    pub fn command(&mut self, name: &str, arg: Option<Arg>) -> Result<(), String> {
        if self.result_kind(name)?.is_some() {
            return Err(format!("generated callback {name:?} returns a value"));
        }
        let args = arg.into_iter().collect::<Vec<_>>();
        self.invoke(name, &args).map(|_| ())
    }

    pub fn read(&mut self, name: &str, args: &[i32]) -> Result<i32, String> {
        if self.result_kind(name)? != Some(ScalarKind::Int) {
            return Err(format!("generated getter {name:?} does not return Int"));
        }
        let args: Vec<_> = args.iter().copied().map(Arg::Int).collect();
        match self.invoke(name, &args)? {
            Some(Arg::Int(value)) => Ok(value),
            _ => Err(format!("generated getter {name:?} returned no int")),
        }
    }
}

impl Drop for A2rWorld {
    fn drop(&mut self) {
        if let Some(library) = self.library.take() {
            drop(library);
        }
        let _ = std::fs::remove_file(&self.copy);
    }
}
