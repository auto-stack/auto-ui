//! PLAN-290：AGE 会话的 AACE 受检事件来源（M4CE/1 命令协议客户端）。
//!
//! 只按语言仓 `docs/guides/m4-checked-events.md` 的命令与输入/输出文件消费
//! 生产方 `m4-checked-events`：写一份请求文件、以独立进程运行一次 `check`、
//! 读 stdout 的一帧 JSON 响应。不从消息文本猜位置，不复制语言仓测试模块，
//! 也不自定义协议。执行仍由会话原有的 ACE AV 调度承担。
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::{CheckedComponent, CheckedEventSource, CheckedMessage, CheckedScope, CheckedSlot};

pub const PROTOCOL: &str = "M4CE/1";
pub const CHECKER: &str = "m4ce-event/1";

/// 生产方身份：`compile.manifest` 首行（源码闭包指纹）与次行（可执行件摘要）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedIdentity {
    pub compiler: String,
    pub package: String,
}

/// 会话显式选择的受检事件来源。
pub struct M4CheckedEvents {
    tool: PathBuf,
    gen1: PathBuf,
    state_root: PathBuf,
    identity: CheckedIdentity,
    /// 单次 `check` 的生产方时限（毫秒），交给工具的 `--timeout-ms`。
    timeout_ms: u64,
    /// 本来源服务过的会话私有状态目录（按会话 PID，来源离开时清理）。
    session_dirs: Vec<PathBuf>,
}

fn mismatch(what: &str) -> Vec<String> {
    vec![format!("source.session.checked-response-mismatch: {what}")]
}

fn text_of(value: &Value, key: &str) -> Result<String, Vec<String>> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| mismatch(key))
}

fn range_of(value: &Value) -> Result<(usize, usize), Vec<String>> {
    let range = value
        .get("range")
        .and_then(Value::as_array)
        .filter(|r| r.len() == 2)
        .ok_or_else(|| mismatch("range"))?;
    let start = usize::try_from(range[0].as_i64().ok_or_else(|| mismatch("range start"))?)
        .map_err(|_| mismatch("range start"))?;
    let end = usize::try_from(range[1].as_i64().ok_or_else(|| mismatch("range end"))?)
        .map_err(|_| mismatch("range end"))?;
    Ok((start, end))
}

impl CheckedIdentity {
    /// 读 `prepare --out` 的身份文件；检查版本必须是 `m4ce-event/1`。
    pub fn read_file(identity_file: impl AsRef<Path>) -> Result<Self, String> {
        let text = std::fs::read_to_string(identity_file.as_ref())
            .map_err(|e| format!("checked-identity-unreadable: {e}"))?;
        let doc: Value =
            serde_json::from_str(&text).map_err(|e| format!("checked-identity-malformed: {e}"))?;
        let identity = doc.get("identity").cloned().unwrap_or(doc);
        let field = |name: &str| -> Result<String, String> {
            identity
                .get(name)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| format!("checked-identity-malformed: no `{name}`"))
        };
        if field("checker")? != CHECKER {
            return Err("checked-identity-mismatch: checker is not m4ce-event/1".into());
        }
        Ok(Self {
            compiler: field("compiler")?,
            package: field("package")?,
        })
    }
}

impl M4CheckedEvents {
    /// `tool` 是 `m4-checked-events` 可执行件，`gen1` 是已制备的 Gen1 目录
    /// （绝对路径），`state_root` 是调用方给的私有目录。
    pub fn new(
        tool: impl Into<PathBuf>,
        gen1: impl Into<PathBuf>,
        state_root: impl Into<PathBuf>,
        identity: CheckedIdentity,
    ) -> Self {
        Self {
            tool: tool.into(),
            gen1: gen1.into(),
            state_root: state_root.into(),
            identity,
            timeout_ms: 10_000,
            session_dirs: Vec::new(),
        }
    }

    /// 取 `prepare --out` 写出的身份文件（`{"identity": {...}}`）。
    pub fn from_identity_file(
        tool: impl Into<PathBuf>,
        gen1: impl Into<PathBuf>,
        state_root: impl Into<PathBuf>,
        identity_file: impl AsRef<Path>,
    ) -> Result<Self, String> {
        Ok(Self::new(
            tool,
            gen1,
            state_root,
            CheckedIdentity::read_file(identity_file)?,
        ))
    }

    /// 本来源绑定的生成包身份。
    pub fn identity(&self) -> &CheckedIdentity {
        &self.identity
    }

    /// 单次检查的生产方时限（默认 10 秒）。
    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    /// 把一帧非 `ok` 响应转成可定位的拒绝；定位不到时显式 `unlocated`。
    fn refuse(status: &str, response: &Value, fallback: &str) -> Vec<String> {
        let diagnostic = response.get("diagnostic");
        let located = diagnostic
            .and_then(|d| d.get("located"))
            .and_then(Value::as_bool)
            == Some(true);
        let place = if located {
            let range = diagnostic
                .and_then(|d| d.get("range"))
                .and_then(Value::as_array);
            format!(
                " @{}[{}..{}]",
                diagnostic
                    .and_then(|d| d.get("module"))
                    .and_then(Value::as_str)
                    .unwrap_or("?"),
                range
                    .and_then(|r| r.first())
                    .and_then(Value::as_i64)
                    .unwrap_or(-1),
                range
                    .and_then(|r| r.get(1))
                    .and_then(Value::as_i64)
                    .unwrap_or(-1),
            )
        } else {
            " (unlocated)".to_owned()
        };
        vec![format!(
            "source.session.checked-{status}: {} {}{}: {}",
            response
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("unknown"),
            response
                .get("stage")
                .and_then(Value::as_str)
                .unwrap_or("unknown"),
            place,
            response
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or(fallback),
        )]
    }

    /// 对一个组件运行一次 `check`，并确认响应属于本次请求。
    fn check_one(
        &self,
        session_dir: &Path,
        scope: &CheckedScope,
        modules: &[(String, String)],
        entry: &str,
        component_count: usize,
        node: usize,
        component: &str,
    ) -> Result<CheckedComponent, Vec<String>> {
        let generation = i64::try_from(scope.generation).map_err(|_| {
            vec!["source.session.checked-request: generation outside i64".to_owned()]
        })?;
        let instance = format!("s{}-n{}", scope.pid, node);
        let request_id = format!("s{}-g{}-n{}", scope.pid, generation, node);
        let files: Vec<Value> = modules
            .iter()
            .map(|(id, source)| {
                json!({
                    "name": format!("{id}.at"),
                    "version": generation,
                    "epoch": generation,
                    "content": source,
                })
            })
            .collect();
        let request = json!({
            "protocol": PROTOCOL,
            "request_id": request_id,
            "package": "app",
            "entry": entry,
            "component": component,
            "instance": instance,
            "module_generation": generation,
            "files": files,
            "expected": {
                "compiler": self.identity.compiler,
                "package": self.identity.package,
                "checker": CHECKER,
            },
        });
        std::fs::create_dir_all(session_dir).map_err(|e| {
            vec![format!(
                "source.session.checked-state: {}: {e}",
                session_dir.display()
            )]
        })?;
        let request_path = session_dir.join(format!("request-{request_id}.json"));
        std::fs::write(&request_path, request.to_string()).map_err(|e| {
            vec![format!(
                "source.session.checked-state: {}: {e}",
                request_path.display()
            )]
        })?;
        let output = Command::new(&self.tool)
            .arg("check")
            .arg("--gen1")
            .arg(&self.gen1)
            .arg("--request")
            .arg(&request_path)
            .arg("--state")
            .arg(session_dir)
            .arg("--timeout-ms")
            .arg(self.timeout_ms.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| {
                vec![format!(
                    "source.session.checked-producer-missing: {}: {e}",
                    self.tool.display()
                )]
            })?;
        let _ = std::fs::remove_file(&request_path);
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let response: Value = serde_json::from_slice(&output.stdout).map_err(|e| {
            vec![format!(
                "source.session.checked-producer-failed: response is not JSON ({e}); exit={:?}; stderr={stderr}",
                output.status.code()
            )]
        })?;
        match response.get("status").and_then(Value::as_str) {
            Some("ok") => {}
            Some("rejected") => return Err(Self::refuse("rejected", &response, "request refused")),
            Some("failed") => return Err(Self::refuse("failed", &response, "producer failed")),
            Some("stale") => return Err(Self::refuse("stale", &response, "stale result")),
            status => {
                return Err(vec![format!(
                "source.session.checked-producer-failed: status {:?}; exit={:?}; stderr={stderr}",
                status,
                output.status.code()
            )])
            }
        }
        // 响应必须回显本次请求：旧响应或别的请求的结果不得当作当前结果。
        let str_field = |path: &[&str]| -> Option<String> {
            let mut cursor = &response;
            for key in path {
                cursor = cursor.get(key)?;
            }
            cursor.as_str().map(str::to_owned)
        };
        let identity_matches = [
            ("compiler", self.identity.compiler.as_str()),
            ("package", self.identity.package.as_str()),
            ("checker", CHECKER),
        ]
        .iter()
        .all(|(key, want)| str_field(&["identity", key]).as_deref() == Some(*want));
        let files_match = response
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(|rows| {
                rows.len() == modules.len()
                    && rows.iter().zip(modules).all(|(row, (id, source))| {
                        row.get("name").and_then(Value::as_str) == Some(format!("{id}.at").as_str())
                            && row.get("epoch").and_then(Value::as_i64) == Some(generation)
                            && row.get("bytes").and_then(Value::as_i64) == Some(source.len() as i64)
                    })
            });
        let snapshot = str_field(&["snapshot"]).is_some_and(|s| !s.is_empty());
        if str_field(&["protocol"]).as_deref() != Some(PROTOCOL)
            || str_field(&["request_id"]).as_deref() != Some(request_id.as_str())
            || str_field(&["component"]).as_deref() != Some(component)
            || str_field(&["instance"]).as_deref() != Some(instance.as_str())
            || str_field(&["entry"]).as_deref() != Some(entry)
            || response.get("module_generation").and_then(Value::as_i64) != Some(generation)
            || !snapshot
            || !identity_matches
            || !files_match
        {
            return Err(mismatch("the result does not belong to this request"));
        }
        let result = response
            .get("result")
            .ok_or_else(|| mismatch("no result"))?;
        if result.get("component").and_then(Value::as_str) != Some(component)
            || result
                .get("node_count")
                .and_then(Value::as_i64)
                .and_then(|n| usize::try_from(n).ok())
                != Some(component_count)
        {
            return Err(mismatch("component differs from the request"));
        }
        let messages = result
            .get("messages")
            .and_then(Value::as_array)
            .ok_or_else(|| mismatch("no messages"))?
            .iter()
            .map(|m| {
                let slots = m
                    .get("slots")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(|s| {
                        Ok(CheckedSlot {
                            type_name: text_of(s, "type")?,
                            module: text_of(s, "module")?,
                            range: range_of(s)?,
                        })
                    })
                    .collect::<Result<Vec<_>, Vec<String>>>()?;
                Ok(CheckedMessage {
                    name: text_of(m, "name")?,
                    module: text_of(m, "module")?,
                    range: range_of(m)?,
                    slots,
                })
            })
            .collect::<Result<Vec<_>, Vec<String>>>()?;
        let handlers = result
            .get("handlers")
            .and_then(Value::as_array)
            .ok_or_else(|| mismatch("no handlers"))?
            .iter()
            .filter_map(|h| h.get("msg").and_then(Value::as_str).map(str::to_owned))
            .collect();
        Ok(CheckedComponent {
            name: component.to_owned(),
            messages,
            handlers,
        })
    }
}

impl CheckedEventSource for M4CheckedEvents {
    fn check(
        &mut self,
        scope: &CheckedScope,
        modules: &[(String, String)],
        entry: &str,
        components: &[String],
    ) -> Result<Vec<CheckedComponent>, Vec<String>> {
        let producer_missing =
            |what: String| vec![format!("source.session.checked-producer-missing: {what}")];
        if !self.gen1.is_absolute() {
            return Err(producer_missing(
                "--gen1 must be an absolute directory".into(),
            ));
        }
        if !self.tool.is_file() {
            return Err(producer_missing(self.tool.display().to_string()));
        }
        if !self.gen1.join("compile.manifest").is_file() {
            return Err(producer_missing(format!(
                "{} has no compile.manifest",
                self.gen1.display()
            )));
        }
        if modules.is_empty() || components.is_empty() {
            return Err(vec![
                "source.session.checked-request: nothing to check".to_owned()
            ]);
        }
        let session_dir = self.state_root.join(format!("s{}", scope.pid));
        if !self.session_dirs.contains(&session_dir) {
            self.session_dirs.push(session_dir.clone());
        }
        // 先全部取回，再整体返回：任一组件拒绝都不交出部分结果。
        components
            .iter()
            .enumerate()
            .map(|(node, component)| {
                self.check_one(
                    &session_dir,
                    scope,
                    modules,
                    entry,
                    components.len(),
                    node,
                    component,
                )
            })
            .collect()
    }
}

impl Drop for M4CheckedEvents {
    fn drop(&mut self) {
        for dir in &self.session_dirs {
            if dir.is_dir() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
}
