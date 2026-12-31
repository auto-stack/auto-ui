//! PLAN-299 (AACE-U1): Pure-Auto AACE AAV multi-instance widget execution engine.
//!
//! Architecture & strict zero-RACE execution boundary:
//! - Depends ONLY on `auto_host_runtime::aace_cli` (neutral L04 manifest verifier)
//!   and `std::process::Command`; ZERO dependency on RACE `ace-av` or `ace-core`.
//! - Compiles `.at` widget sources via the verified offline `m8.aace-sdk/1`
//!   compiler (`bin/aac1053-compile.exe`, `env_clear()`) into an isolated AACE
//!   cache directory (`cache/aace/<target>/<sdk_digest[..16]>/ace/`).
//! - Parses verified HIR declarations (`__aac_init_*`, `__age_handler_*`,
//!   `module.global.get:*`) and dispatches every mount & event exclusively through
//!   pure-Auto `bin/aav age-dispatch` (`env_clear()`), enforcing `STATUS=OK`,
//!   `CODE=ok`, `LIVE_ALLOCS=0`, and zero `MN-COLL` runtime leaks.
//! - Preserves prior instance state atomically on unknown handler, trap, or
//!   rejection; `race_invocations()` is structurally guaranteed to be `0`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use auto_host_runtime::aace_cli::{validate_sdk_manifest, ValidatedAaceSdk};

static COMPILE_SEQ: AtomicU64 = AtomicU64::new(1);

const DEFAULT_AAV_FUEL: u64 = 1_000_000;

/// Scalar/string state value observed back from pure-Auto `bin/aav age-dispatch`.
#[derive(Clone, Debug)]
pub enum AaceValue {
    Int(i32),
    Bool(bool),
    Str(String),
    F32(f32),
    F64(f64),
}

impl PartialEq for AaceValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::F32(a), Self::F32(b)) => a.to_bits() == b.to_bits(),
            (Self::F64(a), Self::F64(b)) => a.to_bits() == b.to_bits(),
            _ => false,
        }
    }
}

impl Eq for AaceValue {}

#[cfg(feature = "ace-bridge")]
impl AaceValue {
    pub fn to_ace_state_value(&self) -> super::ace_state_bridge::AceStateValue {
        match self {
            Self::Int(v) => super::ace_state_bridge::AceStateValue::Int(*v),
            Self::Bool(v) => super::ace_state_bridge::AceStateValue::Bool(*v),
            Self::Str(v) => super::ace_state_bridge::AceStateValue::Str(v.clone()),
            Self::F32(v) => super::ace_state_bridge::AceStateValue::F32(*v),
            Self::F64(v) => super::ace_state_bridge::AceStateValue::F64(*v),
        }
    }
}

/// Execution witness for a pure-Auto AACE AAV compile/mount/dispatch run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AaceAavExecutionReceipt {
    pub sdk_digest: String,
    pub abc_path: PathBuf,
    pub abc_bytes: usize,
    pub steps: u64,
    pub live_allocs: u64,
    pub dispatched: u64,
    pub race_invocations: u64,
}

#[derive(Clone, Debug)]
struct InstanceSlot {
    identity: String,
    generation: u64,
    /// Ordered ABC handler symbols dispatched after model initializers.
    events: Vec<String>,
    state: Vec<(String, AaceValue)>,
}

/// Parsed HIR metadata extracted from `aac1053-compile.exe` (`AAC1047_HIR=verify`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedWidgetHir {
    /// Ordered `(field_name, abc_init_fn_id)` matching `module.global.get` cell indices.
    pub globals: Vec<(String, String)>,
    /// Ordered `(hir_name, abc_fn_id)` for `__age_handler_*` declarations.
    pub handlers: Vec<(String, String)>,
}

/// Pure-Auto AACE AAV widget engine backed by verified `m8.aace-sdk/1`.
#[derive(Clone, Debug)]
pub struct AaceAavEngine {
    sdk: ValidatedAaceSdk,
    abc_path: PathBuf,
    abc_bytes: usize,
    /// Ordered `(field_name, init_abc_symbol)` matching cell indices `0..N`.
    globals: Vec<(String, String)>,
    /// Map from semantic message name (e.g. `Inc`), HIR name (`__age_handler_414`),
    /// and ABC symbol (`d414`) to canonical ABC handler symbol (`d414`).
    handler_map: BTreeMap<String, String>,
    instances: Vec<InstanceSlot>,
    next_generation: u64,
    last_steps: u64,
    last_live_allocs: u64,
    total_dispatched: u64,
}

impl AaceAavEngine {
    /// Validate `sdk_root` fail-closed, compile `entry_path` using `bin/aac1053-compile.exe`
    /// into `cache_dir` (which must already be RACE-disjoint), and prepare the pure-Auto
    /// `bin/aav age-dispatch` engine.
    pub fn compile_from_entry(
        sdk_root: &Path,
        entry_path: &Path,
        cache_dir: &Path,
    ) -> Result<Self, String> {
        let sdk = validate_sdk_manifest(sdk_root)
            .map_err(|e| format!("aace.aav/sdk-invalid: {e}; no RACE fallback"))?;
        Self::compile_with_validated_sdk(sdk, entry_path, cache_dir)
    }

    /// Compile an `.at` entry using an already-validated `m8.aace-sdk/1`.
    pub fn compile_with_validated_sdk(
        sdk: ValidatedAaceSdk,
        entry_path: &Path,
        cache_dir: &Path,
    ) -> Result<Self, String> {
        let src = fs::read_to_string(entry_path)
            .map_err(|e| format!("aace.aav/read-source {}: {e}", entry_path.display()))?;
        let project_dir = non_empty_parent(entry_path);
        let stem = entry_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("app");
        fs::create_dir_all(cache_dir)
            .map_err(|e| format!("aace.aav/cache-mkdir {}: {e}", cache_dir.display()))?;

        let seq = COMPILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let verify_report_path = cache_dir.join(format!("aav-verify-{stem}-{pid}-{seq}.txt"));
        let mir_report_path = cache_dir.join(format!("aav-mir-{stem}-{pid}-{seq}.txt"));
        let abc_path = cache_dir.join(format!("aav-module-{stem}-{pid}-{seq}.abc"));

        // Stage 1: verified HIR via stripped-env `aac1053-compile.exe`.
        let hir_text = run_aac_compile(
            &sdk.aac_path,
            project_dir,
            stem,
            stem,
            "verify",
            &verify_report_path,
            None,
        )?;
        let _ = fs::remove_file(&verify_report_path);
        if hir_text.trim_start().starts_with("ERROR ") {
            let first = hir_text.lines().next().unwrap_or("").trim();
            return Err(format!(
                "aace.aav/compile-rejected: AACE SDK ({:.12}) rejected `{}` ({first}); no RACE fallback",
                sdk.manifest.sdk_digest,
                entry_path.display()
            ));
        }

        let parsed = parse_widget_hir(&hir_text)?;
        if parsed.globals.is_empty() {
            return Err(format!(
                "aace.aav/no-model-globals: `{}` compiled to HIR without widget model global initializers",
                entry_path.display()
            ));
        }

        // Stage 2: MIR + `.abc` emission via stripped-env `aac1053-compile.exe`.
        let mir_text = run_aac_compile(
            &sdk.aac_path,
            project_dir,
            stem,
            stem,
            "mir",
            &mir_report_path,
            Some(&abc_path),
        )?;
        let _ = fs::remove_file(&mir_report_path);
        if mir_text.trim_start().starts_with("ERROR ") {
            let first = mir_text.lines().next().unwrap_or("").trim();
            return Err(format!(
                "aace.aav/mir-rejected: AACE SDK ({:.12}) failed MIR for `{}` ({first}); no RACE fallback",
                sdk.manifest.sdk_digest,
                entry_path.display()
            ));
        }
        let abc_bytes = fs::metadata(&abc_path)
            .map_err(|e| format!("aace.aav/missing-abc {}: {e}", abc_path.display()))?
            .len() as usize;
        if abc_bytes == 0 {
            return Err(format!(
                "aace.aav/empty-abc: compiled ABC at {} is 0 bytes",
                abc_path.display()
            ));
        }

        let mut handler_map = BTreeMap::new();
        for (hir_name, abc_id) in &parsed.handlers {
            handler_map.insert(abc_id.clone(), abc_id.clone());
            handler_map.insert(hir_name.clone(), abc_id.clone());
        }
        let on_names = extract_on_handler_names(&src);
        if on_names.len() == parsed.handlers.len() {
            for (msg_name, (_, abc_id)) in on_names.iter().zip(parsed.handlers.iter()) {
                handler_map.insert(msg_name.clone(), abc_id.clone());
            }
        }

        Ok(Self {
            sdk,
            abc_path,
            abc_bytes,
            globals: parsed.globals,
            handler_map,
            instances: Vec::new(),
            next_generation: 1,
            last_steps: 0,
            last_live_allocs: 0,
            total_dispatched: 0,
        })
    }

    /// Structurally zero: this engine never invokes RACE `ace-av` or `ace-core`.
    pub const fn race_invocations(&self) -> u64 {
        0
    }

    pub fn sdk_digest(&self) -> &str {
        &self.sdk.manifest.sdk_digest
    }

    pub fn field_names(&self) -> Vec<String> {
        self.globals.iter().map(|(n, _)| n.clone()).collect()
    }

    pub fn handler_names(&self) -> Vec<String> {
        self.handler_map.keys().cloned().collect()
    }

    pub fn receipt(&self) -> AaceAavExecutionReceipt {
        AaceAavExecutionReceipt {
            sdk_digest: self.sdk.manifest.sdk_digest.clone(),
            abc_path: self.abc_path.clone(),
            abc_bytes: self.abc_bytes,
            steps: self.last_steps,
            live_allocs: self.last_live_allocs,
            dispatched: self.total_dispatched,
            race_invocations: 0,
        }
    }

    /// Mount a named widget instance and initialize all model cells inside pure-Auto `bin/aav`.
    pub fn mount(&mut self, identity: &str) -> Result<u64, String> {
        let gen_id = self.next_generation;
        self.next_generation += 1;
        if let Some(slot) = self.instances.iter_mut().find(|s| s.identity == identity) {
            slot.generation = gen_id;
            slot.events.clear();
            slot.state.clear();
        } else {
            self.instances.push(InstanceSlot {
                identity: identity.to_string(),
                generation: gen_id,
                events: Vec::new(),
                state: Vec::new(),
            });
        }
        self.sync_all_instances()?;
        Ok(gen_id)
    }

    /// Read back the current scalar/string model state of a mounted instance.
    pub fn read_all(&self, identity: &str) -> Option<Vec<(String, AaceValue)>> {
        self.instances
            .iter()
            .find(|s| s.identity == identity)
            .map(|s| s.state.clone())
    }

    /// Dispatch a named message (e.g. `"Inc"` or `"d414"`) on a mounted instance via
    /// pure-Auto `bin/aav age-dispatch`. Unknown handlers or runtime traps leave
    /// prior instance state untouched (atomic preservation).
    pub fn dispatch(&mut self, identity: &str, msg: &str) -> Result<Vec<(String, AaceValue)>, String> {
        let Some(abc_handler) = self.handler_map.get(msg).cloned() else {
            return Err(format!(
                "aace.aav/unknown-handler: `{msg}` is not registered in compiled widget ABC"
            ));
        };
        let Some(inst_idx) = self.instances.iter().position(|s| s.identity == identity) else {
            return Err(format!(
                "aace.aav/unknown-instance: `{identity}` is not mounted"
            ));
        };

        // Speculatively append event; roll back on any pure-Auto AAV rejection/trap.
        self.instances[inst_idx].events.push(abc_handler);
        match self.sync_all_instances() {
            Ok(()) => {
                self.total_dispatched += 1;
                Ok(self.instances[inst_idx].state.clone())
            }
            Err(err) => {
                self.instances[inst_idx].events.pop();
                Err(err)
            }
        }
    }

    /// BridgeEngine-compatible adapter when `ace-bridge` is enabled.
    #[cfg(feature = "ace-bridge")]
    pub(crate) fn read_all_bridge(
        &self,
        identity: &str,
    ) -> Option<Vec<(String, super::ace_state_bridge::AceStateValue)>> {
        self.read_all(identity).map(|rows| {
            rows.into_iter()
                .map(|(k, v)| (k, v.to_ace_state_value()))
                .collect()
        })
    }

    #[cfg(feature = "ace-bridge")]
    pub(crate) fn dispatch_bridge(
        &mut self,
        identity: &str,
        msg: &str,
    ) -> Result<(super::ace_state_bridge::DispatchOutcome, Option<Vec<String>>), String> {
        if !self.instances.iter().any(|s| s.identity == identity) {
            return Ok((
                super::ace_state_bridge::DispatchOutcome::Dropped(
                    super::ace_state_bridge::DropReason::UnknownIdentity,
                ),
                None,
            ));
        }
        let state = self.dispatch(identity, msg)?;
        let converted = state
            .into_iter()
            .map(|(k, v)| (k, v.to_ace_state_value()))
            .collect();
        Ok((
            super::ace_state_bridge::DispatchOutcome::Delivered(converted),
            None,
        ))
    }

    fn sync_all_instances(&mut self) -> Result<(), String> {
        let n_inst = self.instances.len();
        if n_inst == 0 {
            return Ok(());
        }
        let first_init = &self.globals[0].1;
        let mut parts: Vec<String> = vec![format!("init={first_init}")];
        // Run remaining global initializers for each instance before user events.
        for (inst_idx, slot) in self.instances.iter().enumerate() {
            for (_, init_fn) in self.globals.iter().skip(1) {
                parts.push(format!("ev={inst_idx}:{init_fn}"));
            }
            for ev in &slot.events {
                parts.push(format!("ev={inst_idx}:{ev}"));
            }
        }
        let cell_list: Vec<String> = (0..self.globals.len()).map(|i| i.to_string()).collect();
        parts.push(format!("cells={}", cell_list.join(",")));
        let spec = parts.join(";");

        let out = Command::new(&self.sdk.aav_path)
            .env_clear()
            .arg("age-dispatch")
            .arg(&self.abc_path)
            .arg(n_inst.to_string())
            .arg(&spec)
            .arg(DEFAULT_AAV_FUEL.to_string())
            .output()
            .map_err(|e| format!("aace.aav/spawn {}: {e}", self.sdk.aav_path.display()))?;

        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        check_mn_coll_zero_leaks(&stderr)?;

        let mut kv = BTreeMap::<String, String>::new();
        for line in stdout.lines() {
            if let Some((k, v)) = line.split_once('=') {
                kv.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        let status = kv.get("STATUS").map(String::as_str).unwrap_or("");
        let code = kv.get("CODE").map(String::as_str).unwrap_or("");
        let live_allocs = kv
            .get("LIVE_ALLOCS")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(u64::MAX);
        let steps = kv
            .get("STEPS")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let rejected = kv
            .get("REJECTED")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1);

        if !out.status.success() || status != "OK" || code != "ok" || rejected != 0 {
            let last_reject = kv.get("LAST_REJECT").map(String::as_str).unwrap_or("unknown");
            return Err(format!(
                "aace.aav/exec-failed: exit={:?} status={status} code={code} rejected={rejected} last_reject={last_reject}",
                out.status.code()
            ));
        }
        if live_allocs != 0 {
            return Err(format!(
                "aace.aav/live-allocs-leak: expected LIVE_ALLOCS=0, got {live_allocs}"
            ));
        }

        let mut parsed_states = Vec::with_capacity(n_inst);
        for inst_idx in 0..n_inst {
            let key = format!("INST_{inst_idx}");
            let raw_row = kv.get(&key).ok_or_else(|| {
                format!("aace.aav/missing-instance-row: missing `{key}` in aav output")
            })?;
            let vals = parse_aav_instance_row(raw_row, self.globals.len())?;
            let row: Vec<(String, AaceValue)> = self
                .globals
                .iter()
                .map(|(name, _)| name.clone())
                .zip(vals)
                .collect();
            parsed_states.push(row);
        }

        for (slot, row) in self.instances.iter_mut().zip(parsed_states) {
            slot.state = row;
        }
        self.last_steps = steps;
        self.last_live_allocs = live_allocs;
        Ok(())
    }
}

/// Safely resolve a non-empty parent directory for `Command::current_dir`
/// (handles bare relative filenames like `"app.at"` whose `Path::parent()` is `Some("")`).
pub fn non_empty_parent(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

fn run_aac_compile(
    aac_path: &Path,
    project_dir: &Path,
    package: &str,
    inventory: &str,
    hir_mode: &str,
    report_out: &Path,
    abc_out: Option<&Path>,
) -> Result<String, String> {
    let mut cmd = Command::new(aac_path);
    cmd.env_clear()
        .current_dir(project_dir)
        .env("A2X_RT_BUDGET", "2199023255552")
        .env("AAC1047_STEPS", "200000000")
        .env("AAC1047_PROJECT", project_dir)
        .env("AAC1047_PACKAGE", package)
        .env(
            "AAC1047_SYS_TARGET",
            if cfg!(windows) { "Windows" } else { "Linux" },
        )
        .env("AAC1047_INVENTORY", inventory)
        .env("AAC1047_OUTPUT", report_out)
        .env("AAC1047_TYPED", "1")
        .env("AAC1047_HIR", hir_mode);
    if let Some(abc) = abc_out {
        cmd.env("AAC1055_ABC", abc);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("aace.aac/spawn {}: {e}", aac_path.display()))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    check_mn_coll_zero_leaks(&stderr)?;
    if !out.status.success() {
        return Err(format!(
            "aace.aac/exit: exit={:?} stderr={}",
            out.status.code(),
            stderr.trim()
        ));
    }
    fs::read_to_string(report_out)
        .map_err(|e| format!("aace.aac/read-report {}: {e}", report_out.display()))
}

fn check_mn_coll_zero_leaks(stderr: &str) -> Result<(), String> {
    for key in ["live", "bytes", "invalid", "arena_live", "arena_invalid"] {
        let prefix = format!("MN-COLL {key}=");
        if let Some(val) = stderr.lines().find_map(|l| l.strip_prefix(&prefix)) {
            if val.trim() != "0" {
                return Err(format!("aace.aav/runtime-leak: MN-COLL {key}={}", val.trim()));
            }
        }
    }
    Ok(())
}

/// Extract clean field name from `__aac_init_g<N>_<pkg>m<M>_<mod>_<field>`.
pub fn decode_aac_global_field_name(hir_init_name: &str) -> String {
    let rest = hir_init_name
        .strip_prefix("__aac_init_")
        .unwrap_or(hir_init_name);
    if let Some(after_g) = rest.strip_prefix('g') {
        if let Some((pkg_len_s, after_pkg_us)) = after_g.split_once('_') {
            if let Ok(pkg_len) = pkg_len_s.parse::<usize>() {
                if after_pkg_us.len() > pkg_len {
                    let after_pkg = &after_pkg_us[pkg_len..];
                    if let Some(after_m) = after_pkg.strip_prefix('m') {
                        if let Some((mod_len_s, after_mod_us)) = after_m.split_once('_') {
                            if let Ok(mod_len) = mod_len_s.parse::<usize>() {
                                if after_mod_us.len() > mod_len + 1
                                    && after_mod_us.as_bytes()[mod_len] == b'_'
                                {
                                    return after_mod_us[mod_len + 1..].to_string();
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    rest.to_string()
}

/// Parse verified HIR declarations emitted by `aac1053-compile.exe` (`AAC1047_HIR=verify`).
pub fn parse_widget_hir(hir_text: &str) -> Result<ParsedWidgetHir, String> {
    let mut globals = Vec::new();
    let mut handlers = Vec::new();
    for line in hir_text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("function ") {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let _kw = parts.next();
        let Some(abc_id) = parts.next() else { continue };
        let Some(name_start) = trimmed.find("name: \"") else { continue };
        let after = &trimmed[name_start + 7..];
        let Some(name_end) = after.find('"') else { continue };
        let hir_name = &after[..name_end];
        if hir_name.starts_with("__aac_init_") {
            let field = decode_aac_global_field_name(hir_name);
            globals.push((field, abc_id.to_string()));
        } else if hir_name.starts_with("__age_handler_") {
            handlers.push((hir_name.to_string(), abc_id.to_string()));
        }
    }
    Ok(ParsedWidgetHir { globals, handlers })
}

/// Extract ordered `.MsgName ->` arm names from a widget's `on { ... }` block.
pub fn extract_on_handler_names(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_on = false;
    let mut depth: i32 = 0;
    for raw_line in src.lines() {
        let line = raw_line.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if !in_on {
            if line == "on {" || line.starts_with("on {") {
                in_on = true;
                depth = 1;
            }
            continue;
        }
        if depth == 1 && line.starts_with('.') {
            if let Some((lhs, _rhs)) = line.split_once("->") {
                let name = lhs.trim().trim_start_matches('.');
                let ident: String = name
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !ident.is_empty() {
                    out.push(ident);
                }
            }
        }
        for ch in line.chars() {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
            }
        }
        if depth <= 0 {
            break;
        }
    }
    out
}

/// Parse `INST_0=i32:2,bool:true,str:Solarized` into typed [`AaceValue`]s.
pub fn parse_aav_instance_row(raw: &str, expected_len: usize) -> Result<Vec<AaceValue>, String> {
    let parts: Vec<&str> = if raw.is_empty() {
        Vec::new()
    } else {
        raw.split(',').collect()
    };
    if parts.len() != expected_len {
        return Err(format!(
            "aace.aav/row-len-mismatch: expected {expected_len} cells, got {} in `{raw}`",
            parts.len()
        ));
    }
    let mut out = Vec::with_capacity(expected_len);
    for token in parts {
        let Some((ty, val)) = token.split_once(':') else {
            return Err(format!("aace.aav/bad-cell: `{token}` missing type prefix"));
        };
        let parsed = match ty {
            "i32" => AaceValue::Int(
                val.parse::<i32>()
                    .map_err(|e| format!("aace.aav/bad-i32 `{val}`: {e}"))?,
            ),
            "bool" => match val {
                "true" => AaceValue::Bool(true),
                "false" => AaceValue::Bool(false),
                _ => return Err(format!("aace.aav/bad-bool `{val}`")),
            },
            "str" => AaceValue::Str(val.to_string()),
            "f32" => AaceValue::F32(
                val.parse::<f32>()
                    .map_err(|e| format!("aace.aav/bad-f32 `{val}`: {e}"))?,
            ),
            "f64" => AaceValue::F64(
                val.parse::<f64>()
                    .map_err(|e| format!("aace.aav/bad-f64 `{val}`: {e}"))?,
            ),
            other => return Err(format!("aace.aav/unsupported-cell-type `{other}`")),
        };
        out.push(parsed);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan299_decode_hir_and_on_handlers_match_counter_shape() {
        let hir = r#"
hir(schema: "auto.hir.text-record.draft", revision: 1u32, profile: "text-record-i32-draft") {
 module m {
 declarations {
 function d414 s414 { name: "__age_handler_414"; body: "b414" }
 function d431 s431 { name: "__age_handler_431"; body: "b431" }
 function d448 s448 { name: "__age_handler_448"; body: "b448" }
 function d1745 s1745 { name: "__aac_init_g7_counterm3_app_count"; body: "b1745" }
 function d1802 s1802 { name: "__aac_init_g7_counterm3_app_dark_mode"; body: "b1802" }
 function d1772 s1772 { name: "__aac_init_g7_counterm3_app_theme_name"; body: "b1772" }
 }
 }
}
"#;
        let parsed = parse_widget_hir(hir).unwrap();
        assert_eq!(
            parsed.globals,
            vec![
                ("count".to_string(), "d1745".to_string()),
                ("dark_mode".to_string(), "d1802".to_string()),
                ("theme_name".to_string(), "d1772".to_string()),
            ]
        );
        assert_eq!(parsed.handlers.len(), 3);
        assert_eq!(parsed.handlers[0].1, "d414");

        let src = r#"
widget App {
    on {
        .Inc -> { .count += 1 }
        .Dec -> { .count -= 1 }
        .Reset -> { .count = 0 }
    }
}
"#;
        assert_eq!(extract_on_handler_names(src), vec!["Inc", "Dec", "Reset"]);
        assert_eq!(
            parse_aav_instance_row("i32:2,bool:true,str:Solarized", 3).unwrap(),
            vec![
                AaceValue::Int(2),
                AaceValue::Bool(true),
                AaceValue::Str("Solarized".to_string()),
            ]
        );
        assert_eq!(non_empty_parent(Path::new("app.at")), Path::new("."));
        assert_eq!(
            non_empty_parent(Path::new("/tmp/x/app.at")),
            Path::new("/tmp/x")
        );
    }

    #[test]
    fn plan299_live_frozen_sdk_counter_six_handlers_zero_race_and_atomic_reject() {
        let Some(sdk_root) = std::env::var_os("AUTO_AACE_SDK_ROOT")
            .filter(|v| !v.to_string_lossy().trim().is_empty())
            .map(PathBuf::from)
        else {
            eprintln!("SKIP: AUTO_AACE_SDK_ROOT not set; live frozen-SDK AAV counter test skipped");
            return;
        };

        let scratch = std::env::temp_dir().join(format!(
            "plan299-aav-counter-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&scratch);
        let proj = scratch.join("proj");
        let cache = scratch.join("cache");
        fs::create_dir_all(&proj).unwrap();

        let entry = proj.join("app.at");
        fs::write(
            &entry,
            r#"widget App {
    msg { Inc, Dec, Reset, UseAuto, UseSolarized, ToggleMode }
    model {
        var count int = 0
        var theme_name str = "Auto"
        var dark_mode bool = false
    }
    view {
        col {
            text f"Counter: ${.count}" {}
            row {
                button "-" { onclick: () => {.count -= 1} }
                button "Reset" { onclick: () => {.count = 0} }
                button "+" { onclick: () => {.count += 1} }
            }
            row {
                button "Auto" { onclick: .UseAuto, style: "px-3" }
                button "Solarized" { onclick: .UseSolarized, style: "px-3" }
                button "Toggle" { onclick: .ToggleMode, style: "px-3" }
            }
        }
    }
    on {
        .Inc -> { .count += 1 }
        .Dec -> { .count -= 1 }
        .Reset -> { .count = 0 }
        .UseAuto -> { .theme_name = "Auto" }
        .UseSolarized -> { .theme_name = "Solarized" }
        .ToggleMode -> { .dark_mode = !.dark_mode }
    }
}
"#,
        )
        .unwrap();

        let mut engine = AaceAavEngine::compile_from_entry(&sdk_root, &entry, &cache)
            .expect("compile counter with frozen M8.5 SDK");
        assert_eq!(engine.race_invocations(), 0);

        let gen0 = engine.mount("i0").expect("mount instance i0");
        assert_eq!(gen0, 1);
        assert_eq!(
            engine.read_all("i0").unwrap(),
            vec![
                ("count".to_string(), AaceValue::Int(0)),
                ("dark_mode".to_string(), AaceValue::Bool(false)),
                ("theme_name".to_string(), AaceValue::Str("Auto".to_string())),
            ]
        );

        engine.dispatch("i0", "Inc").unwrap();
        engine.dispatch("i0", "Inc").unwrap();
        engine.dispatch("i0", "Inc").unwrap();
        engine.dispatch("i0", "Dec").unwrap();
        engine.dispatch("i0", "UseSolarized").unwrap();
        let after = engine.dispatch("i0", "ToggleMode").unwrap();
        assert_eq!(
            after,
            vec![
                ("count".to_string(), AaceValue::Int(2)),
                ("dark_mode".to_string(), AaceValue::Bool(true)),
                (
                    "theme_name".to_string(),
                    AaceValue::Str("Solarized".to_string())
                ),
            ]
        );

        // Unknown handler must fail closed and preserve prior state atomically.
        let err = engine.dispatch("i0", "NoSuchMsg").unwrap_err();
        assert!(err.contains("aace.aav/unknown-handler"), "{err}");
        assert_eq!(engine.read_all("i0").unwrap(), after);

        // Reset zeroes count while keeping theme & dark_mode intact.
        let reset = engine.dispatch("i0", "Reset").unwrap();
        assert_eq!(reset[0], ("count".to_string(), AaceValue::Int(0)));
        assert_eq!(reset[1], ("dark_mode".to_string(), AaceValue::Bool(true)));
        assert_eq!(
            reset[2],
            (
                "theme_name".to_string(),
                AaceValue::Str("Solarized".to_string())
            )
        );

        let receipt = engine.receipt();
        assert_eq!(receipt.race_invocations, 0);
        assert_eq!(receipt.live_allocs, 0);
        assert!(receipt.steps > 0);
        assert!(receipt.abc_bytes > 0);

        let _ = fs::remove_dir_all(&scratch);
    }
}
