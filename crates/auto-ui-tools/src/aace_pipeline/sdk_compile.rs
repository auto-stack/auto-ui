//! Native Rust AACE SDK backend compiler: AAV bytecode, AAC native objects
//! (AQ01/AR01 bridge protocol + static archive), AA2R HIR projector + Rust emitter,
//! and AAV embedded VM host generation.
//!
//! Direct Rust port of:
//! - `auto-lang/scripts/aace_app_aac.py`
//! - `auto-lang/scripts/aace_app_aa2r.py`
//! - `auto-lang/scripts/aace_abc_host.py`
//! - `auto-lang/scripts/aace_app_codegen.py` (`compile_vm`, `archive`, `compile_unit`)
//! - `auto-lang/scripts/m8_b4_safety_amp_verify.py` (`project_aac_hir_to_aa2r`, `_aq01_body_hash`)

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

use auto_host_runtime::aace_cli::ValidatedAaceSdk;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::aace_desktop::AaceDesktopBackend;
use crate::aace_pipeline::{posix_path, sha256_bytes_hex, sha256_file_hex, write_json_pretty};

const ELF_MACHINE_AARCH64: u16 = 183;
const WINDOWS_TARGET: &str = "x86_64-pc-windows-msvc";

/// One partitioned compilation unit emitted by IR lowering.
#[derive(Debug, Clone)]
pub struct PartitionUnit {
    pub index: usize,
    pub span: [usize; 2],
    /// Exported symbol -> i32 parameter arity (e.g. `"au0" -> 2`).
    pub exports: BTreeMap<String, usize>,
    /// Partition Auto source (`u<idx>/main.at`).
    pub source: String,
}

/// Output produced for one compiled partition unit.
#[derive(Debug, Clone)]
pub struct CompiledUnit {
    pub index: usize,
    /// Rust module wrapper (`mod abc{idx} { ... }` for AAC/AA2R; empty for AAV).
    pub rust_mod: String,
    /// Produced artifact path (`main.abc` for AAV, `lib*.a`/`*.lib` for AAC, `None` for AA2R).
    pub object: Option<PathBuf>,
    pub record: UnitRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitRecord {
    pub index: usize,
    pub span: [usize; 2],
    pub source_sha256: String,
    pub object_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rust_sha256: Option<String>,
}

fn native_target_triple() -> &'static str {
    if cfg!(windows) {
        WINDOWS_TARGET
    } else if cfg!(target_arch = "aarch64") {
        "aarch64-unknown-linux-gnu"
    } else {
        "x86_64-unknown-linux-gnu"
    }
}

fn sys_target_name() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else {
        "Linux"
    }
}

fn blake3_bytes(data: &[u8]) -> [u8; 32] {
    *blake3::hash(data).as_bytes()
}

pub fn aq01_body_hash(meta: &[u8], payload: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&(meta.len() as u32).to_le_bytes());
    hasher.update(&(payload.len() as u32).to_le_bytes());
    hasher.update(meta);
    hasher.update(payload);
    *hasher.finalize().as_bytes()
}

fn clean_aac_env(cmd: &mut Command) {
    for (k, _) in std::env::vars_os() {
        let s = k.to_string_lossy();
        if s.starts_with("AAC1047_") || s.starts_with("AAC1055_") {
            cmd.env_remove(&k);
        }
    }
}

fn run_step_logged(
    out: &Path,
    step: &str,
    program: &Path,
    args: &[String],
    extra_env: &[(&str, String)],
    strip_aac_env: bool,
) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new(program);
    cmd.current_dir(out)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if strip_aac_env {
        clean_aac_env(&mut cmd);
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let start = Instant::now();
    let output = cmd
        .output()
        .map_err(|e| format!("aace.sdk/spawn {step} ({}): {e}", program.display()))?;
    let elapsed_s = (start.elapsed().as_secs_f64() * 10000.0).round() / 10000.0;
    let _ = std::fs::write(out.join(format!("{step}.stdout")), &output.stdout);
    let _ = std::fs::write(out.join(format!("{step}.stderr")), &output.stderr);
    let mut settings = serde_json::Map::new();
    for (k, v) in extra_env {
        settings.insert((*k).to_owned(), Value::String(v.clone()));
    }
    let mut argv = vec![program.display().to_string()];
    argv.extend(args.iter().cloned());
    let _ = write_json_pretty(
        &out.join(format!("{step}.json")),
        &json!({
            "argv": argv,
            "settings": settings,
            "exit_code": output.status.code(),
            "elapsed_s": elapsed_s,
        }),
    );
    if !output.status.success() {
        let detail = if !output.stderr.is_empty() {
            String::from_utf8_lossy(&output.stderr)
        } else {
            String::from_utf8_lossy(&output.stdout)
        };
        let end = detail.len().min(1600);
        return Err(format!(
            "aace.sdk/{step}-failed (exit={:?}): {}",
            output.status.code(),
            &detail[..end]
        ));
    }
    Ok(output.stdout)
}

// ---------------------------------------------------------------------------
// 1. AAV bytecode compilation (`compile_vm`)
// ---------------------------------------------------------------------------

pub fn compile_vm(sdk: &ValidatedAaceSdk, src: &Path, folder: &Path) -> Result<PathBuf, String> {
    let abc = folder.join("main.abc");
    let report = folder.join("mir");
    let mut cmd = Command::new(&sdk.aac_path);
    clean_aac_env(&mut cmd);
    cmd.current_dir(folder)
        .env("AAC1047_INPUT", posix_path(src))
        .env("AAC1047_HIR", "mir")
        .env("AAC1047_OUTPUT", posix_path(&report))
        .env("AAC1047_SYS_TARGET", sys_target_name())
        .env("AAC1047_STEPS", "200000000")
        .env("AAC1047_TYPED", "1")
        .env("AAC1055_ABC", posix_path(&abc))
        .env("A2X_RT_BUDGET", "2000000000000")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = cmd
        .output()
        .map_err(|e| format!("aace.aav/spawn {}: {e}", sdk.aac_path.display()))?;
    if !output.status.success() {
        return Err(format!(
            "aace.aav/compile-failed in {} (exit={:?}): {}",
            folder.display(),
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stdout_trim = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let result_text = std::fs::read_to_string(&report)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let abc_size = std::fs::metadata(&abc).map(|m| m.len()).unwrap_or(0);
    let expected = format!("MIR aac.base-mir/1 {abc_size}");
    if !((stdout_trim.is_empty() || stdout_trim == "value:0")
        && abc.is_file()
        && result_text == expected)
    {
        return Err(format!(
            "aace.aav/compile-rejected in {}: stdout={stdout_trim:?} report={result_text:?}",
            folder.display()
        ));
    }
    Ok(abc)
}

// ---------------------------------------------------------------------------
// 2. AAC native compilation (`emit_aac`)
// ---------------------------------------------------------------------------

fn aac_compile_mode(
    compiler: &Path,
    src: &Path,
    out: &Path,
    package: &str,
    mode: &str,
) -> Result<String, String> {
    let report = out.join(format!("{mode}.txt"));
    let src_parent = src
        .parent()
        .ok_or_else(|| format!("aace.aac/bad-src: {}", src.display()))?;
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("aace.aac/bad-stem: {}", src.display()))?;

    let mut env_pairs = vec![
        ("A2X_RT_BUDGET", "2000000000000".to_owned()),
        ("AAC1047_STEPS", "200000000".to_owned()),
        ("AAC1047_SYS_TARGET", sys_target_name().to_owned()),
        ("AAC1047_TYPED", "1".to_owned()),
        ("AAC1047_PROJECT", posix_path(src_parent)),
        ("AAC1047_INVENTORY", stem.to_owned()),
        ("AAC1047_PACKAGE", package.to_owned()),
        ("AAC1047_HIR", mode.to_owned()),
        ("AAC1047_OUTPUT", posix_path(&report)),
    ];
    if let Ok(sr) = std::env::var("SystemRoot") {
        env_pairs.push(("SystemRoot", sr));
    }
    if mode == "mir" {
        env_pairs.push(("AAC1055_ABC", posix_path(&out.join("app.abc"))));
    }

    let mut cmd = Command::new(compiler);
    cmd.env_clear()
        .current_dir(out)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in &env_pairs {
        cmd.env(k, v);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("aace.aac/spawn {mode}: {e}"))?;
    let _ = std::fs::write(out.join(format!("{mode}.stdout")), &output.stdout);
    let _ = std::fs::write(out.join(format!("{mode}.stderr")), &output.stderr);
    let mut env_map = serde_json::Map::new();
    for (k, v) in &env_pairs {
        env_map.insert((*k).to_owned(), Value::String(v.clone()));
    }
    let _ = write_json_pretty(
        &out.join(format!("{mode}.command.json")),
        &json!({
            "compiler": compiler.display().to_string(),
            "env": env_map,
            "exit_code": output.status.code(),
        }),
    );
    let text = std::fs::read_to_string(&report).unwrap_or_default();
    let stdout_trim = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success()
        || !(stdout_trim.is_empty() || stdout_trim == "value:0")
        || text.is_empty()
        || text.starts_with("ERROR")
    {
        let msg = if !output.stderr.is_empty() {
            String::from_utf8_lossy(&output.stderr)
        } else {
            String::from_utf8_lossy(&output.stdout)
        };
        let t_end = text.len().min(500);
        let m_end = msg.len().min(500);
        return Err(format!(
            "aace.aac/{mode}-failed (exit={:?}): {} {}",
            output.status.code(),
            &text[..t_end],
            &msg[..m_end]
        ));
    }
    Ok(text)
}

fn checked_aac_ids(
    hir: &str,
    owner: &str,
    names: &BTreeMap<String, usize>,
) -> Result<BTreeMap<String, String>, String> {
    if !hir.contains(&format!(" path: \"{owner}\"\n")) {
        return Err(format!("aace.aac/wrong-module: expected owner {owner}"));
    }
    let re_ty = Regex::new(r"(?m)^ +type (t\d+) (i32|bool) \{\}$").unwrap();
    let mut types: HashMap<String, String> = HashMap::new();
    for cap in re_ty.captures_iter(hir) {
        types.insert(cap[1].to_owned(), cap[2].to_owned());
    }

    let re_sig =
        Regex::new(r#"(?m)^ +type (s\d+) function \{ params: (\[[^\]]*\]); result: "(t\d+)" \}$"#)
            .unwrap();
    let mut sigs: HashMap<String, (Vec<Option<String>>, Option<String>)> = HashMap::new();
    for cap in re_sig.captures_iter(hir) {
        let param_syms: Vec<String> = serde_json::from_str(&cap[2])
            .map_err(|e| format!("aace.aac/bad-params: {e}"))?;
        let args = param_syms.iter().map(|p| types.get(p).cloned()).collect();
        let ret = types.get(&cap[3]).cloned();
        sigs.insert(cap[1].to_owned(), (args, ret));
    }

    let re_fn = Regex::new(r#"(?m)^ +function (d\d+) (s\d+) \{ name: "(\w+)";"#).unwrap();
    let re_au = Regex::new(r"^au[0-9]+$").unwrap();
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    for cap in re_fn.captures_iter(hir) {
        let did = cap[1].to_owned();
        let sig = &cap[2];
        let name = cap[3].to_owned();
        if ids.contains_key(&name) || seen.contains(&did) {
            return Err(format!("aace.aac/duplicate-decl: {name}"));
        }
        seen.insert(did.clone());
        ids.insert(name.clone(), did);
        let Some((args, ret)) = sigs.get(sig) else {
            return Err(format!("aace.aac/missing-sig: {name}"));
        };
        if ret.as_deref() != Some("i32") {
            return Err(format!("aace.aac/invalid-ret-sig: {name}"));
        }
        if name == "abit" {
            if args.len() != 1 || args[0].as_deref() != Some("bool") {
                return Err("aace.aac/invalid-sig: abit".to_owned());
            }
        } else {
            let expected_arity = match name.as_str() {
                "ahost" => 4,
                "main" => 0,
                _ => names.get(&name).copied().unwrap_or(args.len()),
            };
            let ok_name = name == "ahost" || name == "main" || re_au.is_match(&name);
            if !ok_name
                || args.len() != expected_arity
                || !args.iter().all(|a| a.as_deref() == Some("i32"))
            {
                return Err(format!("aace.aac/invalid-sig: {name}"));
            }
        }
    }

    for req_name in ["ahost", "abit", "main"]
        .into_iter()
        .chain(names.keys().map(|s| s.as_str()))
    {
        if !ids.contains_key(req_name) {
            return Err(format!("aace.aac/missing-decl: {req_name}"));
        }
    }

    let re_stub = Regex::new(
        r#" entry: "(k\d+)"\n locals \{\n(?: local .*\n)* \}\n expressions \{\n expr (e\d+) constant \{ type: "t\d+"; value: 0i32 \}\n \}\n blocks \{\n block (k\d+) \{ return\(value: "(e\d+)"\) \{\} \}\n \}\n \}"#,
    )
    .unwrap();
    for stub_name in ["ahost", "main"] {
        let did = &ids[stub_name];
        let marker = format!("owner: \"{did}\";");
        let after = hir
            .split_once(&marker)
            .map(|(_, r)| r)
            .unwrap_or("");
        let body = after.split("\n body ").next().unwrap_or(after);
        let ok = re_stub.captures(body).is_some_and(|c| &c[1] == &c[3] && &c[2] == &c[4]);
        if !ok {
            return Err(format!("aace.aac/expected-stub: {stub_name}"));
        }
    }
    Ok(ids)
}

fn invoke_aac_bridge(
    bridge: &Path,
    sdk: &ValidatedAaceSdk,
    out: &Path,
    owner: &str,
    target: &str,
) -> Result<BTreeMap<String, (String, Vec<u8>)>, String> {
    let abc = std::fs::read(out.join("app.abc"))
        .map_err(|e| format!("aace.aac/read-abc: {e}"))?;
    if abc.len() < 8 || &abc[..4] != b"AVAD" {
        return Err("aace.aac/invalid-abc: missing AVAD magic".to_owned());
    }
    let profile_id = u16::from_le_bytes([abc[6], abc[7]]);
    let schema = match profile_id {
        1 => "auto.mir.av-probe/1",
        2 => "auto.mir.av-data/1",
        other => return Err(format!("aace.aac/unsupported-profile: {other}")),
    };
    let digest = blake3_bytes(&abc);
    let aac_tool_sha = sdk.manifest.tools.aac.sha256.as_str();
    let inputs = json!({
        "source": digest.to_vec(),
        "grammar": blake3_bytes(sdk.manifest.frontend_digest.as_bytes()).to_vec(),
        "passes": blake3_bytes(aac_tool_sha.as_bytes()).to_vec(),
        "stdlib": blake3_bytes(sdk.manifest.stdlib_digest.as_bytes()).to_vec(),
        "dependencies": blake3_bytes(sdk.manifest.sdk_digest.as_bytes()).to_vec(),
    });
    let abi = if target == WINDOWS_TARGET {
        "msvc-x64/priv-i32-bool-v1"
    } else {
        "aapcs64/priv-i32-bool-v1"
    };
    let lang_nonce = u64::from_le_bytes(digest[..8].try_into().unwrap()) | 1;
    let req_id: Vec<u8> = digest[..16].to_vec();
    let req = json!({
        "id": req_id,
        "mode": "native_objects",
        "owner": owner,
        "mir_schema": schema,
        "domains": {
            "build": target,
            "host": target,
            "target": target,
            "abi": abi,
            "execution": "native-object",
        },
        "inputs": inputs,
        "options": {
            "remaining_ms": 120000,
            "lang_nonce": lang_nonce,
        },
        "capabilities": [],
        "globals": [],
        "initializers": [],
    });
    let meta = serde_json::to_vec(&req)
        .map_err(|e| format!("aace.aac/encode-req: {e}"))?;
    let checksum = aq01_body_hash(&meta, &abc);
    let mut frame = Vec::with_capacity(4 + 8 + 32 + meta.len() + abc.len());
    frame.extend_from_slice(b"AQ01");
    frame.extend_from_slice(&(meta.len() as u32).to_le_bytes());
    frame.extend_from_slice(&(abc.len() as u32).to_le_bytes());
    frame.extend_from_slice(&checksum);
    frame.extend_from_slice(&meta);
    frame.extend_from_slice(&abc);
    let _ = std::fs::write(out.join("request.json"), &meta);

    let mut child = Command::new(bridge)
        .arg("--worker")
        .current_dir(out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("aace.aac/spawn-bridge {}: {e}", bridge.display()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&frame)
            .map_err(|e| format!("aace.aac/write-bridge-stdin: {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("aace.aac/wait-bridge: {e}"))?;
    let _ = std::fs::write(out.join("bridge.stderr"), &output.stderr);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let end = stderr.len().min(500);
        return Err(format!(
            "aace.aac/bridge-failed (exit={:?}): {}",
            output.status.code(),
            &stderr[..end]
        ));
    }
    let data = &output.stdout;
    if data.len() < 44 || &data[..4] != b"AR01" {
        return Err("aace.aac/invalid-bridge-response: missing AR01 header".to_owned());
    }
    let m = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
    let n = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    if data.len() != 44 + m + n {
        return Err("aace.aac/corrupt-bridge-response: length mismatch".to_owned());
    }
    let resp_meta = &data[44..44 + m];
    let payload = &data[44 + m..];
    if &data[12..44] != &aq01_body_hash(resp_meta, payload) {
        return Err("aace.aac/corrupt-bridge-response: checksum mismatch".to_owned());
    }
    let _ = std::fs::write(out.join("response.json"), resp_meta);
    let reply: Value = serde_json::from_slice(resp_meta)
        .map_err(|e| format!("aace.aac/parse-bridge-json: {e}"))?;
    let expected_req_id: Vec<Value> = req_id.iter().map(|&b| json!(b)).collect();
    let expected_csum: Vec<Value> = checksum.iter().map(|&b| json!(b)).collect();
    if reply.get("id").and_then(|v| v.as_array()) != Some(&expected_req_id)
        || reply.get("request_hash").and_then(|v| v.as_array()) != Some(&expected_csum)
    {
        return Err("aace.aac/wrong-bridge-response: id/request_hash mismatch".to_owned());
    }
    let outcome = reply
        .get("outcome")
        .ok_or_else(|| "aace.aac/missing-outcome".to_owned())?;
    if outcome.get("status").and_then(|v| v.as_str()) != Some("objects") {
        return Err(format!("aace.aac/bridge-rejected: {outcome}"));
    }
    if outcome.get("runtime").and_then(|v| v.as_str()) != Some("none") {
        return Err("aace.aac/expected-freestanding".to_owned());
    }

    let units_arr = outcome
        .get("units")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "aace.aac/missing-units".to_owned())?;
    let wrapper = outcome
        .get("wrapper")
        .ok_or_else(|| "aace.aac/missing-wrapper".to_owned())?;

    let re_sym = Regex::new(r"^ac8\.[0-9a-f]{16}\.(d\d+)$").unwrap();
    let mut offset = 0usize;
    let mut units: BTreeMap<String, (String, Vec<u8>)> = BTreeMap::new();
    let mut helpers: HashSet<String> = HashSet::new();
    let total_entries = units_arr.len() + 1;
    for idx in 0..total_entries {
        let is_wrapper = idx == units_arr.len();
        let entry = if is_wrapper { wrapper } else { &units_arr[idx] };
        let len = entry
            .get("len")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| "aace.aac/bad-unit-len".to_owned())? as usize;
        let end = offset + len;
        if !(offset < end && end <= payload.len()) {
            return Err("aace.aac/unit-bounds-error".to_owned());
        }
        let obj = &payload[offset..end];
        let hash_arr: Vec<Value> = blake3_bytes(obj).iter().map(|&b| json!(b)).collect();
        if entry.get("hash").and_then(|v| v.as_array()) != Some(&hash_arr) {
            return Err("aace.aac/unit-hash-mismatch".to_owned());
        }
        let valid_obj = if target == WINDOWS_TARGET {
            obj.starts_with(&[0x64, 0x86])
        } else {
            obj.len() >= 20
                && obj.starts_with(b"\x7fELF")
                && obj[4] == 2
                && u16::from_le_bytes([obj[18], obj[19]]) == ELF_MACHINE_AARCH64
        };
        if !valid_obj {
            return Err(format!("aace.aac/invalid-native-object for {target}"));
        }
        offset = end;
        if is_wrapper {
            continue;
        }
        let symbol = entry
            .get("symbol")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "aace.aac/missing-symbol".to_owned())?;
        if target != WINDOWS_TARGET && symbol == "_start" {
            continue;
        }
        let mut sym_nul = symbol.as_bytes().to_vec();
        sym_nul.push(0);
        let contains_sym = obj.windows(sym_nul.len()).any(|w| w == sym_nul.as_slice());
        if target != WINDOWS_TARGET
            && matches!(symbol, "mn_typed_trap" | "mn_lang_exit_report")
        {
            if helpers.contains(symbol) || !contains_sym {
                return Err(format!("aace.aac/unexpected-helper: {symbol}"));
            }
            helpers.insert(symbol.to_owned());
            continue;
        }
        let Some(cap) = re_sym.captures(symbol) else {
            return Err(format!("aace.aac/unexpected-symbol: {symbol}"));
        };
        let did = cap[1].to_owned();
        if units.contains_key(&did) || !contains_sym {
            return Err(format!("aace.aac/duplicate-or-missing-symbol: {symbol}"));
        }
        units.insert(did, (symbol.to_owned(), obj.to_vec()));
    }
    if offset != payload.len() {
        return Err("aace.aac/trailing-object-payload".to_owned());
    }
    Ok(units)
}

fn emit_aac_rust_wrapper(
    names: &BTreeMap<String, usize>,
    symbols: &BTreeMap<String, String>,
) -> String {
    let mut lines = vec![
        format!("#[unsafe(export_name = \"{}\")]", symbols["ahost"]),
        "pub extern \"C\" fn ahost(op: i32, x: i32, y: i32, z: i32) -> i32 {".to_owned(),
        "    super::host(op, x, y, z)".to_owned(),
        "}".to_owned(),
    ];
    for (name, &count) in names {
        let args: Vec<String> = (0..count).map(|i| format!("a{i}")).collect();
        let params = args
            .iter()
            .map(|a| format!("{a}: i32"))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!("pub fn {name}({params}) -> i32 {{"));
        lines.push("    unsafe extern \"C\" {".to_owned());
        lines.push(format!(
            "        #[link_name = \"{}\"] fn invoke({params}) -> i32;",
            symbols[name]
        ));
        lines.push("    }".to_owned());
        lines.push("    // SAFETY: AAC checked all parameters and the result as scalar i32.".to_owned());
        lines.push(format!("    unsafe {{ invoke({}) }}", args.join(", ")));
        lines.push("}".to_owned());
    }
    lines.join("\n") + "\n"
}

pub fn emit_aac(
    sdk: &ValidatedAaceSdk,
    src: &Path,
    out: &Path,
    names: &BTreeMap<String, usize>,
    namespace: &str,
) -> Result<(String, PathBuf), String> {
    let re_au = Regex::new(r"^au[0-9]+$").unwrap();
    if names.is_empty() || !names.keys().all(|k| re_au.is_match(k)) {
        return Err("aace.aac/invalid-exports".to_owned());
    }
    let re_ns = Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap();
    if !re_ns.is_match(namespace) {
        return Err(format!("aace.aac/invalid-namespace: {namespace}"));
    }
    if src.file_name().and_then(|n| n.to_str()) != Some("main.at") {
        return Err("aace.aac/bad-source: AAC partition must be a main.at file".to_owned());
    }
    let bridge = &sdk.bridge_path;
    if !bridge.is_file() {
        return Err(format!("aace.aac/missing-bridge: {}", bridge.display()));
    }

    std::fs::create_dir_all(out)
        .map_err(|e| format!("aace.aac/mkdir {}: {e}", out.display()))?;
    for existing in ["hir.txt", "mir.txt", "app.abc", "objects"] {
        if out.join(existing).exists() {
            return Err(format!(
                "aace.aac/already-exists: {} in {}",
                existing,
                out.display()
            ));
        }
    }
    let objdir = out.join("objects");
    std::fs::create_dir(&objdir)
        .map_err(|e| format!("aace.aac/mkdir-objects: {e}"))?;

    let min_name = names.keys().next().unwrap();
    let package = format!("{namespace}{min_name}");
    let owner = format!("{package}.main");
    let target = native_target_triple();
    let digest = sha256_file_hex(src)?;

    let hir = aac_compile_mode(&sdk.aac_path, src, out, &package, "hir")?;
    let ids = checked_aac_ids(&hir, &owner, names)?;
    if sha256_file_hex(src)? != digest {
        return Err("aace.aac/source-changed during HIR check".to_owned());
    }

    let report = aac_compile_mode(&sdk.aac_path, src, out, &package, "mir")?;
    let abc = out.join("app.abc");
    let abc_size = std::fs::metadata(&abc).map(|m| m.len()).unwrap_or(0);
    if !abc.is_file() || report.trim() != format!("MIR aac.base-mir/1 {abc_size}") {
        return Err(format!(
            "aace.aac/invalid-mir-report: {}",
            &report[..report.len().min(200)]
        ));
    }
    if sha256_file_hex(src)? != digest {
        return Err("aace.aac/source-changed during MIR compile".to_owned());
    }

    let objects = invoke_aac_bridge(&bridge, sdk, out, &owner, target)?;
    let id_vals: BTreeSet<&String> = ids.values().collect();
    let obj_keys: BTreeSet<&String> = objects.keys().collect();
    if id_vals != obj_keys {
        return Err("aace.aac/decl-object-mismatch".to_owned());
    }
    let mut symbols: BTreeMap<String, String> = BTreeMap::new();
    for (name, did) in &ids {
        symbols.insert(name.clone(), objects[did].0.clone());
    }
    write_json_pretty(&out.join("symbols.json"), &symbols)?;

    let mut members: Vec<String> = Vec::new();
    for (name, did) in &ids {
        if name == "ahost" || name == "main" {
            continue;
        }
        let obj_path = objdir.join(format!("{did}.o"));
        std::fs::write(&obj_path, &objects[did].1)
            .map_err(|e| format!("aace.aac/write-obj: {e}"))?;
        members.push(format!("objects/{did}.o"));
    }
    std::fs::write(out.join("members.rsp"), members.join("\n") + "\n")
        .map_err(|e| format!("aace.aac/write-rsp: {e}"))?;

    let lib = if target == WINDOWS_TARGET {
        let sysroot_out = run_step_logged(
            out,
            "sysroot",
            Path::new("rustc"),
            &["--print".to_owned(), "sysroot".to_owned()],
            &[],
            false,
        )?;
        let sysroot = String::from_utf8_lossy(&sysroot_out).trim().to_owned();
        let lld = PathBuf::from(sysroot)
            .join("lib/rustlib")
            .join(WINDOWS_TARGET)
            .join("bin/rust-lld.exe");
        let lib_name = format!("{package}.lib");
        run_step_logged(
            out,
            "archive",
            &lld,
            &[
                "-flavor".to_owned(),
                "link".to_owned(),
                "/lib".to_owned(),
                "/nologo".to_owned(),
                "/machine:x64".to_owned(),
                format!("/out:{lib_name}"),
                "@members.rsp".to_owned(),
            ],
            &[],
            false,
        )?;
        out.join(lib_name)
    } else {
        let lib_name = format!("lib{package}.a");
        run_step_logged(
            out,
            "archive",
            Path::new("ar"),
            &["rcs".to_owned(), lib_name.clone(), "@members.rsp".to_owned()],
            &[],
            false,
        )?;
        out.join(lib_name)
    };

    let body = emit_aac_rust_wrapper(names, &symbols);
    std::fs::write(out.join("backend.rs"), body.as_bytes())
        .map_err(|e| format!("aace.aac/write-backend: {e}"))?;
    write_json_pretty(
        &out.join("codegen.json"),
        &json!({
            "owner": owner,
            "exports": names,
            "source_sha256": digest,
            "sdk_digest": sdk.manifest.sdk_digest,
            "hir_sha256": sha256_file_hex(&out.join("hir.txt"))?,
            "abc_sha256": sha256_file_hex(&abc)?,
            "rust_sha256": sha256_file_hex(&out.join("backend.rs"))?,
            "library_sha256": sha256_file_hex(&lib)?,
        }),
    )?;
    Ok((body, lib))
}

// ---------------------------------------------------------------------------
// 3. AA2R HIR projection + emitter (`project_aac_hir_to_aa2r`, `emit_aa2r`)
// ---------------------------------------------------------------------------

fn extract_quoted_field(line: &str, key: &str) -> Option<String> {
    let needle = format!("{key}: \"");
    let idx = line.find(&needle)?;
    let bytes = line.as_bytes();
    let mut pos = idx + needle.len();
    let mut out = String::new();
    while pos < bytes.len() {
        let ch = line[pos..].chars().next()?;
        if ch == '\\' {
            let next_pos = pos + ch.len_utf8();
            if next_pos < bytes.len() {
                let next_ch = line[next_pos..].chars().next()?;
                out.push(ch);
                out.push(next_ch);
                pos = next_pos + next_ch.len_utf8();
                continue;
            }
        }
        if ch == '"' {
            return Some(out);
        }
        out.push(ch);
        pos += ch.len_utf8();
    }
    None
}

fn extract_bare_field(line: &str, key: &str) -> Option<String> {
    let needle = format!("{key}: ");
    let idx = line.find(&needle)?;
    let rest = line[idx + needle.len()..].trim_start();
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, ';' | ',' | '}'))
        .unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(rest[..end].to_owned())
    }
}

fn extract_quoted_list(line: &str, key: &str) -> Vec<String> {
    let needle = format!("{key}: [");
    let Some(idx) = line.find(&needle) else {
        return Vec::new();
    };
    let rest = &line[idx + needle.len()..];
    let Some(end) = rest.find(']') else {
        return Vec::new();
    };
    let slice = &rest[..end];
    let re = Regex::new(r#""([^"]*)""#).unwrap();
    re.captures_iter(slice).map(|c| c[1].to_owned()).collect()
}

struct HirDefEntry {
    did: usize,
    mid: usize,
    clean_name: String,
    fn_tid: usize,
    ret_tid: usize,
    body_sym: String,
}

struct HirBodyRaw {
    sym: String,
    owner_sym: String,
    entry_blk_sym: String,
    locals: Vec<String>,
    places: Vec<String>,
    exprs: Vec<String>,
    blocks: Vec<String>,
}

/// Pure structural projection from verified AAC `hir(...)` text to `AA2R_HIR\t1`.
pub fn project_aac_hir_to_aa2r(hir_text: &str, package: &str) -> Result<String, String> {
    if !hir_text.trim_start().starts_with("hir(") {
        return Err("aace.aa2r/bad-hir: expected verified AAC `hir(...)` text".to_owned());
    }
    let mut type_id_map: HashMap<String, usize> = HashMap::new();
    let mut type_lines: Vec<String> = Vec::new();
    let mut fn_ret_map: HashMap<String, usize> = HashMap::new();

    let mut mod_names: Vec<String> = vec!["main".to_owned()];
    let mut mod_ids: HashMap<String, usize> = HashMap::from([("main".to_owned(), 0)]);
    let mut def_id_map: HashMap<String, usize> = HashMap::new();
    let mut defs: Vec<HirDefEntry> = Vec::new();
    let mut entry_did: Option<usize> = None;

    let mut bodies: Vec<HirBodyRaw> = Vec::new();
    let mut cur_body: Option<HirBodyRaw> = None;

    for raw in hir_text.lines() {
        let line = raw.trim();
        if line.starts_with("type ") {
            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.len() < 3 {
                return Err(format!("aace.aa2r/bad-type-line: {line}"));
            }
            let (sym, kind) = (toks[1], toks[2]);
            let tid = type_lines.len();
            type_id_map.insert(sym.to_owned(), tid);
            if matches!(
                kind,
                "i8" | "u8" | "i32" | "u32" | "i64" | "u64" | "f32" | "f64" | "bool" | "char"
                    | "str" | "Str" | "unit"
            ) {
                type_lines.push(format!("TYPE\t{tid}\t{kind}\n"));
            } else if kind == "function" {
                let params = extract_quoted_list(line, "params");
                let res_sym = extract_quoted_field(line, "result")
                    .ok_or_else(|| format!("aace.aa2r/missing-result: {line}"))?;
                let &ret_tid = type_id_map
                    .get(&res_sym)
                    .ok_or_else(|| format!("aace.aa2r/unknown-result-type: {res_sym}"))?;
                fn_ret_map.insert(sym.to_owned(), ret_tid);
                type_lines.push(format!("TYPE\t{tid}\tfn\t{}\t{ret_tid}\n", params.len()));
            } else {
                return Err(format!("aace.aa2r/unsupported-type: {kind}"));
            }
        } else if line.starts_with("function ") {
            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.len() < 3 {
                return Err(format!("aace.aa2r/bad-fn-line: {line}"));
            }
            let (dsym, tsym) = (toks[1], toks[2]);
            let full_name = extract_quoted_field(line, "name").unwrap_or_default();
            let body_sym = extract_quoted_field(line, "body").unwrap_or_default();
            let fn_tid = *type_id_map
                .get(tsym)
                .ok_or_else(|| format!("aace.aa2r/unknown-fn-type: {tsym}"))?;
            let ret_tid = *fn_ret_map
                .get(tsym)
                .ok_or_else(|| format!("aace.aa2r/unknown-fn-ret: {tsym}"))?;
            let prefix = format!("{package}.");
            let (mid, clean_name) = if let Some(rest) = full_name.strip_prefix(&prefix) {
                if let Some((mname, fname)) = rest.rsplit_once('.') {
                    let m_clean = mname.replace('.', "_");
                    let mid = *mod_ids.entry(m_clean.clone()).or_insert_with(|| {
                        let id = mod_names.len();
                        mod_names.push(m_clean);
                        id
                    });
                    (mid, fname.to_owned())
                } else {
                    (0, rest.to_owned())
                }
            } else if let Some((mname, fname)) = full_name.rsplit_once('.') {
                let m_clean = mname.replace('.', "_");
                let mid = *mod_ids.entry(m_clean.clone()).or_insert_with(|| {
                    let id = mod_names.len();
                    mod_names.push(m_clean);
                    id
                });
                (mid, fname.to_owned())
            } else {
                (0, full_name)
            };
            let did = defs.len();
            if mid == 0 && clean_name == "main" {
                entry_did = Some(did);
            }
            def_id_map.insert(dsym.to_owned(), did);
            defs.push(HirDefEntry {
                did,
                mid,
                clean_name,
                fn_tid,
                ret_tid,
                body_sym,
            });
        } else if line.starts_with("body ") {
            if let Some(prev) = cur_body.take() {
                bodies.push(prev);
            }
            let toks: Vec<&str> = line.split_whitespace().collect();
            cur_body = Some(HirBodyRaw {
                sym: toks.get(1).copied().unwrap_or_default().to_owned(),
                owner_sym: extract_quoted_field(line, "owner").unwrap_or_default(),
                entry_blk_sym: extract_quoted_field(line, "entry").unwrap_or_default(),
                locals: Vec::new(),
                places: Vec::new(),
                exprs: Vec::new(),
                blocks: Vec::new(),
            });
        } else if let Some(b) = cur_body.as_mut() {
            if line.starts_with("local ") {
                b.locals.push(line.to_owned());
            } else if line.starts_with("place ") {
                b.places.push(line.to_owned());
            } else if line.starts_with("expr ") {
                b.exprs.push(line.to_owned());
            } else if line.starts_with("block ") {
                b.blocks.push(line.to_owned());
            }
        }
    }
    if let Some(last) = cur_body.take() {
        bodies.push(last);
    }

    let entry_did = entry_did.ok_or_else(|| "aace.aa2r/no-main".to_owned())?;

    fn resolve_expr_type(
        line: &str,
        type_id_map: &mut HashMap<String, usize>,
        type_lines: &mut Vec<String>,
    ) -> Result<usize, String> {
        if let Some(tsym) = extract_quoted_field(line, "type") {
            if let Some(&tid) = type_id_map.get(&tsym) {
                return Ok(tid);
            }
        }
        if let Some(bare) = extract_bare_field(line, "type") {
            if matches!(bare.as_str(), "str" | "Str" | "i32" | "bool" | "unit") {
                let key = format!("__builtin_{bare}");
                let tid = *type_id_map.entry(key).or_insert_with(|| {
                    let id = type_lines.len();
                    type_lines.push(format!("TYPE\t{id}\t{bare}\n"));
                    id
                });
                return Ok(tid);
            }
        }
        Err(format!("aace.aa2r/unknown-expr-type: {line}"))
    }

    let body_sym_to_id: HashMap<String, usize> = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| (b.sym.clone(), i))
        .collect();
    let re_loop = Regex::new(r#"loop\(id: "([^"]+)""#).unwrap();
    let mut body_chunks: Vec<String> = Vec::new();

    for (bid, b) in bodies.iter().enumerate() {
        let owner_did = *def_id_map
            .get(&b.owner_sym)
            .ok_or_else(|| format!("aace.aa2r/unknown-owner: {}", b.owner_sym))?;
        let mut local_map: HashMap<String, usize> = HashMap::new();
        let mut local_roles: Vec<String> = Vec::new();
        let mut local_lines: Vec<String> = Vec::new();
        for (lid, line) in b.locals.iter().enumerate() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            let (lsym, tsym) = (toks[1], toks[2]);
            let ltid = *type_id_map
                .get(tsym)
                .ok_or_else(|| format!("aace.aa2r/unknown-local-type: {tsym}"))?;
            let lname = extract_quoted_field(line, "name")
                .unwrap_or_else(|| format!("__tmp_{lid}"));
            let role = extract_bare_field(line, "role").unwrap_or_else(|| "binding".to_owned());
            let pidx: i64 = extract_bare_field(line, "index")
                .and_then(|s| s.strip_suffix("u32").unwrap_or(&s).parse::<i64>().ok())
                .unwrap_or(-1);
            let flags = if extract_bare_field(line, "mutable").as_deref() == Some("true") {
                1
            } else {
                0
            };
            local_map.insert(lsym.to_owned(), lid);
            local_roles.push(role.clone());
            local_lines.push(format!("LOCAL\t{lid}\t{ltid}\t{role}\t{pidx}\t{flags}\t{lname}\n"));
        }

        let mut place_map: HashMap<String, usize> = HashMap::new();
        let mut place_lines: Vec<String> = Vec::new();
        for (pid, line) in b.places.iter().enumerate() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            let psym = toks[1];
            let lsym = extract_quoted_field(line, "local").unwrap_or_default();
            let tsym = extract_quoted_field(line, "type").unwrap_or_default();
            let lid = local_map[&lsym];
            let ptid = type_id_map[&tsym];
            let pmut = if extract_bare_field(line, "access").as_deref() == Some("mutable") {
                1
            } else {
                0
            };
            place_map.insert(psym.to_owned(), pid);
            place_lines.push(format!("PLACE\t{pid}\t{lid}\t{ptid}\t{pmut}\t-\n"));
        }

        let mut expr_map: HashMap<String, usize> = HashMap::new();
        let mut expr_read_local: HashMap<usize, usize> = HashMap::new();
        let mut expr_children: HashMap<usize, Vec<usize>> = HashMap::new();
        for (eid, line) in b.exprs.iter().enumerate() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            expr_map.insert(toks[1].to_owned(), eid);
        }

        let mut expr_lines: Vec<String> = Vec::new();
        for (eid, line) in b.exprs.iter().enumerate() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            let kind = toks[2];
            let etid = resolve_expr_type(line, &mut type_id_map, &mut type_lines)?;
            let (op, a1, a2, a3, pay): (&str, i64, i64, i64, String) = match kind {
                "constant" => {
                    let raw_val = extract_bare_field(line, "value").unwrap_or_default();
                    if raw_val == "true" || raw_val == "false" {
                        (
                            "const_bool",
                            if raw_val == "true" { 1 } else { 0 },
                            0,
                            0,
                            "-".to_owned(),
                        )
                    } else if let Some(num) = raw_val.strip_suffix("i32") {
                        let v: i64 = num
                            .parse()
                            .map_err(|e| format!("aace.aa2r/bad-i32 {raw_val}: {e}"))?;
                        ("const_i32", v, 0, 0, "-".to_owned())
                    } else {
                        ("const_num", 0, 0, 0, raw_val)
                    }
                }
                "str_lit" => {
                    let txt = extract_quoted_field(line, "text")
                        .ok_or_else(|| format!("aace.aa2r/missing-str-lit: {line}"))?;
                    ("str_lit", 0, 0, 0, txt)
                }
                "read_local" => {
                    let lsym = extract_quoted_field(line, "local").unwrap_or_default();
                    let lid = local_map[&lsym];
                    expr_read_local.insert(eid, lid);
                    ("read_local", lid as i64, 0, 0, "-".to_owned())
                }
                "text_len" | "text_len_bytes" | "text_clone" | "text_to_owned"
                | "text_to_borrowed" | "move" => {
                    let sub = expr_map[&extract_quoted_field(line, "operand").unwrap_or_default()];
                    expr_children.insert(eid, vec![sub]);
                    (kind, sub as i64, 0, 0, "-".to_owned())
                }
                "text_concat" => {
                    let lhs = expr_map[&extract_quoted_field(line, "lhs").unwrap_or_default()];
                    let rhs = expr_map[&extract_quoted_field(line, "rhs").unwrap_or_default()];
                    expr_children.insert(eid, vec![lhs, rhs]);
                    ("text_concat", lhs as i64, rhs as i64, 0, "-".to_owned())
                }
                "binary" | "logical" => {
                    let op_s = extract_bare_field(line, "op").unwrap_or_default();
                    let lhs = expr_map[&extract_quoted_field(line, "lhs").unwrap_or_default()];
                    let rhs = expr_map[&extract_quoted_field(line, "rhs").unwrap_or_default()];
                    expr_children.insert(eid, vec![lhs, rhs]);
                    let ovf = if line.contains("overflow: trap") { 1 } else { 0 };
                    (kind, lhs as i64, rhs as i64, ovf, op_s)
                }
                "unary" => {
                    let op_s = extract_bare_field(line, "op").unwrap_or_default();
                    let sub = expr_map[&extract_quoted_field(line, "operand").unwrap_or_default()];
                    expr_children.insert(eid, vec![sub]);
                    ("unary", sub as i64, 0, 0, op_s)
                }
                "call" => {
                    let callee =
                        def_id_map[&extract_quoted_field(line, "callee").unwrap_or_default()];
                    let arg_syms = extract_quoted_list(line, "eval_args");
                    let arg_ids: Vec<usize> = arg_syms.iter().map(|a| expr_map[a]).collect();
                    expr_children.insert(eid, arg_ids.clone());
                    let pay = if arg_ids.is_empty() {
                        "-".to_owned()
                    } else {
                        let ids_s = arg_ids
                            .iter()
                            .map(|x| x.to_string())
                            .collect::<Vec<_>>()
                            .join(",");
                        let bi = (0..arg_ids.len())
                            .map(|i| format!("{i}:{i}"))
                            .collect::<Vec<_>>()
                            .join(",");
                        format!("{ids_s}|{bi}")
                    };
                    ("call", callee as i64, arg_ids.len() as i64, 0, pay)
                }
                other => return Err(format!("aace.aa2r/unsupported-expr: {other}")),
            };
            expr_lines.push(format!("EXPR\t{eid}\t{etid}\t{op}\t{a1}\t{a2}\t{a3}\t{pay}\n"));
        }

        let mut blk_map: HashMap<String, usize> = HashMap::new();
        let mut loop_map: HashMap<String, usize> = HashMap::new();
        let mut let_locals: HashSet<usize> = HashSet::new();
        let mut blk_raw_stmts: Vec<Vec<String>> = Vec::new();

        for (blkid, line) in b.blocks.iter().enumerate() {
            let ksym = line.split_whitespace().nth(1).unwrap_or_default();
            blk_map.insert(ksym.to_owned(), blkid);
            for cap in re_loop.captures_iter(line) {
                let qsym = cap[1].to_owned();
                let next_id = loop_map.len();
                loop_map.entry(qsym).or_insert(next_id);
            }
            let brace = line.find('{').unwrap_or(0);
            let rbrace = line.rfind('}').unwrap_or(line.len());
            let inner = if rbrace > brace {
                &line[brace + 1..rbrace]
            } else {
                ""
            };
            let stmts: Vec<String> = inner
                .split("{}")
                .map(|c| c.trim().to_owned())
                .filter(|c| !c.is_empty())
                .collect();
            for st in &stmts {
                if st.starts_with("let(") {
                    if let Some(lsym) = extract_quoted_field(st, "local") {
                        if let Some(&lid) = local_map.get(&lsym) {
                            let_locals.insert(lid);
                        }
                    }
                }
            }
            blk_raw_stmts.push(stmts);
        }

        fn collect_locals(
            eid: usize,
            seen: &mut HashSet<usize>,
            expr_read_local: &HashMap<usize, usize>,
            expr_children: &HashMap<usize, Vec<usize>>,
            found: &mut BTreeSet<usize>,
        ) {
            if !seen.insert(eid) {
                return;
            }
            if let Some(&lid) = expr_read_local.get(&eid) {
                found.insert(lid);
            }
            if let Some(ch) = expr_children.get(&eid) {
                for &c in ch {
                    collect_locals(c, seen, expr_read_local, expr_children, found);
                }
            }
        }

        let entry_blkid = blk_map[&b.entry_blk_sym];
        let mut block_lines: Vec<String> = Vec::new();
        for (blkid, stmts) in blk_raw_stmts.iter().enumerate() {
            let mut stmts_out: Vec<String> = Vec::new();
            for st in stmts {
                if st.starts_with("let(") {
                    let lid = local_map[&extract_quoted_field(st, "local").unwrap_or_default()];
                    let eid = expr_map[&extract_quoted_field(st, "value").unwrap_or_default()];
                    stmts_out.push(format!("STMT\tlet\t{lid}\t{eid}\t0\n"));
                } else if st.starts_with("assign(") {
                    let pid = place_map[&extract_quoted_field(st, "place").unwrap_or_default()];
                    let eid = expr_map[&extract_quoted_field(st, "value").unwrap_or_default()];
                    stmts_out.push(format!("STMT\tassign\t{pid}\t{eid}\t0\n"));
                } else if st.starts_with("eval(") {
                    let eid = expr_map[&extract_quoted_field(st, "value").unwrap_or_default()];
                    stmts_out.push(format!("STMT\teval\t{eid}\t0\t0\n"));
                } else if st.starts_with("return(") {
                    let eid = expr_map[&extract_quoted_field(st, "value").unwrap_or_default()];
                    stmts_out.push(format!("STMT\treturn\t{eid}\t0\t0\n"));
                } else if st.starts_with("fail(") {
                    let eid = expr_map[&extract_quoted_field(st, "value").unwrap_or_default()];
                    stmts_out.push(format!("STMT\tfail\t{eid}\t0\t0\n"));
                } else if st.starts_with("if(") {
                    let ceid = expr_map[&extract_quoted_field(st, "cond").unwrap_or_default()];
                    let tblk = blk_map[&extract_quoted_field(st, "then").unwrap_or_default()];
                    let eblk: i64 = extract_quoted_field(st, "else")
                        .map(|s| blk_map[&s] as i64)
                        .unwrap_or(-1);
                    stmts_out.push(format!("STMT\tif\t{ceid}\t{tblk}\t{eblk}\n"));
                } else if st.starts_with("loop(") {
                    let qid = loop_map[&extract_quoted_field(st, "id").unwrap_or_default()];
                    let bblk = blk_map[&extract_quoted_field(st, "body").unwrap_or_default()];
                    stmts_out.push(format!("STMT\tloop\t{qid}\t{bblk}\t0\n"));
                } else if st.starts_with("break(") {
                    let qid = loop_map[&extract_quoted_field(st, "target").unwrap_or_default()];
                    stmts_out.push(format!("STMT\tbreak\t{qid}\t0\t0\n"));
                } else if st.starts_with("continue(") {
                    let qid = loop_map[&extract_quoted_field(st, "target").unwrap_or_default()];
                    stmts_out.push(format!("STMT\tcontinue\t{qid}\t0\t0\n"));
                } else if st.starts_with("try(") {
                    let bblk = blk_map[&extract_quoted_field(st, "body").unwrap_or_default()];
                    let cblk: i64 = extract_quoted_field(st, "catch")
                        .map(|s| blk_map[&s] as i64)
                        .unwrap_or(-1);
                    let fblk: i64 = extract_quoted_field(st, "finally")
                        .map(|s| blk_map[&s] as i64)
                        .unwrap_or(-1);
                    let eloc: i64 = if cblk >= 0 {
                        let mut found = BTreeSet::new();
                        for cst in &blk_raw_stmts[cblk as usize] {
                            if let Some(vsym) = extract_quoted_field(cst, "value") {
                                if let Some(&veid) = expr_map.get(&vsym) {
                                    let mut seen = HashSet::new();
                                    collect_locals(
                                        veid,
                                        &mut seen,
                                        &expr_read_local,
                                        &expr_children,
                                        &mut found,
                                    );
                                }
                            }
                        }
                        found
                            .into_iter()
                            .find(|lid| !let_locals.contains(lid) && local_roles[*lid] != "param")
                            .map(|lid| lid as i64)
                            .unwrap_or(-1)
                    } else {
                        -1
                    };
                    stmts_out.push(format!("STMT\ttry\t{bblk}\t{cblk}\t{fblk}\t{eloc}\n"));
                } else {
                    return Err(format!("aace.aa2r/unsupported-stmt: {st}"));
                }
            }
            block_lines.push(format!("BLOCK\t{blkid}\t{}\n", stmts_out.len()));
            block_lines.extend(stmts_out);
        }

        let mut chunk = String::new();
        chunk.push_str(&format!(
            "BODY\t{bid}\t{owner_did}\t{entry_blkid}\t{}\t{}\t{}\t{}\t{}\n",
            local_lines.len(),
            place_lines.len(),
            expr_lines.len(),
            b.blocks.len(),
            loop_map.len()
        ));
        for l in local_lines {
            chunk.push_str(&l);
        }
        for l in place_lines {
            chunk.push_str(&l);
        }
        for l in expr_lines {
            chunk.push_str(&l);
        }
        for l in block_lines {
            chunk.push_str(&l);
        }
        body_chunks.push(chunk);
    }

    let mut out = String::new();
    out.push_str("AA2R_HIR\t1\n");
    out.push_str("SCHEMA\tauto.hir.checked/1\n");
    out.push_str("STATUS\tchecked\n");
    out.push_str(&format!("PACKAGE\t{package}\n"));
    out.push_str(&format!("ENTRY\t{entry_did}\n"));
    for (mid, mname) in mod_names.iter().enumerate() {
        out.push_str(&format!("MODULE\t{mid}\t{mname}\n"));
    }
    for l in &type_lines {
        out.push_str(l);
    }
    for d in &defs {
        let bid = body_sym_to_id[&d.body_sym];
        out.push_str(&format!(
            "DEF\t{}\tfn\t{}\t{}\t{}\t{}\t{bid}\n",
            d.did, d.mid, d.clean_name, d.fn_tid, d.ret_tid
        ));
    }
    for c in body_chunks {
        out.push_str(&c);
    }
    out.push_str(&format!("END\t{}\t{}\n", defs.len(), type_lines.len()));
    Ok(out)
}

fn wrap_aa2r_module(
    project: &Path,
    hir: &Path,
    names: &BTreeMap<String, usize>,
) -> Result<String, String> {
    let manifest_bytes = std::fs::read(project.join("aa2r.manifest.json"))
        .map_err(|e| format!("aace.aa2r/read-manifest: {e}"))?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| format!("aace.aa2r/parse-manifest: {e}"))?;
    let files = manifest
        .get("files")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "aace.aa2r/missing-manifest-files".to_owned())?;
    let mut members: HashMap<String, String> = HashMap::new();
    for item in files {
        let p = item.get("path").and_then(|v| v.as_str()).unwrap_or_default();
        let h = item.get("sha256").and_then(|v| v.as_str()).unwrap_or_default();
        members.insert(p.to_owned(), h.to_owned());
    }
    let expected_keys: HashSet<&str> = ["Cargo.toml", "src/main.rs", "src/aa2r_rt.rs"]
        .into_iter()
        .collect();
    let actual_keys: HashSet<&str> = members.keys().map(|s| s.as_str()).collect();
    let hir_sha = sha256_file_hex(hir)?;
    if manifest.get("schema").and_then(|v| v.as_str()) != Some("aa2r.project-manifest/1")
        || manifest.get("emitter").and_then(|v| v.as_str()) != Some("aa2r-pure-auto/1")
        || manifest.get("offline_zero_external_deps").and_then(|v| v.as_bool()) != Some(true)
        || manifest.get("input_hir_sha256").and_then(|v| v.as_str()) != Some(hir_sha.as_str())
        || manifest.get("modules").and_then(|v| v.as_u64()) != Some(1)
        || actual_keys != expected_keys
    {
        return Err("aace.aa2r/unexpected-manifest".to_owned());
    }
    for (rel, expected_hash) in &members {
        if sha256_file_hex(&project.join(rel))? != *expected_hash {
            return Err(format!("aace.aa2r/manifest-hash-mismatch: {rel}"));
        }
    }

    let main_src = std::fs::read_to_string(project.join("src/main.rs"))
        .map_err(|e| format!("aace.aa2r/read-main: {e}"))?;
    let runtime_src = std::fs::read_to_string(project.join("src/aa2r_rt.rs"))
        .map_err(|e| format!("aace.aa2r/read-rt: {e}"))?;
    let Some((_, after_rt)) = main_src.split_once("pub mod aa2r_rt;") else {
        return Err("aace.aa2r/unexpected-layout: missing aa2r_rt".to_owned());
    };
    let Some((body_raw, _)) = after_rt.split_once("\nfn main()") else {
        return Err("aace.aa2r/unexpected-layout: missing fn main".to_owned());
    };
    let stub = "pub fn ahost(mut op: i32, mut x: i32, mut y: i32, mut z: i32) -> Result<i32, crate::aa2r_rt::Aa2rTrap> {\n    return Ok(0i32);\n}";
    if !body_raw.trim_start().starts_with(stub) || body_raw.matches("pub fn ahost(").count() != 1 {
        return Err("aace.aa2r/missing-ahost-stub".to_owned());
    }
    let body = body_raw.replacen(
        stub,
        &stub.replace("0i32", "super::super::host(op, x, y, z)"),
        1,
    );

    let re_sig = Regex::new(
        r"(?m)^pub fn (\w+)\(([^)]*)\) -> Result<i32, crate::aa2r_rt::Aa2rTrap> \{",
    )
    .unwrap();
    let re_param = Regex::new(r"^mut \w+: i32$").unwrap();
    let mut signatures: HashMap<String, String> = HashMap::new();
    for cap in re_sig.captures_iter(&body) {
        signatures.insert(cap[1].to_owned(), cap[2].to_owned());
    }

    let mut parts = vec![
        "#[allow(unused_assignments, unused_mut, unused_variables, unused_parens, dead_code, unreachable_code)]".to_owned(),
        "mod emitted {".to_owned(),
        "mod aa2r_rt {".to_owned(),
        runtime_src,
        "}".to_owned(),
        body.replace("crate::", "self::"),
        "}".to_owned(),
    ];
    for (name, &arity) in names {
        let Some(sig) = signatures.get(name) else {
            return Err(format!("aace.aa2r/missing-export: {name}"));
        };
        let params: Vec<&str> = if sig.is_empty() {
            Vec::new()
        } else {
            sig.split(", ").collect()
        };
        if params.len() != arity || !params.iter().all(|p| re_param.is_match(p)) {
            return Err(format!("aace.aa2r/wrong-signature: {name}"));
        }
        let args: Vec<String> = (0..arity).map(|i| format!("arg{i}")).collect();
        let decl = args
            .iter()
            .map(|a| format!("{a}: i32"))
            .collect::<Vec<_>>()
            .join(", ");
        parts.push(format!("pub fn {name}({decl}) -> i32 {{"));
        parts.push(format!(
            "    emitted::{name}({}).expect(\"AA2R trap in {name}\")",
            args.join(", ")
        ));
        parts.push("}".to_owned());
    }
    Ok(parts.join("\n") + "\n")
}

pub fn emit_aa2r(
    sdk: &ValidatedAaceSdk,
    src: &Path,
    out: &Path,
    names: &BTreeMap<String, usize>,
) -> Result<String, String> {
    let re_ident = Regex::new(r"^[a-zA-Z_][a-zA-Z_0-9]*$").unwrap();
    for name in names.keys() {
        if !re_ident.is_match(name) || matches!(name.as_str(), "ahost" | "aa2r_user_main") {
            return Err(format!("aace.aa2r/invalid-export: {name}"));
        }
    }
    std::fs::create_dir_all(out)
        .map_err(|e| format!("aace.aa2r/mkdir {}: {e}", out.display()))?;
    let raw = out.join("main.hir");
    let hir = out.join("aa2r.hir");
    let project = out.join("rust");
    for p in [&raw, &hir, &project] {
        if p.exists() {
            return Err(format!("aace.aa2r/already-exists: {}", p.display()));
        }
    }
    let aa2r_bin = &sdk.aa2r_path;
    if !aa2r_bin.is_file() {
        return Err(format!("aace.aa2r/missing-bin: {}", aa2r_bin.display()));
    }

    let source_hash = sha256_file_hex(src)?;
    let out_str = out.display().to_string();
    run_step_logged(
        out,
        "aac",
        &sdk.aac_path,
        &[],
        &[
            ("A2X_RT_BUDGET", "2000000000000".to_owned()),
            ("TEMP", out_str.clone()),
            ("TMP", out_str.clone()),
            ("CARGO_NET_OFFLINE", "true".to_owned()),
            ("AAC1047_INPUT", posix_path(src)),
            ("AAC1047_HIR", "1".to_owned()),
            ("AAC1047_OUTPUT", posix_path(&raw)),
            ("AAC1047_SYS_TARGET", sys_target_name().to_owned()),
            ("AAC1047_STEPS", "200000000".to_owned()),
            ("AAC1047_TYPED", "1".to_owned()),
        ],
        true,
    )?;
    if sha256_file_hex(src)? != source_hash {
        return Err("aace.aa2r/source-changed during AAC check".to_owned());
    }
    let raw_text = std::fs::read_to_string(&raw)
        .map_err(|e| format!("aace.aa2r/read-hir: {e}"))?;
    let projected = project_aac_hir_to_aa2r(&raw_text, "app")?;
    std::fs::write(&hir, projected.as_bytes())
        .map_err(|e| format!("aace.aa2r/write-aa2r-hir: {e}"))?;

    run_step_logged(
        out,
        "aa2r",
        &aa2r_bin,
        &["emit".to_owned(), posix_path(&hir), posix_path(&project)],
        &[
            ("A2X_RT_BUDGET", "2000000000000".to_owned()),
            ("TEMP", out_str.clone()),
            ("TMP", out_str),
            ("CARGO_NET_OFFLINE", "true".to_owned()),
        ],
        true,
    )?;

    let fragment = wrap_aa2r_module(&project, &hir, names)?;
    std::fs::write(out.join("backend.rs"), fragment.as_bytes())
        .map_err(|e| format!("aace.aa2r/write-backend: {e}"))?;
    write_json_pretty(
        &out.join("codegen.json"),
        &json!({
            "backend": "aa2r",
            "sdk_digest": sdk.manifest.sdk_digest,
            "exports": names,
            "source_sha256": source_hash,
            "aac_hir_sha256": sha256_file_hex(&raw)?,
            "aa2r_hir_sha256": sha256_file_hex(&hir)?,
            "module_sha256": sha256_file_hex(&out.join("backend.rs"))?,
        }),
    )?;
    Ok(fragment)
}

// ---------------------------------------------------------------------------
// 4. AAV embedded VM host (`emit_vm`, port of `aace_abc_host.py`)
// ---------------------------------------------------------------------------

const AAV_CORE_MODS: &[&str] = &[
    "aa2r_rt",
    "std_bytes",
    "std_conv",
    "num",
    "value",
    "abc_decode",
    "exec",
];

const AAV_PER_ENTRY: &[&str] = &[
    "frames",
    "f_slots",
    "f_wbs",
    "g_vals",
    "inner_out",
    "h_stats",
    "h_strs",
    "h_str_bytes",
    "h_views",
    "h_recs",
    "h_rec_fields",
    "h_lists",
    "h_list_elems",
    "h_vars",
    "h_places",
    "h_clos",
    "h_clos_fields",
    "h_objs",
    "h_obj_entries",
    "h_dyns",
];

const AAV_PER_INSTRUCTION: &[&str] = &["bout", "cout", "aa2r_l172_avals", "aa2r_l107_co"];

fn replace_once(source: &str, needle: &str, replacement: &str) -> Result<String, String> {
    if source.matches(needle).count() != 1 {
        return Err(format!("aace.aav/bind-site-mismatch: {needle:?}"));
    }
    Ok(source.replacen(needle, replacement, 1))
}

fn bind_aav_slots(mut source: String) -> Result<String, String> {
    let init = "slot_base = Some(crate::aa2r_rt::checked_div_i32(crate::aa2r_rt::list_len(&(f_slots.clone())), 3i32)?);";
    let init_repl = format!(
        "{init}\n    if n_slots >= 0 {{\n        let count = crate::aa2r_rt::checked_mul_i32(n_slots, 3)?;\n        let mut data = f_slots.borrow_mut();\n        let len = data.len();\n        data.resize(len + count as usize, 0);\n        drop(data);\n        let base = slot_base.unwrap();\n        frames.borrow_mut().extend([func_idx, entry_blk, 0, base, n_slots, ret_dst, closure_env, wb_off]);\n        return Ok(base);\n    }}"
    );
    source = replace_once(&source, init, &init_repl)?;

    let before_wb = "__agg_sc_0 = Some(apply_wb.clone());";
    let before_wb_repl = format!(
        "\n    if clos_env.unwrap() < 0 && wb_off.unwrap() < 0 && slot_base.unwrap() >= 0 && n_slots.unwrap() >= 0 {{\n        let mut data = f_slots.borrow_mut();\n        let lo = slot_base.unwrap() as usize * 3;\n        if lo + n_slots.unwrap() as usize * 3 == data.len() &&\n           data[lo..].chunks_exact(3).all(|slot| super::abc_plain(slot[0])) {{\n            data.truncate(lo);\n            frames.borrow_mut().truncate(fbase.unwrap() as usize);\n            return Ok(0);\n        }}\n    }}\n    {before_wb}"
    );
    source = replace_once(&source, before_wb, &before_wb_repl)?;

    let old = "old_tag = Some(crate::aa2r_rt::list_get(&(f_slots.clone()), idx.";
    let old_repl = format!(
        "\n    {{\n        let mut data = f_slots.borrow_mut();\n        if let Some(dest) = data.get_mut(idx.unwrap() as usize..).and_then(|s| s.get_mut(..3)) {{\n            if super::abc_plain(dest[0]) {{\n                dest.copy_from_slice(&[tag, p0, p1]);\n                return Ok(0);\n            }}\n        }}\n    }}\n    {old}"
    );
    replace_once(&source, old, &old_repl)
}

const AAV_HOST_CALL_SNIPPET: &str = r#"
if let Some(result) = super::abc_dispatch(
    abc_module, b.unwrap(), d.unwrap(), e.unwrap(), sbase.unwrap(),
    &aux, f_slots.as_ref().unwrap(),
)? {
    crate::value::slot_set(
        f_slots.as_ref().unwrap().clone(), sbase.unwrap(), a.unwrap(),
        crate::value::v_i32()?, result, 0, h_stats.clone(), h_strs.clone(),
        h_views.clone(), h_recs.clone(), h_rec_fields.clone(), h_lists.clone(),
        h_list_elems.clone(), h_vars.clone(), h_clos.clone(), h_clos_fields.clone(),
        h_objs.clone(), h_obj_entries.clone(), h_dyns.clone(),
    )?;
} else "#;

fn bind_aav_calls(mut source: String) -> Result<String, String> {
    let params = "abc_module: usize, abc_frame: &super::AbcFrame, ";
    for (name, args) in [
        ("exec_module_mode", "usize::MAX, &super::AbcFrame::default(), "),
        ("exec_core_with_state", "abc_module, abc_frame, "),
    ] {
        let decl = format!("pub fn {name}(");
        let call = format!("crate::exec::{name}(");
        source = replace_once(&source, &decl, &format!("{decl}{params}"))?;
        source = replace_once(&source, &call, &format!("{call}{args}"))?;
    }
    source = replace_once(
        &source,
        "init_args = Some(crate::aa2r_rt::list_new::<i32>());",
        "init_args = Some(abc_frame.args.clone());",
    )?;
    for (i, &var) in AAV_PER_ENTRY
        .iter()
        .chain(AAV_PER_INSTRUCTION.iter())
        .enumerate()
    {
        let expr = if i < AAV_PER_ENTRY.len() {
            format!("abc_frame.buffers[{i}].clone()")
        } else {
            format!("abc_frame.reset({i})")
        };
        source = replace_once(
            &source,
            &format!(" {var} = Some(crate::aa2r_rt::list_new::<i32>());"),
            &format!(" {var} = Some({expr});"),
        )?;
    }
    let output = "ret_str = Some({ let __a0 = aa2r_l239_rt.";
    let output_repl = format!(
        "if abc_module != usize::MAX\n                            && aa2r_l239_rt == Some(crate::value::v_i32()?) {{\n                            abc_frame.integer.set(aa2r_l240_rp0);\n                        }} else {{ {output}"
    );
    source = replace_once(&source, output, &output_repl)?;
    let tail = "crate::value::format_value(__a0, __a1, __a2, __a3, __a4, __a5, __a6, __a7)? });";
    source = replace_once(&source, tail, &format!("{tail} }}"))?;

    let branch = "if (op.as_ref().ok_or(crate::aa2r_rt::Aa2rTrap::VariantBranch)?.clone() == crate::abc_decode::op_call()?) {";
    if source.matches(branch).count() != 1 {
        return Err("aace.aav/missing-op-call".to_owned());
    }
    let (prefix, rest) = source.split_once(branch).unwrap();
    let gate = "if (crate::aa2r_rt::checked_div_i32(crate::aa2r_rt::list_len(&(frames.";
    let window = &rest[..rest.len().min(1600)];
    let Some(gate_pos) = window.find(gate) else {
        return Err("aace.aav/unexpected-op-call-guard".to_owned());
    };
    if !window[..gate_pos].contains("trap_unsupported") {
        return Err("aace.aav/missing-trap-unsupported".to_owned());
    }
    let patched_rest = rest.replacen(gate, &format!("{AAV_HOST_CALL_SNIPPET}{gate}"), 1);
    Ok(format!("{prefix}{branch}{patched_rest}"))
}

const AAV_EMBED_RUNTIME: &str = r#"
type AbcList = aa2r_rt::Aa2rList<i32>;
type AbcImage = [AbcList; 9];
#[inline]
fn abc_plain(tag: i32) -> bool {
    tag == value::v_uninit().unwrap() || tag == value::v_i32().unwrap() || tag == value::v_bool().unwrap()
}
struct AbcModule {
    image: AbcImage,
    integer_arities: Vec<Option<i32>>,
}

#[derive(Default)]
struct AbcFrame {
    args: AbcList,
    status: AbcList,
    integer: std::cell::Cell<Option<i32>>,
    buffers: [AbcList; ABC_BUFFER_COUNT],
}

impl AbcFrame {
    fn reset(&self, i: usize) -> AbcList {
        self.buffers[i].borrow_mut().clear();
        self.buffers[i].clone()
    }

    fn recycle(self) {
        let mut words = 0;
        for list in self.buffers.iter().chain([&self.args, &self.status]) {
            if std::rc::Rc::strong_count(list) != 1 { return; }
            let mut buf = list.borrow_mut();
            words += buf.capacity();
            if words > 32768 { return; }
            buf.clear();
        }
        self.integer.set(None);
        ABC_FREE.with(|pool| {
            let mut free = pool.borrow_mut();
            if free.len() < 16 { free.push(self); }
        });
    }
}

std::thread_local! {
    static ABC_IMAGES: Vec<std::cell::OnceCell<AbcModule>> =
        ABC_BYTES.iter().map(|_| std::cell::OnceCell::new()).collect();
    static ABC_FREE: std::cell::RefCell<Vec<AbcFrame>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn abc_decode_image(bytes: &[u8]) -> AbcModule {
    let input = aa2r_rt::list_new();
    input.borrow_mut().extend(bytes.iter().copied().map(i32::from));
    let image: AbcImage = std::array::from_fn(|_| aa2r_rt::list_new());
    let [meta, types, consts, pool, funcs, slots, blocks, code, aux] = image.clone();
    let rc = abc_decode::decode_abc_bytes(input, meta, types, consts, pool, funcs,
        slots, blocks, code, aux).expect("AAV ABC decoder trap");
    assert_eq!(rc, 0, "ABC rejected by AAV: {:?}", abc_decode::reject_code_str(rc));
    let funcs = &image[4];
    let integer_arities = (0..aa2r_rt::list_len(funcs)/8)
        .map(|entry| abc_integer_signature(funcs, &image[1], &image[8], entry)
             .expect("invalid ABC signature"))
        .collect();
    AbcModule { image, integer_arities }
}

fn abc_integer_signature(funcs: &AbcList, types: &AbcList, aux: &AbcList,
                         entry: i32) -> Result<Option<i32>, aa2r_rt::Aa2rTrap> {
    use self::aa2r_rt::list_get as get;
    let sig = get(funcs, entry * 8)? * 4;
    let integer = abc_decode::ty_i32()?;
    if get(types, sig)? != abc_decode::ty_fn()?
        || get(types, get(types, sig+2)? * 4)? != integer { return Ok(None); }
    let argc = get(types, sig+1)?;
    let offset = get(types, sig+3)?;
    for i in 0..argc {
        if get(types, get(aux, offset+i)? * 4)? != integer { return Ok(None); }
    }
    Ok(Some(argc))
}

fn abc_dispatch(module: usize, entry: i32, argc: i32, offset: i32, base: i32,
                aux: &AbcList, slots: &AbcList)
                -> Result<Option<i32>, aa2r_rt::Aa2rTrap> {
    use self::aa2r_rt::list_get as get;
    if module == usize::MAX || !abc_is_import(entry) || argc < 0 ||
        !ABC_IMAGES.with(|cache| cache[module].get().unwrap()
            .integer_arities.get(entry as usize) == Some(&Some(argc))) {
        return Ok(None);
    }
    let mut small = [0; 4];
    let mut large;
    let args = if argc <= 4 { &mut small[..argc as usize] } else {
        large = vec![0; argc as usize];
        &mut large[..]
    };
    for i in 0..argc {
        let at = (base + get(aux, offset+i)?) * 3;
        if get(slots, at)? != value::v_i32()? { return Ok(None); }
        args[i as usize] = get(slots, at+1)?;
    }
    Ok(host_call(module, entry, args))
}

pub fn run_abc(module: usize, entry: i32, args: &[i32]) -> i32 {
    let [meta, types, consts, pool, funcs, slots, blocks, code, aux] =
        ABC_IMAGES.with(|cache| {
            let item = cache[module].get_or_init(|| abc_decode_image(ABC_BYTES[module]));
            assert_eq!(item.integer_arities.get(entry as usize), Some(&Some(args.len() as i32)),
                "expected an integer ABC entry m{module} f{entry} arity {}", args.len());
            item.image.clone()
        });
    let frame = ABC_FREE.with(|pool| pool.borrow_mut().pop()).unwrap_or_default();
    let tag = value::v_i32().unwrap();
    for &n in args { frame.args.borrow_mut().extend([tag, n, 0]); }
    exec::exec_module_mode(module, &frame, meta, types, consts, pool, funcs,
        slots, blocks, code, aux, entry, 200_000_000, 0, frame.status.clone())
        .expect("AAV execution trap");
    let st = frame.status.borrow();
    assert!(st.len() == 4 && st[0] == 0 && st[1] == 0 && st[3] == 0,
            "AAV m{module} f{entry} failed: {st:?}");
    drop(st);
    let result = frame.integer.get().expect("non-i32 AAV result");
    frame.recycle();
    result
}
"#;

pub fn emit_vm_module(vm_src: &Path, modules: &[PathBuf]) -> Result<String, String> {
    if modules.is_empty() {
        return Err("aace.aav/empty-modules: at least one ABC module is required".to_owned());
    }
    let parent = vm_src
        .parent()
        .ok_or_else(|| format!("aace.aav/bad-vm-src: {}", vm_src.display()))?;
    let manifest_raw = std::fs::read(parent.join("aa2r.manifest.json"))
        .map_err(|e| format!("aace.aav/read-vm-manifest: {e}"))?;
    let manifest: Value = serde_json::from_slice(&manifest_raw)
        .map_err(|e| format!("aace.aav/parse-vm-manifest: {e}"))?;
    if manifest.get("emitter").and_then(|v| v.as_str()) != Some("aa2r-pure-auto/1")
        || manifest.get("package").and_then(|v| v.as_str()) != Some("aav_ui_recovered")
    {
        return Err("aace.aav/unexpected-vm-manifest".to_owned());
    }
    let mut digests: HashMap<String, String> = HashMap::new();
    if let Some(files) = manifest.get("files").and_then(|v| v.as_array()) {
        for item in files {
            if let (Some(p), Some(h)) = (
                item.get("path").and_then(|v| v.as_str()),
                item.get("sha256").and_then(|v| v.as_str()),
            ) {
                digests.insert(p.to_owned(), h.to_owned());
            }
        }
    }

    let mut out = String::new();
    out.push_str("mod vm {\n");
    for &name in AAV_CORE_MODS {
        let file = vm_src.join(format!("{name}.rs"));
        let raw = std::fs::read(&file)
            .map_err(|e| format!("aace.aav/read-vm-core {}: {e}", file.display()))?;
        let key = format!("src/{name}.rs");
        if digests.get(&key).map(|s| s.as_str()) != Some(sha256_bytes_hex(&raw).as_str()) {
            return Err(format!("aace.aav/vm-core-hash-mismatch: {name}"));
        }
        let mut text = String::from_utf8(raw)
            .map_err(|e| format!("aace.aav/vm-core-utf8 {name}: {e}"))?;
        if name == "exec" {
            text = bind_aav_calls(text)?;
        }
        if name == "value" {
            text = bind_aav_slots(text)?;
        }
        out.push_str("#[allow(unused_assignments)]\nmod ");
        out.push_str(name);
        out.push_str(" {\n");
        out.push_str(&text.replace("crate::", "super::"));
        out.push_str("\n}\n");
    }

    out.push_str("static ABC_BYTES: &[&[u8]] = &[\n");
    for path in modules {
        let data = std::fs::read(path)
            .map_err(|e| format!("aace.aav/read-abc {}: {e}", path.display()))?;
        if !(40..=8_388_608).contains(&data.len())
            || !(data.starts_with(b"AVAD") || data.starts_with(b"AVAB"))
        {
            return Err(format!("aace.aav/unexpected-abc: {}", path.display()));
        }
        out.push_str("b\"");
        for b in &data {
            out.push_str(&format!("\\x{b:02x}"));
        }
        out.push_str("\",\n");
    }
    let buf_count = AAV_PER_ENTRY.len() + AAV_PER_INSTRUCTION.len();
    out.push_str("];\n");
    out.push_str("fn abc_is_import(entry:i32) -> bool { matches!(entry, 0) }\n");
    out.push_str(&format!("const ABC_BUFFER_COUNT: usize = {buf_count};\n"));
    out.push_str(AAV_EMBED_RUNTIME);
    out.push_str(
        "\nfn host_call(_:usize, entry:i32, args:&[i32]) -> Option<i32> {\n    if entry == 0 {\n        Some(super::host(args[0], args[1], args[2], args[3]))\n    } else { None }\n}\n}\n",
    );
    Ok(out)
}

// ---------------------------------------------------------------------------
// 5. Static library archiver (`archive_libs`) + Parallel unit compiler
// ---------------------------------------------------------------------------

pub fn archive_libs(folder: &Path, libs: &[PathBuf]) -> Result<PathBuf, String> {
    if cfg!(windows) {
        let sysroot_out = run_step_logged(
            folder,
            "sysroot",
            Path::new("rustc"),
            &["--print".to_owned(), "sysroot".to_owned()],
            &[],
            false,
        )?;
        let sysroot = String::from_utf8_lossy(&sysroot_out).trim().to_owned();
        let lld = PathBuf::from(sysroot)
            .join("lib/rustlib")
            .join(WINDOWS_TARGET)
            .join("bin/rust-lld.exe");
        let library = folder.join("app.lib");
        let mut args = vec![
            "-flavor".to_owned(),
            "link".to_owned(),
            "/lib".to_owned(),
            "/nologo".to_owned(),
            "/machine:x64".to_owned(),
            format!("/out:{}", library.display()),
        ];
        for l in libs {
            args.push(l.display().to_string());
        }
        run_step_logged(folder, "archive", &lld, &args, &[], false)?;
        return Ok(library);
    }

    let library = folder.join("libapp.a");
    if library.exists() {
        let _ = std::fs::remove_file(&library);
    }
    let mut mri = format!("CREATE {}\n", posix_path(&library));
    for lib in libs {
        let abs = std::fs::canonicalize(lib).unwrap_or_else(|_| lib.clone());
        mri.push_str(&format!("ADDLIB {}\n", posix_path(&abs)));
    }
    mri.push_str("SAVE\nEND\n");
    let mut child = Command::new("ar")
        .arg("-M")
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("aace.aac/spawn-ar-M: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(mri.as_bytes())
            .map_err(|e| format!("aace.aac/write-ar-M: {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("aace.aac/wait-ar-M: {e}"))?;
    let size = std::fs::metadata(&library).map(|m| m.len()).unwrap_or(0);
    if !output.status.success() || !library.is_file() || size == 0 {
        return Err(format!(
            "aace.aac/ar-M-failed (exit={:?}): {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(library)
}

/// Compile all partition units in parallel (bounded to `jobs` threads).
pub fn compile_units_parallel(
    units: &[PartitionUnit],
    backend: AaceDesktopBackend,
    sdk: &ValidatedAaceSdk,
    out_code_dir: &Path,
    jobs: usize,
    namespace: &str,
) -> Result<Vec<CompiledUnit>, String> {
    std::fs::create_dir_all(out_code_dir)
        .map_err(|e| format!("aace.sdk/mkdir {}: {e}", out_code_dir.display()))?;
    let next_idx = Mutex::new(0usize);
    let results: Mutex<Vec<Option<Result<CompiledUnit, String>>>> =
        Mutex::new((0..units.len()).map(|_| None).collect());
    let worker_count = jobs.clamp(1, 8).min(units.len().max(1));

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                let idx = {
                    let mut guard = next_idx.lock().unwrap();
                    if *guard >= units.len() {
                        return;
                    }
                    let cur = *guard;
                    *guard += 1;
                    cur
                };
                let unit = &units[idx];
                let res = compile_single_unit(unit, backend, sdk, out_code_dir, namespace);
                let mut out_guard = results.lock().unwrap();
                out_guard[idx] = Some(res);
            });
        }
    });

    let mut compiled = Vec::with_capacity(units.len());
    for slot in results.into_inner().unwrap() {
        compiled.push(slot.expect("worker filled slot")?);
    }
    Ok(compiled)
}

fn compile_single_unit(
    unit: &PartitionUnit,
    backend: AaceDesktopBackend,
    sdk: &ValidatedAaceSdk,
    out_code_dir: &Path,
    namespace: &str,
) -> Result<CompiledUnit, String> {
    let unit_dir = out_code_dir.join(format!("u{}", unit.index));
    std::fs::create_dir(&unit_dir)
        .map_err(|e| format!("aace.sdk/mkdir {}: {e}", unit_dir.display()))?;
    let src = unit_dir.join("main.at");
    std::fs::write(&src, unit.source.as_bytes())
        .map_err(|e| format!("aace.sdk/write {}: {e}", src.display()))?;
    let expected_bytes = unit.source.as_bytes();

    let (raw_rust, object) = match backend {
        AaceDesktopBackend::Aav => (String::new(), Some(compile_vm(sdk, &src, &unit_dir)?)),
        AaceDesktopBackend::Aac => {
            let (r, lib) = emit_aac(sdk, &src, &unit_dir.join("build"), &unit.exports, namespace)?;
            (r, Some(lib))
        }
        AaceDesktopBackend::Aa2r => {
            let r = emit_aa2r(sdk, &src, &unit_dir.join("build"), &unit.exports)?;
            (r, None)
        }
    };
    let actual_bytes = std::fs::read(&src)
        .map_err(|e| format!("aace.sdk/re-read {}: {e}", src.display()))?;
    if actual_bytes != expected_bytes {
        return Err(format!("aace.sdk/changed-input: {}", src.display()));
    }
    let source_sha256 = sha256_bytes_hex(&actual_bytes);
    let object_sha256 = match &object {
        Some(p) => Some(sha256_file_hex(p)?),
        None => None,
    };
    let (rust_mod, rust_sha256) = if !raw_rust.is_empty() {
        let mod_path = unit_dir.join("mod.rs");
        std::fs::write(&mod_path, raw_rust.as_bytes())
            .map_err(|e| format!("aace.sdk/write {}: {e}", mod_path.display()))?;
        let sha = sha256_bytes_hex(raw_rust.as_bytes());
        (format!("mod abc{} {{\n{}\n}}\n", unit.index, raw_rust), Some(sha))
    } else {
        (String::new(), None)
    };
    Ok(CompiledUnit {
        index: unit.index,
        rust_mod,
        object,
        record: UnitRecord {
            index: unit.index,
            span: unit.span,
            source_sha256,
            object_sha256,
            rust_sha256,
        },
    })
}

/// Optional Linux AAC trap symbol emitted once per binary (`emit_trap = true`).
pub const LINUX_AAC_TRAP_RS: &str = r#"
#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
pub extern "C" fn mn_typed_trap(code: i32) -> ! {
    eprintln!("AAC typed trap: code={code}");
    std::process::exit(101);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aq01_body_hash_matches_known_length_prefixed_blake3() {
        let meta = b"{\"ok\":1}";
        let payload = b"AVAD\x00\x00\x01\x00";
        let got = aq01_body_hash(meta, payload);
        let mut buf = Vec::new();
        buf.extend_from_slice(&(meta.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(meta);
        buf.extend_from_slice(payload);
        assert_eq!(got, *blake3::hash(&buf).as_bytes());
    }

    #[test]
    fn project_aac_hir_to_aa2r_handles_minimal_function() {
        let sample = r#"hir(
 module m0 { path: "app.main" }
 type t0 i32 {}
 type s0 function { params: []; result: "t0" }
 function d0 s0 { name: "app.main"; body: "b0" }
 body b0 { owner: "d0"; entry: "k0"
  locals {
  }
  expressions {
   expr e0 constant { type: "t0"; value: 42i32 }
  }
  blocks {
   block k0 { return(value: "e0") {} }
  }
 }
)"#;
        let out = project_aac_hir_to_aa2r(sample, "app").expect("project hir");
        assert!(out.starts_with("AA2R_HIR\t1\n"));
        assert!(out.contains("TYPE\t0\ti32\n"));
        assert!(out.contains("TYPE\t1\tfn\t0\t0\n"));
        assert!(out.contains("DEF\t0\tfn\t0\tmain\t1\t0\t0\n"));
        assert!(out.contains("EXPR\t0\t0\tconst_i32\t42\t0\t0\t-\n"));
        assert!(out.contains("STMT\treturn\t0\t0\t0\n"));
        assert!(out.ends_with("END\t1\t2\n"));
    }
}
