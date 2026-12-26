//! PLAN-291: process client for the AACE checked-event producer (`M4CE/1`).
//!
//! One isolated `m4-checked-events check` process per component source. The
//! response is bound to the request that produced it (fresh `request_id`,
//! component, generation, file set, producer identity and the snapshot
//! digest recomputed from the very bytes that were sent) before any fact is
//! handed to the Rust generator. A rejection keeps the producer's code,
//! stage and author range; a failed or stale check is never turned into an
//! empty or default result.
//!
//! The default product path never constructs this client.
//!
//! Environment (all three required together):
//! - `M4CE_TOOL`: absolute path to the `m4-checked-events` example binary
//! - `M4CE_GEN1`: absolute path to the prepared Gen1 compile entry directory
//! - `M4CE_IDENTITY`: absolute path to the identity file written by
//!   `m4-checked-events prepare`
//! - optional `M4CE_STATE_ROOT`: base directory for per-check request and
//!   state files (default: a `m4-checked-events` directory under the
//!   process temporary directory)

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use auto_ui_compiler::ui_gen::checked_events::{
    CheckedEventError, CheckedEventSource, CheckedReport, ExpectedRequest,
};

pub const ENV_TOOL: &str = "M4CE_TOOL";
pub const ENV_GEN1: &str = "M4CE_GEN1";
pub const ENV_IDENTITY: &str = "M4CE_IDENTITY";
pub const ENV_STATE_ROOT: &str = "M4CE_STATE_ROOT";
pub const ENV_NAMES: [&str; 3] = [ENV_TOOL, ENV_GEN1, ENV_IDENTITY];

pub const PROTOCOL: &str = "M4CE/1";
pub const PACKAGE: &str = "app";
pub const ENTRY: &str = "main";
pub const FILE_NAME: &str = "main.at";
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
/// The producer's own deadline for one check (the tool kills and reaps it).
pub const CHECK_TIMEOUT_MS: u64 = 20_000;

/// One executed `check` command, for evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckCommand {
    pub argv: Vec<String>,
    pub exit_code: i32,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    package: String,
    entry: String,
    component: String,
    module_generation: i64,
    files: Vec<(String, i64, i64, usize)>,
    identity: (String, String, String),
    source_blake3: String,
}

pub struct M4CheckedEvents {
    tool: PathBuf,
    gen1: PathBuf,
    identity_path: PathBuf,
    identity: (String, String, String),
    state_root: PathBuf,
    /// Full-identity validated cache: only consulted AFTER expected identity,
    /// current on-disk identity, generation, and file inventory are verified.
    cache: Mutex<HashMap<CacheKey, CheckedReport>>,
    commands: Mutex<Vec<CheckCommand>>,
    /// Raw `M4CE/1` responses by `request_id`, for evidence.
    responses: Mutex<HashMap<String, serde_json::Value>>,
}

impl M4CheckedEvents {
    /// Build the client from the environment. Returns the configuration error
    /// (missing variable, non-absolute path, unreadable identity) instead of a
    /// half-configured client.
    pub fn from_env() -> Result<Self, String> {
        let get = |name: &str| -> Result<PathBuf, String> {
            std::env::var(name)
                .map_err(|_| format!("`{name}` is not set"))
                .and_then(|v| {
                    let p = PathBuf::from(v);
                    if !p.is_absolute() {
                        Err(format!("`{name}` must be an absolute path"))
                    } else {
                        Ok(p)
                    }
                })
        };
        let tool = get(ENV_TOOL)?;
        let gen1 = get(ENV_GEN1)?;
        let identity = get(ENV_IDENTITY)?;
        let state_root = match std::env::var(ENV_STATE_ROOT) {
            Ok(v) if !v.is_empty() => {
                let p = PathBuf::from(v);
                if !p.is_absolute() {
                    return Err(format!("`{ENV_STATE_ROOT}` must be an absolute path"));
                }
                p
            }
            _ => std::env::temp_dir().join("auto-ui-m4-checked-events"),
        };
        Self::new(&tool, &gen1, &identity, &state_root)
    }

    pub fn new(
        tool: &Path,
        gen1: &Path,
        identity_path: &Path,
        state_root: &Path,
    ) -> Result<Self, String> {
        if !tool.is_file() {
            return Err(format!(
                "checked-event tool `{}` is missing",
                tool.display()
            ));
        }
        if !gen1.join("compile.manifest").is_file() {
            return Err(format!(
                "Gen1 directory `{}` has no compile.manifest",
                gen1.display()
            ));
        }
        let identity = read_identity_file(identity_path)?;
        Ok(Self {
            tool: tool.to_path_buf(),
            gen1: gen1.to_path_buf(),
            identity_path: identity_path.to_path_buf(),
            identity,
            state_root: state_root.to_path_buf(),
            cache: Mutex::new(HashMap::new()),
            commands: Mutex::new(Vec::new()),
            responses: Mutex::new(HashMap::new()),
        })
    }

    /// Expected `(compiler, package, checker)` identity pinned when constructed.
    pub fn identity(&self) -> &(String, String, String) {
        &self.identity
    }

    /// Re-verify the on-disk identity file against the pinned identity.
    pub fn verify_current_identity(&self) -> Result<(), CheckedEventError> {
        let current = read_identity_file(&self.identity_path).map_err(|e| CheckedEventError {
            code: "m4.event/identity".into(),
            stage: "identity".into(),
            message: format!("cannot re-verify current producer identity: {e}"),
            range: None,
        })?;
        if current != self.identity {
            return Err(CheckedEventError {
                code: "m4.event/identity".into(),
                stage: "identity".into(),
                message: "prepared producer identity on disk changed since client creation".into(),
                range: None,
            });
        }
        Ok(())
    }

    /// Run one uncached `M4CE/1` check for a full multi-file project snapshot
    /// (`M6` dual-protocol path), verifying request identity, package, entry,
    /// generation, file inventory, and recomputed BLAKE3 snapshot.
    #[allow(clippy::too_many_arguments)]
    pub fn check_snapshot_files(
        &self,
        request_id: &str,
        package: &str,
        entry_file: &str,
        component: &str,
        instance: &str,
        module_generation: i64,
        files: &[(String, i64, i64, Vec<u8>)],
        expected_identity: &(String, String, String),
    ) -> Result<(CheckedReport, String, serde_json::Value), CheckedEventError> {
        if expected_identity != &self.identity {
            return Err(CheckedEventError {
                code: "m4.event/identity".into(),
                stage: "identity".into(),
                message: "the generator expects a different compiler/package/checker identity than the prepared producer".into(),
                range: None,
            });
        }
        self.verify_current_identity()?;
        if module_generation < 1 {
            return Err(CheckedEventError {
                code: "m4.event/generation".into(),
                stage: "request".into(),
                message: format!("module_generation must be >= 1, got {module_generation}"),
                range: None,
            });
        }
        if files.is_empty() {
            return Err(CheckedEventError {
                code: "m4.event/files".into(),
                stage: "request".into(),
                message: "project file inventory must not be empty".into(),
                range: None,
            });
        }
        for (name, version, epoch, _) in files {
            if *version < 1 || *epoch != module_generation {
                return Err(CheckedEventError {
                    code: "m4.event/files".into(),
                    stage: "request".into(),
                    message: format!(
                        "file `{name}` has version={version}, epoch={epoch} (expected epoch={module_generation})"
                    ),
                    range: None,
                });
            }
        }
        let entry_stem = entry_file.strip_suffix(".at").unwrap_or(entry_file);
        let expected = ExpectedRequest {
            request_id: request_id.to_string(),
            component: component.to_string(),
            module_generation,
            files: files
                .iter()
                .map(|(n, v, e, b)| (n.clone(), *v, *e, b.len()))
                .collect(),
            identity: expected_identity.clone(),
        };
        let response = self.run_check_files(
            request_id,
            package,
            entry_stem,
            component,
            instance,
            module_generation,
            files,
            expected_identity,
        )?;
        let report = CheckedReport::from_response_for_package(
            &response,
            &expected,
            Some(package),
            Some(entry_stem),
        )?;
        let snapshot = response
            .get("snapshot")
            .and_then(|s| s.as_str())
            .ok_or_else(|| transport("ok response has no snapshot"))?
            .to_string();
        let expected_snapshot = compute_m4ce_snapshot_bytes(files);
        if expected_snapshot != snapshot {
            return Err(CheckedEventError {
                code: "m4.event/snapshot".into(),
                stage: "identity".into(),
                message: "response snapshot differs from the digest of the sent source files"
                    .into(),
                range: None,
            });
        }
        Ok((report, snapshot, response))
    }

    /// The `check` commands executed so far.
    pub fn commands(&self) -> Vec<CheckCommand> {
        self.commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The raw `(request_id, response)` pairs received so far.
    pub fn responses(&self) -> Vec<(String, serde_json::Value)> {
        self.responses
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(id, value)| (id.clone(), value.clone()))
            .collect()
    }

    fn run_check(
        &self,
        expected: &ExpectedRequest,
        source: &str,
    ) -> Result<serde_json::Value, CheckedEventError> {
        let files: Vec<(String, i64, i64, Vec<u8>)> = expected
            .files
            .iter()
            .map(|(name, version, epoch, _)| {
                (name.clone(), *version, *epoch, source.as_bytes().to_vec())
            })
            .collect();
        self.run_check_files(
            &expected.request_id,
            PACKAGE,
            ENTRY,
            &expected.component,
            &format!("{}-1", expected.component),
            expected.module_generation,
            &files,
            &expected.identity,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn run_check_files(
        &self,
        request_id: &str,
        package: &str,
        entry_stem: &str,
        component: &str,
        instance: &str,
        module_generation: i64,
        files: &[(String, i64, i64, Vec<u8>)],
        expected_identity: &(String, String, String),
    ) -> Result<serde_json::Value, CheckedEventError> {
        let dir = self.state_root.join(request_id);
        std::fs::create_dir_all(&dir)
            .map_err(|e| transport(format!("cannot create state directory: {e}")))?;
        let cleanup_dir = dir.clone();
        let _cleanup = scopeguard(&cleanup_dir);
        let request_path = dir.join("request.json");
        let mut encoded_files = Vec::with_capacity(files.len());
        for (name, version, epoch, bytes) in files {
            let content = std::str::from_utf8(bytes)
                .map_err(|e| transport(format!("file `{name}` is not valid UTF-8: {e}")))?;
            encoded_files.push(serde_json::json!({
                "name": name,
                "version": version,
                "epoch": epoch,
                "content": content,
            }));
        }
        let request = serde_json::json!({
            "protocol": PROTOCOL,
            "request_id": request_id,
            "package": package,
            "entry": entry_stem,
            "component": component,
            "instance": instance,
            "module_generation": module_generation,
            "files": encoded_files,
            "expected": {
                "compiler": expected_identity.0,
                "package": expected_identity.1,
                "checker": expected_identity.2,
            },
        });
        std::fs::write(
            &request_path,
            serde_json::to_vec(&request)
                .map_err(|e| transport(format!("cannot encode request: {e}")))?,
        )
        .map_err(|e| transport(format!("cannot write request: {e}")))?;
        let argv = vec![
            self.tool.to_string_lossy().into_owned(),
            "check".to_string(),
            "--gen1".to_string(),
            self.gen1.to_string_lossy().into_owned(),
            "--request".to_string(),
            request_path.to_string_lossy().into_owned(),
            "--state".to_string(),
            dir.join("state").to_string_lossy().into_owned(),
            "--timeout-ms".to_string(),
            CHECK_TIMEOUT_MS.to_string(),
        ];
        let started = std::time::Instant::now();
        let output = std::process::Command::new(&argv[0])
            .args(&argv[1..])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .map_err(|e| transport(format!("cannot run checked-event tool: {e}")))?;
        self.commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(CheckCommand {
                argv: argv.clone(),
                exit_code: output.status.code().unwrap_or(-1),
                elapsed_ms: started.elapsed().as_millis(),
            });
        if output.stdout.len() > MAX_RESPONSE_BYTES {
            return Err(transport("response exceeds the size bound"));
        }
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let response: serde_json::Value = serde_json::from_str(&stdout)
            .map_err(|e| transport(format!("response is not JSON: {e}")))?;
        self.responses
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(request_id.to_string(), response.clone());
        Ok(response)
    }
}

impl CheckedEventSource for M4CheckedEvents {
    fn check(
        &self,
        component: &str,
        source: &str,
        expected: &ExpectedRequest,
    ) -> Result<CheckedReport, CheckedEventError> {
        // PLAN-296 T-02: ALWAYS validate component, expected identity, current
        // on-disk identity, generation, and file inventory BEFORE consulting
        // the cache. A cache hit also re-verifies current identity and report
        // binding before returning.
        if expected.component != component {
            return Err(CheckedEventError {
                code: "m4.event/identity".into(),
                stage: "identity".into(),
                message: format!(
                    "expected component `{}` differs from requested component `{component}`",
                    expected.component
                ),
                range: None,
            });
        }
        if expected.identity != self.identity {
            return Err(CheckedEventError {
                code: "m4.event/identity".into(),
                stage: "identity".into(),
                message: "the generator expects a different compiler/package/checker identity than the prepared producer".into(),
                range: None,
            });
        }
        self.verify_current_identity()?;
        if expected.module_generation < 1 || expected.files.is_empty() {
            return Err(CheckedEventError {
                code: "m4.event/files".into(),
                stage: "request".into(),
                message: "invalid module_generation or empty file list".into(),
                range: None,
            });
        }
        for (name, version, epoch, bytes) in &expected.files {
            if *version < 1 || *epoch != expected.module_generation || *bytes != source.len() {
                return Err(CheckedEventError {
                    code: "m4.event/files".into(),
                    stage: "request".into(),
                    message: format!(
                        "file `{name}` metadata (version={version}, epoch={epoch}, bytes={bytes}) disagrees with current request"
                    ),
                    range: None,
                });
            }
        }
        let key = CacheKey {
            package: PACKAGE.to_string(),
            entry: ENTRY.to_string(),
            component: component.to_string(),
            module_generation: expected.module_generation,
            files: expected.files.clone(),
            identity: expected.identity.clone(),
            source_blake3: blake3::hash(source.as_bytes()).to_hex().to_string(),
        };
        if let Some(report) = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned()
        {
            self.verify_current_identity()?;
            if report.component != expected.component
                || report.module_generation != expected.module_generation
            {
                return Err(CheckedEventError {
                    code: "m4.event/identity".into(),
                    stage: "identity".into(),
                    message: "cached report disagrees with current request identity".into(),
                    range: None,
                });
            }
            return Ok(report);
        }
        let response = self.run_check(expected, source)?;
        let report = CheckedReport::from_response_for_package(
            &response,
            expected,
            Some(PACKAGE),
            Some(ENTRY),
        )?;
        // The response's snapshot must be the digest of the bytes just sent.
        let snapshot = response
            .get("snapshot")
            .and_then(|s| s.as_str())
            .ok_or_else(|| transport("ok response has no snapshot"))?;
        let files: Vec<(String, i64, i64, Vec<u8>)> = expected
            .files
            .iter()
            .map(|(name, version, epoch, _)| {
                (name.clone(), *version, *epoch, source.as_bytes().to_vec())
            })
            .collect();
        if compute_m4ce_snapshot_bytes(&files) != snapshot {
            return Err(CheckedEventError {
                code: "m4.event/snapshot".into(),
                stage: "identity".into(),
                message: "response snapshot differs from the digest of the sent source".into(),
                range: None,
            });
        }
        self.cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, report.clone());
        Ok(report)
    }
}

pub fn compute_m4ce_snapshot_bytes(files: &[(String, i64, i64, Vec<u8>)]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"m4ce-snapshot/1\n");
    for (name, version, epoch, bytes) in files {
        hasher.update(name.as_bytes());
        hasher.update(&[0]);
        hasher.update(version.to_string().as_bytes());
        hasher.update(&[0]);
        hasher.update(epoch.to_string().as_bytes());
        hasher.update(&[0]);
        hasher.update(bytes);
        hasher.update(&[0]);
    }
    hasher.finalize().to_hex().to_string()
}

fn read_identity_file(identity_path: &Path) -> Result<(String, String, String), String> {
    let text = std::fs::read_to_string(identity_path)
        .map_err(|e| format!("cannot read identity `{}`: {e}", identity_path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("identity `{}` is not JSON: {e}", identity_path.display()))?;
    let identity = value.get("identity").ok_or_else(|| {
        format!(
            "identity `{}` has no `identity` object",
            identity_path.display()
        )
    })?;
    let read = |key: &str| -> Result<String, String> {
        identity
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| format!("identity `{}` lacks `{key}`", identity_path.display()))
    };
    let identity = (read("compiler")?, read("package")?, read("checker")?);
    if identity.2 != "m4ce-event/1" {
        return Err(format!(
            "identity checker is `{}` but `m4ce-event/1` is required",
            identity.2
        ));
    }
    Ok(identity)
}

fn transport(message: impl Into<String>) -> CheckedEventError {
    CheckedEventError {
        code: "m4.event/transport".into(),
        stage: "transport".into(),
        message: message.into(),
        range: None,
    }
}

/// Removes the per-check directory when the guard drops.
fn scopeguard(dir: &Path) -> impl Drop + '_ {
    struct Guard<'a>(&'a Path);
    impl Drop for Guard<'_> {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0);
        }
    }
    Guard(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_tool_is_a_configuration_error() {
        let dir = tempfile::tempdir().unwrap();
        let identity = dir.path().join("identity.json");
        std::fs::write(
            &identity,
            r#"{"identity":{"compiler":"a","package":"b","checker":"m4ce-event/1"}}"#,
        )
        .unwrap();
        let client = M4CheckedEvents::new(
            &dir.path().join("no-such-tool"),
            &dir.path(),
            &identity,
            &dir.path().join("state"),
        );
        let Err(err) = client else {
            panic!("a missing producer must be a configuration error");
        };
        assert!(err.contains("is missing"), "{err}");
    }

    #[test]
    fn wrong_checker_identity_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("compile.manifest"), "x").unwrap();
        let tool = dir.path().join("tool");
        std::fs::write(&tool, "x").unwrap();
        let identity = dir.path().join("identity.json");
        std::fs::write(
            &identity,
            r#"{"identity":{"compiler":"a","package":"b","checker":"m4ce-event/2"}}"#,
        )
        .unwrap();
        let Err(err) =
            M4CheckedEvents::new(&tool, dir.path(), &identity, &dir.path().join("state"))
        else {
            panic!("a foreign checker identity must be refused");
        };
        assert!(err.contains("`m4ce-event/1` is required"), "{err}");
    }

    #[test]
    fn cache_validates_identity_and_generation_before_hit() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("compile.manifest"), "x").unwrap();
        let tool = dir.path().join("tool");
        std::fs::write(&tool, "x").unwrap();
        let identity_path = dir.path().join("identity.json");
        std::fs::write(
            &identity_path,
            r#"{"identity":{"compiler":"c1","package":"p1","checker":"m4ce-event/1"}}"#,
        )
        .unwrap();
        let client =
            M4CheckedEvents::new(&tool, dir.path(), &identity_path, &dir.path().join("state"))
                .unwrap();
        let source = "widget Calendar {}";
        let good_id = (
            "c1".to_string(),
            "p1".to_string(),
            "m4ce-event/1".to_string(),
        );
        let good_files = vec![(FILE_NAME.to_string(), 1, 1, source.len())];
        // Pre-warm cache directly for gen=1 with good identity.
        let key = CacheKey {
            package: PACKAGE.to_string(),
            entry: ENTRY.to_string(),
            component: "Calendar".to_string(),
            module_generation: 1,
            files: good_files.clone(),
            identity: good_id.clone(),
            source_blake3: blake3::hash(source.as_bytes()).to_hex().to_string(),
        };
        client.cache.lock().unwrap().insert(
            key,
            CheckedReport {
                component: "Calendar".to_string(),
                module_generation: 1,
                package: Some(PACKAGE.to_string()),
                entry: Some(ENTRY.to_string()),
                expected_module: Some("app.main".to_string()),
                sends: Vec::new(),
            },
        );

        // 1) Matching identity hits cache without spawning `tool`.
        let hit = client
            .check(
                "Calendar",
                source,
                &ExpectedRequest {
                    request_id: "r1".into(),
                    component: "Calendar".into(),
                    module_generation: 1,
                    files: good_files.clone(),
                    identity: good_id.clone(),
                },
            )
            .unwrap();
        assert_eq!(hit.module_generation, 1);
        assert!(client.commands().is_empty());

        // 2) Swapped expected identity MUST fail BEFORE cache lookup!
        let err = client
            .check(
                "Calendar",
                source,
                &ExpectedRequest {
                    request_id: "r2".into(),
                    component: "Calendar".into(),
                    module_generation: 1,
                    files: good_files.clone(),
                    identity: ("c2".into(), "p1".into(), "m4ce-event/1".into()),
                },
            )
            .unwrap_err();
        assert_eq!(err.code, "m4.event/identity");

        // 3) Same bytes, different generation MUST NOT return cached gen=1!
        let err = client
            .check(
                "Calendar",
                source,
                &ExpectedRequest {
                    request_id: "r3".into(),
                    component: "Calendar".into(),
                    module_generation: 2,
                    files: vec![(FILE_NAME.to_string(), 1, 2, source.len())],
                    identity: good_id.clone(),
                },
            )
            .unwrap_err();
        // Tried to spawn fake `tool` instead of hitting gen=1 cache.
        assert_eq!(err.code, "m4.event/transport");

        // 4) Mutating on-disk identity file invalidates even a previously cached hit!
        std::fs::write(
            &identity_path,
            r#"{"identity":{"compiler":"c-changed","package":"p1","checker":"m4ce-event/1"}}"#,
        )
        .unwrap();
        let err = client
            .check(
                "Calendar",
                source,
                &ExpectedRequest {
                    request_id: "r4".into(),
                    component: "Calendar".into(),
                    module_generation: 1,
                    files: good_files,
                    identity: good_id,
                },
            )
            .unwrap_err();
        assert_eq!(err.code, "m4.event/identity");
    }
}
