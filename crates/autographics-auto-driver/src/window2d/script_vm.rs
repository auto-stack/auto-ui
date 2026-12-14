//! AutoLang (`.at`) ↔ AGE 2D Scripting Bridge (`AutoScript2dHost`).
//!
//! Compiles `.at` modules straight out of an [`AssetSource`] (directory or
//! `.pck` archive) via `ace-core` → `ace-lowering` → `ace-av-core` (ABC)
//! and dispatches lifecycle/gameplay hooks inside [`Window2dSession`].

use std::collections::{BTreeMap, BTreeSet};

use ace_av_core::abc::{decode_abc, encode_abc};
use ace_av_core::abc_verify::{self, LoadedModule};
use ace_av_core::contract::{ExecOutcome, Value};
use ace_av_core::{execute_entry, mir_verify, CancelFlag, ExecLimits};
use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_package::compile_age_package;
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
use ace_lowering::lower_checked_owned;
use agp::assets::AssetSource;
use agp::render2d::tileset::is_safe_relative;

use super::schema::AutoScript2dConfig;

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
    limits: ExecLimits,
    cancel: CancelFlag,
}

impl AutoScript2dHost {
    pub fn compile_from_source(
        source: &dyn AssetSource,
        cfg: &AutoScript2dConfig,
    ) -> Result<Self, String> {
        if cfg.modules.is_empty() {
            return Err("auto_scripts: modules list cannot be empty".into());
        }
        let mut inputs = Vec::with_capacity(cfg.modules.len());
        for m in &cfg.modules {
            if !is_safe_relative(&m.path) {
                return Err(format!("auto_scripts: unsafe module path {:?}", m.path));
            }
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

        let mut entries = BTreeMap::new();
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

        Ok(Self {
            modules: cfg.modules.len(),
            entries,
            limits: ExecLimits::default(),
            cancel: CancelFlag::new(false),
        })
    }

    pub fn module_count(&self) -> usize {
        self.modules
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    pub fn has_entry(&self, name: &str) -> bool {
        self.entries.contains_key(name)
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
