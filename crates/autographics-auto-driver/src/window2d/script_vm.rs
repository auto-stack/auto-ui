//! AutoLang (`.at`) ↔ AGE 2D Scripting Bridge (`AutoScript2dHost`).
//!
//! Compiles `.at` modules straight out of an [`AssetSource`] (directory or
//! `.pck` archive) via `ace-core` → `ace-lowering` → `ace-av-core` (ABC)
//! and dispatches both W2D-16 numeric hooks and W2D-20 node-attached
//! bidirectional `(ctx str) str` command entries inside [`Window2dSession`].

use std::collections::{BTreeMap, BTreeSet};

use ace_av_core::abc::{decode_abc, encode_abc};
use ace_av_core::abc_verify::{self, LoadedModule};
use ace_av_core::contract::{ExecOutcome, Value, TEXT_STR_ENTRY_CAPABILITY};
use ace_av_core::av::{execute_entry_text, execute_with_age_gfx};
use ace_av_core::{execute_entry, mir_verify, CancelFlag, ExecLimits};
use ace_core::source::adapter::compile_language_source;
use ace_core::source::age_resources::CAP_AGE2D_SCRIPT3;
use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_package::compile_age_package;
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
use ace_core::source::AUTO_SOURCE_ADMISSION_CAP;
use ace_lowering::{lower_checked_auto_language, lower_checked_owned};
use agp::assets::AssetSource;
use agp::render2d::tileset::is_safe_relative;

use super::schema::AutoScript2dConfig;

#[path = "fixed_vm.rs"]
mod fixed_vm;
pub(super) use fixed_vm::FixedVm;

const STANDARD_SCRIPT_HOOKS: &[&str] = &[
    "on_ready",
    "on_update_dx",
    "on_update_dy",
    "on_interact",
    "on_sensor_enter",
    "on_signal",
    "on_npc_patrol_x",
    "on_npc_patrol_y",
    "on_hud_score",
];

/// Compiled AutoVM host holding verified ABC bytecode entries for a 2D project.
pub struct AutoScript2dHost {
    modules: usize,
    entries: BTreeMap<String, LoadedModule>,
    text_entries: BTreeMap<String, LoadedModule>,
    limits: ExecLimits,
    cancel: CancelFlag,
}

impl AutoScript2dHost {
    pub fn compile_from_source(
        source: &dyn AssetSource,
        cfg: &AutoScript2dConfig,
    ) -> Result<Self, String> {
        if cfg.modules.is_empty() && cfg.node_scripts.is_empty() {
            return Err("auto_scripts: both modules and node_scripts cannot be empty".into());
        }

        let mut module_count = cfg.modules.len();
        let mut entries = BTreeMap::new();
        let mut compiled_paths = BTreeSet::new();

        if !cfg.modules.is_empty() {
            let mut inputs = Vec::with_capacity(cfg.modules.len());
            for m in &cfg.modules {
                if !is_safe_relative(&m.path) {
                    return Err(format!("auto_scripts: unsafe module path {:?}", m.path));
                }
                compiled_paths.insert(m.path.clone());
                let raw = source
                    .read_to_string(&m.path)
                    .map_err(|e| format!("auto_scripts.read {:?}: {e}", m.path))?;
                inputs.push(PackageModuleInput {
                    package: "app".into(),
                    version: "1.0.0".into(),
                    id: m.id.clone(),
                    source: raw,
                    provider: None,
                });
            }

            let caps = vec![
                PACKAGES_CAPABILITY.to_string(),
                "ac.runtime.text.v1".to_string(),
            ];
            let compiled = compile_age_package(
                &inputs,
                &cfg.entry_module,
                LegacyWidgetAlias::Reject,
                &caps,
            )
            .map_err(|ds| {
                ds.iter()
                    .map(|d| format!("{}: {}", d.code, d.message))
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;

            let mut want: BTreeSet<String> = STANDARD_SCRIPT_HOOKS
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            for extra in &cfg.extra_entries {
                want.insert(extra.clone());
            }

            for name in want {
                let Some(sym) = compiled.symbol_of(&name) else {
                    continue;
                };
                let def_id = format!("d_{sym}");
                let mir = lower_checked_owned(&compiled.checked, &def_id, 0)
                    .map_err(|e| format!("auto_scripts.lower `{name}`: {e:?}"))?;
                let _checked = mir_verify::verify_mir(&mir)
                    .map_err(|e| format!("auto_scripts.verify_mir `{name}`: {e:?}"))?;
                let bytes = encode_abc(&mir)
                    .map_err(|e| format!("auto_scripts.encode_abc `{name}`: {e:?}"))?;
                let flat = bytes.to_flat();
                let decoded = decode_abc(&flat)
                    .map_err(|e| format!("auto_scripts.decode_abc `{name}`: {e:?}"))?;
                let loaded = abc_verify::verify_abc(decoded, &mir.owner)
                    .map_err(|e| format!("auto_scripts.verify_abc `{name}`: {e:?}"))?;
                entries.insert(name, loaded);
            }
        }

        // Compile W2D-20 node-attached bidirectional `(ctx str) str` entries.
        let mut hooks_by_file: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut typed_ffi_paths: BTreeSet<String> = BTreeSet::new();
        let fallback_script = cfg.modules.first().map(|m| m.path.as_str());
        for ns in &cfg.node_scripts {
            let script_path = ns
                .script
                .as_deref()
                .or(fallback_script)
                .ok_or_else(|| {
                    format!(
                        "auto_scripts.node_scripts `{}` missing `script` path",
                        ns.node_name
                    )
                })?;
            if ns.typed_ffi {
                typed_ffi_paths.insert(script_path.to_string());
            }
            if !is_safe_relative(script_path) {
                return Err(format!("auto_scripts: unsafe node script path {script_path:?}"));
            }
            let set = hooks_by_file.entry(script_path.to_string()).or_default();
            for hook in [
                &ns.on_ready,
                &ns.on_update,
                &ns.on_signal,
                &ns.on_ui_action,
                &ns.on_tile_click,
                &ns.on_fixed_command,
                &ns.on_fixed_tick,
                &ns.on_interact,
                &ns.on_timer,
                &ns.on_area_enter,
                &ns.on_area_exit,
            ]
            .into_iter()
            .flatten()
            {
                if !hook.is_empty() {
                    set.insert(hook.clone());
                }
            }
        }

        let mut text_entries = BTreeMap::new();
        let text_caps = [
            AUTO_SOURCE_ADMISSION_CAP.to_string(),
            "ac.runtime.text.v1".to_string(),
        ];
        for (script_path, hook_names) in hooks_by_file {
            if hook_names.is_empty() {
                continue;
            }
            if !compiled_paths.contains(&script_path) {
                module_count += 1;
            }
            let raw = source
                .read_to_string(&script_path)
                .map_err(|e| format!("auto_scripts.read {script_path:?}: {e}"))?;
            let mut per_file_caps = text_caps.to_vec();
            if typed_ffi_paths.contains(&script_path) {
                per_file_caps.push(CAP_AGE2D_SCRIPT3.to_string());
            }
            let mut compiled = compile_language_source(&raw, "packages", &per_file_caps).map_err(|ds| {
                ds.iter()
                    .map(|d| format!("{}: {}", d.code, d.message))
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
            compiled.checked.require_capability("ac.runtime.text.v1");
            compiled.checked.require_capability(TEXT_STR_ENTRY_CAPABILITY);
            if typed_ffi_paths.contains(&script_path) {
                compiled.checked.require_capability(CAP_AGE2D_SCRIPT3);
            }

            for hook in hook_names {
                let def_id = format!("d_{hook}");
                let mir = lower_checked_auto_language(&compiled.checked, &def_id, 0)
                    .map_err(|e| format!("auto_scripts.lower_text `{script_path}::{hook}`: {e:?}"))?;
                let _checked = mir_verify::verify_mir(&mir)
                    .map_err(|e| format!("auto_scripts.verify_mir `{script_path}::{hook}`: {e:?}"))?;
                let bytes = encode_abc(&mir)
                    .map_err(|e| format!("auto_scripts.encode_abc `{script_path}::{hook}`: {e:?}"))?;
                let flat = bytes.to_flat();
                let decoded = decode_abc(&flat)
                    .map_err(|e| format!("auto_scripts.decode_abc `{script_path}::{hook}`: {e:?}"))?;
                let loaded = abc_verify::verify_abc(decoded, &mir.owner)
                    .map_err(|e| format!("auto_scripts.verify_abc `{script_path}::{hook}`: {e:?}"))?;
                text_entries.insert(format!("{script_path}::{hook}"), loaded);
            }
        }

        Ok(Self {
            modules: module_count,
            entries,
            text_entries,
            limits: ExecLimits::default(),
            cancel: CancelFlag::new(false),
        })
    }

    pub fn module_count(&self) -> usize {
        self.modules
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len() + self.text_entries.len()
    }

    pub fn has_entry(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    pub fn has_text_entry(&self, key: &str) -> bool {
        self.text_entries.contains_key(key)
    }

    pub fn call_value(&self, name: &str, args: &[Value]) -> Result<Value, String> {
        let module = self
            .entries
            .get(name)
            .ok_or_else(|| format!("auto_scripts: entry `{name}` not found"))?;
        let (outcome, _trace) = execute_entry(module, &self.limits, &self.cancel, args);
        match outcome {
            ExecOutcome::Success { value, .. } => Ok(value),
            other => Err(format!("auto_scripts `{name}` failed: {other:?}")),
        }
    }

    pub fn call_text(&self, key: &str, input: &str) -> Result<String, String> {
        let module = self
            .text_entries
            .get(key)
            .ok_or_else(|| format!("auto_scripts: text entry `{key}` not found"))?;
        let (outcome, _trace) =
            execute_entry_text(module, &self.limits, &self.cancel, &[input.as_bytes()]);
        match outcome {
            ExecOutcome::Success {
                value: Value::Str(handle),
                ..
            } => std::str::from_utf8(handle.bytes())
                .map(str::to_string)
                .map_err(|e| format!("auto_scripts `{key}` non-utf8 output: {e}")),
            ExecOutcome::Success { value, .. } => {
                Err(format!("auto_scripts `{key}` expected Str output, got {value:?}"))
            }
            other => Err(format!("auto_scripts `{key}` failed: {other:?}")),
        }
    }

    pub fn call_typed_ffi(&self, key: &str, input: &str) -> Result<String, String> {
        let module = self
            .text_entries
            .get(key)
            .ok_or_else(|| format!("auto_scripts: text entry `{key}` not found"))?;
        let param_count = module
            .module()
            .funcs
            .get(module.module().entry as usize)
            .and_then(|f| match module.module().types.get(f.sig as usize) {
                Some(ace_av_core::mir::MirType::Fn(sig)) => Some(sig.params.len()),
                _ => None,
            })
            .unwrap_or(1);
        let (outcome, _trace) = if param_count == 0 {
            execute_with_age_gfx(module, &self.limits, &self.cancel)
        } else {
            execute_entry_text(module, &self.limits, &self.cancel, &[input.as_bytes()])
        };
        match &outcome {
            ExecOutcome::Success {
                value: Value::Str(handle),
                ..
            } => std::str::from_utf8(handle.bytes())
                .map(str::to_string)
                .map_err(|e| format!("auto_scripts `{key}` non-utf8 output: {e}")),
            ExecOutcome::Success {
                value: val @ Value::StrView(_),
                ..
            } => Ok(super::script3_host::extract_av_str(Some(val))),
            ExecOutcome::Success { .. } => Ok(String::new()),
            other => Err(format!("auto_scripts `{key}` failed: {other:?}")),
        }
    }

    pub fn call_i32(&self, name: &str, args: &[Value]) -> Result<i32, String> {
        match self.call_value(name, args)? {
            Value::I32(v) => Ok(v),
            Value::F32(v) => Ok(v as i32),
            other => Err(format!("auto_scripts `{name}` expected i32, got {other:?}")),
        }
    }

    pub fn call_f32(&self, name: &str, args: &[Value]) -> Result<f32, String> {
        match self.call_value(name, args)? {
            Value::F32(v) => Ok(v),
            Value::I32(v) => Ok(v as f32),
            other => Err(format!("auto_scripts `{name}` expected f32, got {other:?}")),
        }
    }

    pub fn call_numeric(&self, name: &str, args: &[Value]) -> Result<f32, String> {
        self.call_f32(name, args)
    }
}

/// Deterministic positive FNV-1a 32-bit hash for passing sensor/signal IDs to AutoVM `i32`.
pub(super) fn stable_hash_i32(s: &str) -> i32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in s.as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    (h & 0x7fff_ffff) as i32
}
