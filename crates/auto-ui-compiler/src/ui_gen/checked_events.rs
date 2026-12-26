//! PLAN-291 (M4): AACE-checked component event arguments.
//!
//! The native Rust generator consumes the checked-event facts of the AACE
//! producer (protocol `M4CE/1`, see auto-lang `docs/guides/m4-checked-events.md`)
//! instead of re-interpreting the argument strings that the parser minted.
//! Binding, member/index steps, branches, payload types and source errors all
//! come from the producer; this module only binds a UI event to the producer's
//! send by author-source range and renders the bound facts into Rust with the
//! UI-side representation rules (ownership, model-field access, loop-variable
//! deref).
//!
//! Nothing here runs the producer. `CheckedEventSource` is implemented by the
//! host (auto-ui-tools `m4_checked_events`); the default product path never
//! sets one and keeps the legacy string path.

use std::rc::Rc;

/// Author-source identity of one `.Msg(args)` send, as half-open byte ranges
/// into the widget's source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSourceSpan {
    /// Start of the send (the leading `.` of `.Msg(`).
    pub start: usize,
    /// One past the closing `)`.
    pub end: usize,
    /// One trimmed range per argument, in source order.
    pub args: Vec<(usize, usize)>,
}

impl EventSourceSpan {
    /// The send text.
    pub fn slice<'a>(&self, source: &'a str) -> &'a str {
        &source[self.start..self.end]
    }
}

/// Split a send located by its closing paren.
///
/// `close` is the byte offset of the `)` that ends the send. The matching `(`
/// is found by scanning backwards with paren depth and confirmed by a
/// string-aware forward scan that must land back on `close`; a candidate that
/// fails confirmation is skipped, so an unbalanced paren inside a string
/// literal cannot derail the split. Returns `None` when the text before the
/// paren is not `.<ident>` (the UI event-send form).
pub fn split_send_at_close(source: &str, close: usize) -> Option<EventSourceSpan> {
    let bytes = source.as_bytes();
    if bytes.get(close) != Some(&b')') || !source.is_char_boundary(close) {
        return None;
    }
    let mut depth: i64 = 1;
    let mut open = None;
    let mut i = close;
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b')' => depth += 1,
            b'(' => {
                depth -= 1;
                if depth == 0 {
                    if forward_close(source, i) == Some(close) {
                        open = Some(i);
                        break;
                    }
                    depth = 1;
                }
            }
            _ => {}
        }
    }
    let open = open?;
    let name_end = open;
    let mut name_start = name_end;
    while name_start > 0 && is_ident_byte(bytes[name_start - 1]) {
        name_start -= 1;
    }
    if name_start == name_end {
        return None;
    }
    if bytes.get(name_start.wrapping_sub(1)) != Some(&b'.') {
        return None;
    }
    let args = split_top_level(source, open + 1, close)?;
    Some(EventSourceSpan {
        start: name_start - 1,
        end: close + 1,
        args,
    })
}

/// Split a send located by its first byte (the leading `.` of `.Msg(`).
pub fn split_send_at_start(source: &str, start: usize) -> Option<EventSourceSpan> {
    let bytes = source.as_bytes();
    if bytes.get(start) != Some(&b'.') || !source.is_char_boundary(start) {
        return None;
    }
    let mut i = start + 1;
    while i < bytes.len() && is_ident_byte(bytes[i]) {
        i += 1;
    }
    if i == start + 1 || bytes.get(i) != Some(&b'(') {
        return None;
    }
    let close = forward_close(source, i)?;
    let args = split_top_level(source, i + 1, close)?;
    Some(EventSourceSpan {
        start,
        end: close + 1,
        args,
    })
}

/// String-aware scan from an opening paren to its matching close.
fn forward_close(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth: i64 = 0;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        break;
                    }
                    i += 1;
                }
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return if bytes[i] == b')' { Some(i) } else { None };
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Trimmed argument ranges between `from` (after `(`) and `close` (the `)`).
fn split_top_level(source: &str, from: usize, close: usize) -> Option<Vec<(usize, usize)>> {
    let bytes = source.as_bytes();
    let mut args = Vec::new();
    let mut depth: i64 = 0;
    let mut arg_start = from;
    let mut i = from;
    while i < close {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < close {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        break;
                    }
                    i += 1;
                }
                if i >= close {
                    return None;
                }
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                args.push(trimmed(source, arg_start, i)?);
                arg_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    args.push(trimmed(source, arg_start, close)?);
    Some(args)
}

fn trimmed(source: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut s = start;
    let mut e = end;
    while s < e && bytes[s].is_ascii_whitespace() {
        s += 1;
    }
    while e > s && bytes[e - 1].is_ascii_whitespace() {
        e -= 1;
    }
    if s == e || !source.is_char_boundary(s) || !source.is_char_boundary(e) {
        return None;
    }
    Some((s, e))
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// One bound name inside an argument (use site to declaration).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedBinding {
    pub name: String,
    /// Author range of the name at its use site.
    pub range: (usize, usize),
    /// Declaration kind reported by the producer (`global-var`, `local-let`,
    /// `field`, ...).
    pub target_kind: String,
    /// Producer type of the bound name.
    pub ty: String,
    /// A local that shadows a model field of the same name.
    pub shadowed: bool,
}

/// One argument of a checked send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedArg {
    /// `expression`, `conditional` or `placeholder`.
    pub kind: String,
    /// Producer module identity for this argument, when reported.
    pub module: Option<String>,
    /// Author range of the argument text.
    pub range: (usize, usize),
    /// Producer type the send carries for this position.
    pub ty: String,
    /// The argument text.
    pub slice: String,
    pub bindings: Vec<CheckedBinding>,
    /// Member and index steps after the bound name, in author order
    /// (`(author range of the step, step)`).
    pub steps: Vec<(usize, CheckedStep)>,
    /// `(which, author range, text, type)` with `which` in
    /// `condition` / `then` / `else`.
    pub branches: Vec<(String, (usize, usize), String, String)>,
    /// `$event`: `(name, type)` of the event value.
    pub placeholder: Option<(String, String)>,
}

/// A member or index step of a bound path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckedStep {
    /// `(field, receiver, type)`.
    Field(String, String, String),
    /// `(index text, type)`.
    Index(String, String),
}

/// One checked send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedSend {
    /// `event-call`, `child-event`, `input-event`, `direct-message`,
    /// `closure-call`.
    pub kind: String,
    pub msg: String,
    /// Producer module identity for this send, when reported.
    pub module: Option<String>,
    /// Author range of the whole send.
    pub range: (usize, usize),
    pub slice: String,
    pub args: Vec<CheckedArg>,
}

/// A successful, identity-bound `M4CE/1` result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedReport {
    pub component: String,
    pub module_generation: i64,
    pub package: Option<String>,
    pub entry: Option<String>,
    pub expected_module: Option<String>,
    pub sends: Vec<CheckedSend>,
}

/// What the host asked for; the response must echo all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedRequest {
    pub request_id: String,
    pub component: String,
    pub module_generation: i64,
    /// `(name, version, epoch, byte length)` of every file, in request order.
    pub files: Vec<(String, i64, i64, usize)>,
    /// `(compiler, package, checker)`.
    pub identity: (String, String, String),
}

/// A refused or unusable checked result. `range` is an author byte range of
/// the widget source when the producer located the problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedEventError {
    /// Stable code: the producer's `code`, or a `m4.event/...` host code.
    pub code: String,
    /// Producer stage (`bind`, `typecheck`, `domain`) or the failing host stage.
    pub stage: String,
    pub message: String,
    pub range: Option<(usize, usize)>,
}

impl CheckedEventError {
    fn host(stage: &str, message: impl Into<String>) -> Self {
        Self {
            code: format!("m4.event/{stage}"),
            stage: stage.to_string(),
            message: message.into(),
            range: None,
        }
    }

    /// Diagnostic text carrying the code and, when located, the author range.
    pub fn render(&self) -> String {
        match self.range {
            Some((s, e)) => format!(
                "checked event refused [{}/{}] at bytes {}..{}: {}",
                self.stage, self.code, s, e, self.message
            ),
            None => format!(
                "checked event refused [{}/{}]: {}",
                self.stage, self.code, self.message
            ),
        }
    }
}

/// Producer of checked event facts for one component source.
pub trait CheckedEventSource {
    /// Check `source` (the widget's whole author text) and return the
    /// identity-bound result.
    fn check(
        &self,
        component: &str,
        source: &str,
        expected: &ExpectedRequest,
    ) -> Result<CheckedReport, CheckedEventError>;
}

impl CheckedReport {
    /// Bind a `M4CE/1` response to the request that produced it.
    ///
    /// Accepts only `status=ok` with every echoed identity equal to
    /// `expected`. A `rejected` response carries the producer diagnostic
    /// through; `failed` and `stale` are reported as such. A response for
    /// another request, component, generation, file set or producer identity
    /// is never used.
    pub fn from_response(
        response: &serde_json::Value,
        expected: &ExpectedRequest,
    ) -> Result<Self, CheckedEventError> {
        Self::from_response_for_package(response, expected, None, None)
    }

    /// Bind a `M4CE/1` response to the request that produced it, also verifying
    /// package/entry identity, non-overlapping ordered author spans, and
    /// single-file module consistency (rejecting cross-file spans).
    pub fn from_response_for_package(
        response: &serde_json::Value,
        expected: &ExpectedRequest,
        expected_package: Option<&str>,
        expected_entry: Option<&str>,
    ) -> Result<Self, CheckedEventError> {
        let status = str_field(response, "status")?;
        let stage = str_field(response, "stage")?;
        let message = str_field(response, "message")?;
        if status != "ok" {
            let diagnostic = response.get("diagnostic");
            let range = diagnostic
                .and_then(|d| d.get("range"))
                .and_then(|r| r.as_array())
                .and_then(|r| {
                    let s = r.first()?.as_i64()?;
                    let e = r.get(1)?.as_i64()?;
                    if s < 0 || e < s {
                        return None;
                    }
                    Some((s as usize, e as usize))
                });
            return Err(CheckedEventError {
                code: str_field(response, "code").unwrap_or_else(|_| "m4.event/status".into()),
                stage,
                message,
                range,
            });
        }
        let mismatch = |what: &str| -> CheckedEventError {
            CheckedEventError::host(
                "identity",
                format!("response {what} does not match the current request"),
            )
        };
        if str_field(response, "request_id")? != expected.request_id {
            return Err(mismatch("request_id"));
        }
        if str_field(response, "component")? != expected.component {
            return Err(mismatch("component"));
        }
        if int_field(response, "module_generation")? != expected.module_generation {
            return Err(mismatch("module_generation"));
        }
        let resp_package = opt_str_field(response, "package");
        if let Some(pkg) = expected_package {
            if resp_package.as_deref() != Some(pkg) {
                return Err(mismatch("package"));
            }
        }
        let resp_entry = opt_str_field(response, "entry");
        if let Some(entry) = expected_entry {
            let want_stem = entry.strip_suffix(".at").unwrap_or(entry);
            let got_stem = resp_entry
                .as_deref()
                .map(|e| e.strip_suffix(".at").unwrap_or(e));
            if got_stem != Some(want_stem) {
                return Err(mismatch("entry"));
            }
        }
        let expected_module = match (&resp_package, &resp_entry) {
            (Some(pkg), Some(entry)) => {
                let stem = entry.strip_suffix(".at").unwrap_or(entry);
                if let Some((owner, module)) = stem.split_once('/') {
                    Some(format!("{owner}.{module}"))
                } else {
                    Some(format!("{pkg}.{stem}"))
                }
            }
            _ => None,
        };
        let files = response
            .get("files")
            .and_then(|f| f.as_array())
            .ok_or_else(|| CheckedEventError::host("transport", "response has no file list"))?;
        let got: Vec<(String, i64, i64, usize)> = files
            .iter()
            .map(
                |f| -> Result<(String, i64, i64, usize), CheckedEventError> {
                    let bytes = usize::try_from(int_field(f, "bytes")?)
                        .map_err(|_| CheckedEventError::host("transport", "negative byte count"))?;
                    Ok((
                        str_field(f, "name")?,
                        int_field(f, "version")?,
                        int_field(f, "epoch")?,
                        bytes,
                    ))
                },
            )
            .collect::<Result<Vec<_>, CheckedEventError>>()?;
        if got != expected.files {
            return Err(mismatch("files"));
        }
        let identity = response
            .get("identity")
            .ok_or_else(|| mismatch("identity"))?;
        let got_identity = (
            str_field(identity, "compiler")?,
            str_field(identity, "package")?,
            str_field(identity, "checker")?,
        );
        if got_identity != expected.identity {
            return Err(mismatch("identity"));
        }
        let result = response
            .get("result")
            .ok_or_else(|| CheckedEventError::host("transport", "ok response has no result"))?;
        let check_module = |actual: Option<&str>,
                            want: Option<&str>,
                            range: (usize, usize),
                            what: &str|
         -> Result<(), CheckedEventError> {
            if let (Some(a), Some(w)) = (actual, want) {
                if a != w {
                    return Err(CheckedEventError {
                        code: "m4.event/cross-file-span".into(),
                        stage: "bind".into(),
                        message: format!(
                            "{what} belongs to module `{a}`, expected widget module `{w}`"
                        ),
                        range: Some(range),
                    });
                }
            }
            Ok(())
        };
        let sends = result
            .get("sends")
            .and_then(|s| s.as_array())
            .ok_or_else(|| CheckedEventError::host("transport", "result has no sends"))?
            .iter()
            .map(|s| {
                let send_range = range_field(s)?;
                if send_range.0 >= send_range.1 {
                    return Err(CheckedEventError {
                        code: "m4.event/invalid-span".into(),
                        stage: "bind".into(),
                        message: format!(
                            "empty send span {}..{} is not a valid half-open author range",
                            send_range.0, send_range.1
                        ),
                        range: Some(send_range),
                    });
                }
                let send_module = opt_str_field(s, "module");
                check_module(
                    send_module.as_deref(),
                    expected_module.as_deref(),
                    send_range,
                    "send",
                )?;
                let effective_mod = send_module.as_deref().or(expected_module.as_deref());
                let args = s
                    .get("args")
                    .and_then(|a| a.as_array())
                    .ok_or_else(|| CheckedEventError::host("transport", "send has no args"))?
                    .iter()
                    .map(|a| {
                        let arg_range = range_field(a)?;
                        if arg_range.0 >= arg_range.1
                            || arg_range.0 < send_range.0
                            || arg_range.1 > send_range.1
                        {
                            return Err(CheckedEventError {
                                code: "m4.event/invalid-span".into(),
                                stage: "bind".into(),
                                message: format!(
                                    "argument span {}..{} is outside send span {}..{}",
                                    arg_range.0, arg_range.1, send_range.0, send_range.1
                                ),
                                range: Some(arg_range),
                            });
                        }
                        let arg_module = opt_str_field(a, "module");
                        check_module(arg_module.as_deref(), effective_mod, arg_range, "argument")?;
                        let bindings = a
                            .get("bindings")
                            .and_then(|b| b.as_array())
                            .ok_or_else(|| {
                                CheckedEventError::host("transport", "arg has no bindings")
                            })?
                            .iter()
                            .map(|b| {
                                let b_range = range_field(b)?;
                                check_module(
                                    opt_str_field(b, "module").as_deref(),
                                    effective_mod,
                                    b_range,
                                    "binding",
                                )?;
                                Ok(CheckedBinding {
                                    name: str_field(b, "name")?,
                                    range: b_range,
                                    target_kind: str_field(b, "target_kind")?,
                                    ty: str_field(b, "type")?,
                                    shadowed: b
                                        .get("shadowed")
                                        .and_then(|x| x.as_bool())
                                        .ok_or_else(|| {
                                            CheckedEventError::host(
                                                "transport",
                                                "binding lacks `shadowed`",
                                            )
                                        })?,
                                })
                            })
                            .collect::<Result<Vec<_>, CheckedEventError>>()?;
                        let mut steps: Vec<(usize, CheckedStep)> = list_field(a, "fields")?
                            .map(|e| {
                                let f_range = range_field(e)?;
                                check_module(
                                    opt_str_field(e, "module").as_deref(),
                                    effective_mod,
                                    f_range,
                                    "field step",
                                )?;
                                Ok((
                                    f_range.0,
                                    CheckedStep::Field(
                                        str_field(e, "name")?,
                                        str_field(e, "receiver")?,
                                        str_field(e, "type")?,
                                    ),
                                ))
                            })
                            .collect::<Result<Vec<_>, CheckedEventError>>()?;
                        steps.extend(
                            list_field(a, "indices")?
                                .map(|e| {
                                    let i_range = range_field(e)?;
                                    check_module(
                                        opt_str_field(e, "module").as_deref(),
                                        effective_mod,
                                        i_range,
                                        "index step",
                                    )?;
                                    Ok((
                                        i_range.0,
                                        CheckedStep::Index(
                                            str_field(e, "slice")?,
                                            str_field(e, "type")?,
                                        ),
                                    ))
                                })
                                .collect::<Result<Vec<_>, CheckedEventError>>()?,
                        );
                        steps.sort_by_key(|(start, _)| *start);
                        let branches = a
                            .get("branches")
                            .and_then(|b| b.as_array())
                            .ok_or_else(|| {
                                CheckedEventError::host("transport", "arg has no branches")
                            })?
                            .iter()
                            .map(|b| {
                                let br_range = range_field(b)?;
                                check_module(
                                    opt_str_field(b, "module").as_deref(),
                                    effective_mod,
                                    br_range,
                                    "branch",
                                )?;
                                Ok((
                                    str_field(b, "which")?,
                                    br_range,
                                    str_field(b, "slice")?,
                                    str_field(b, "type")?,
                                ))
                            })
                            .collect::<Result<Vec<_>, CheckedEventError>>()?;
                        let placeholder = match a.get("placeholder") {
                            Some(p) if !p.is_null() => {
                                if let Some(p_mod) = opt_str_field(p, "module") {
                                    check_module(
                                        Some(p_mod.as_str()),
                                        effective_mod,
                                        arg_range,
                                        "placeholder",
                                    )?;
                                }
                                Some((str_field(p, "name")?, str_field(p, "type")?))
                            }
                            _ => None,
                        };
                        Ok(CheckedArg {
                            kind: str_field(a, "kind")?,
                            module: arg_module,
                            range: arg_range,
                            ty: str_field(a, "type")?,
                            slice: str_field(a, "slice")?,
                            bindings,
                            steps,
                            branches,
                            placeholder,
                        })
                    })
                    .collect::<Result<Vec<_>, CheckedEventError>>()?;
                validate_ordered_arg_spans(&args)?;
                Ok(CheckedSend {
                    kind: str_field(s, "kind")?,
                    msg: str_field(s, "msg")?,
                    module: send_module,
                    range: send_range,
                    slice: str_field(s, "slice")?,
                    args,
                })
            })
            .collect::<Result<Vec<_>, CheckedEventError>>()?;
        validate_non_overlapping_sends(&sends)?;
        let result_component = str_field(result, "component")?;
        if result_component != expected.component {
            return Err(mismatch("component"));
        }
        Ok(Self {
            component: result_component,
            module_generation: int_field(response, "module_generation")?,
            package: resp_package,
            entry: resp_entry,
            expected_module,
            sends,
        })
    }

    /// The checked send whose author range is exactly `span`, after proving
    /// that the producer's text is the UI's text and spans are disjoint and
    /// single-file.
    pub fn bind(
        &self,
        span: &EventSourceSpan,
        source: &str,
    ) -> Result<&CheckedSend, CheckedEventError> {
        if span.start >= span.end {
            return Err(CheckedEventError::host(
                "source",
                "event range is empty or inverted",
            ));
        }
        let text = source.get(span.start..span.end).ok_or_else(|| {
            CheckedEventError::host("source", "event range is not on the widget source")
        })?;
        validate_non_overlapping_sends(&self.sends)?;
        let refuse = |what: &str| CheckedEventError {
            code: "m4.event/source-identity".into(),
            stage: "bind".into(),
            message: format!(
                "no checked send at bytes {}..{} ({what})",
                span.start, span.end
            ),
            range: Some((span.start, span.end)),
        };
        let candidates: Vec<&CheckedSend> = self
            .sends
            .iter()
            .filter(|s| s.range == (span.start, span.end))
            .collect();
        let [send] = candidates.as_slice() else {
            return Err(refuse(if candidates.is_empty() {
                "the producer did not check this send"
            } else {
                "ambiguous send range"
            }));
        };
        if let (Some(exp), Some(actual)) = (&self.expected_module, &send.module) {
            if exp != actual {
                return Err(CheckedEventError {
                    code: "m4.event/cross-file-span".into(),
                    stage: "bind".into(),
                    message: format!("send belongs to module `{actual}`, expected `{exp}`"),
                    range: Some(send.range),
                });
            }
        }
        if send.slice != text {
            return Err(refuse("producer text differs from the widget source"));
        }
        validate_ordered_arg_spans(&send.args)?;
        if send.args.len() != span.args.len() {
            return Err(refuse("argument count differs from the parsed event"));
        }
        for (arg, (s, e)) in send.args.iter().zip(span.args.iter()) {
            let arg_text = source.get(*s..*e).ok_or_else(|| {
                CheckedEventError::host("source", "argument range is not on the widget source")
            })?;
            if arg.range != (*s, *e) || arg.slice != arg_text {
                return Err(refuse(
                    "an argument's range or text differs from the producer result",
                ));
            }
        }
        Ok(send)
    }
}

/// State of one checked generation.
pub struct CheckedSession {
    pub source: Rc<str>,
    pub report: CheckedReport,
    /// Sends that could not be emitted from the checked result.
    pub errors: std::cell::RefCell<Vec<CheckedEventError>>,
    /// Name of a test-only evaluation probe (see `CheckedEventInput::eval_probe`).
    pub probe: Option<String>,
    /// Sends emitted from the checked result, in emission order.
    pub receipts: std::cell::RefCell<Vec<crate::ui_gen::rust::CheckedSendReceipt>>,
}

fn opt_str_field(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn validate_non_overlapping_sends(sends: &[CheckedSend]) -> Result<(), CheckedEventError> {
    let mut ranges: Vec<(usize, usize)> = sends.iter().map(|s| s.range).collect();
    ranges.sort_unstable();
    for pair in ranges.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.1 > b.0 {
            return Err(CheckedEventError {
                code: "m4.event/overlapping-span".into(),
                stage: "bind".into(),
                message: format!(
                    "checked send spans {}..{} and {}..{} overlap",
                    a.0, a.1, b.0, b.1
                ),
                range: Some(b),
            });
        }
    }
    Ok(())
}

fn validate_ordered_arg_spans(args: &[CheckedArg]) -> Result<(), CheckedEventError> {
    let mut prev: Option<(usize, usize)> = None;
    for arg in args {
        if arg.range.0 >= arg.range.1 {
            return Err(CheckedEventError {
                code: "m4.event/invalid-span".into(),
                stage: "bind".into(),
                message: format!(
                    "empty argument span {}..{} is not a valid half-open author range",
                    arg.range.0, arg.range.1
                ),
                range: Some(arg.range),
            });
        }
        if let Some((ps, pe)) = prev {
            if arg.range.0 < ps {
                return Err(CheckedEventError {
                    code: "m4.event/out-of-order-span".into(),
                    stage: "bind".into(),
                    message: format!(
                        "argument span {}..{} precedes earlier argument span {}..{}",
                        arg.range.0, arg.range.1, ps, pe
                    ),
                    range: Some(arg.range),
                });
            }
            if arg.range.0 < pe {
                return Err(CheckedEventError {
                    code: "m4.event/overlapping-span".into(),
                    stage: "bind".into(),
                    message: format!(
                        "argument span {}..{} overlaps earlier argument span {}..{}",
                        arg.range.0, arg.range.1, ps, pe
                    ),
                    range: Some(arg.range),
                });
            }
        }
        prev = Some(arg.range);
    }
    Ok(())
}

fn str_field(v: &serde_json::Value, key: &str) -> Result<String, CheckedEventError> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::to_string)
        .ok_or_else(|| CheckedEventError::host("transport", format!("response lacks `{key}`")))
}

fn int_field(v: &serde_json::Value, key: &str) -> Result<i64, CheckedEventError> {
    v.get(key)
        .and_then(|x| x.as_i64())
        .ok_or_else(|| CheckedEventError::host("transport", format!("response lacks `{key}`")))
}

fn range_field(v: &serde_json::Value) -> Result<(usize, usize), CheckedEventError> {
    let r = v
        .get("range")
        .and_then(|r| r.as_array())
        .ok_or_else(|| CheckedEventError::host("transport", "record lacks `range`"))?;
    let s = r
        .first()
        .and_then(|x| x.as_i64())
        .ok_or_else(|| CheckedEventError::host("transport", "malformed range"))?;
    let e = r
        .get(1)
        .and_then(|x| x.as_i64())
        .ok_or_else(|| CheckedEventError::host("transport", "malformed range"))?;
    if s < 0 || e < s {
        return Err(CheckedEventError::host("transport", "malformed range"));
    }
    Ok((s as usize, e as usize))
}

fn list_field<'a>(
    v: &'a serde_json::Value,
    key: &str,
) -> Result<impl Iterator<Item = &'a serde_json::Value>, CheckedEventError> {
    let items = v.get(key).and_then(|x| x.as_array()).ok_or_else(|| {
        CheckedEventError::host("transport", format!("record list `{key}` missing"))
    })?;
    Ok(items.iter())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_send_from_start_and_close_agree() {
        let src = r#"button (onclick: .SelectDay(if .flag { "yes" } else { "no, }" }, .idx), title: "x") { text "d" }"#;
        let start = src.find(".SelectDay(").unwrap();
        let span = split_send_at_start(src, start).unwrap();
        let end = src[start..].find(")").map(|i| start + i + 1).unwrap();
        assert_eq!(split_send_at_close(src, end - 1), Some(span.clone()));
        assert_eq!(
            span.slice(src),
            r#".SelectDay(if .flag { "yes" } else { "no, }" }, .idx)"#
        );
        let args: Vec<&str> = span.args.iter().map(|(s, e)| &src[*s..*e]).collect();
        assert_eq!(args, vec![r#"if .flag { "yes" } else { "no, }" }"#, ".idx"]);
    }

    #[test]
    fn split_send_rejects_non_send_text() {
        let src = "nav(\"route\") .Inc title: .SelectDay";
        assert_eq!(split_send_at_start(src, 0), None);
        assert_eq!(split_send_at_start(src, 14), None);
        assert_eq!(split_send_at_start(src, 999), None);
    }
}

#[cfg(test)]
mod bind_tests {
    use super::*;
    use serde_json::json;

    fn expected() -> ExpectedRequest {
        ExpectedRequest {
            request_id: "req-1".into(),
            component: "Calendar".into(),
            module_generation: 3,
            files: vec![("main.at".into(), 2, 3, 10)],
            identity: ("c".into(), "p".into(), "m4ce-event/1".into()),
        }
    }

    fn ok_response() -> serde_json::Value {
        json!({
            "status": "ok", "code": "ok", "stage": "check", "message": "m",
            "request_id": "req-1", "component": "Calendar", "module_generation": 3,
            "files": [{"name": "main.at", "version": 2, "epoch": 3, "bytes": 10}],
            "identity": {"compiler": "c", "package": "p", "checker": "m4ce-event/1"},
            "result": {"component": "Calendar", "sends": []}
        })
    }

    #[test]
    fn ok_response_for_the_request_is_accepted() {
        assert!(CheckedReport::from_response(&ok_response(), &expected()).is_ok());
    }

    #[test]
    fn foreign_stale_or_mismatched_responses_are_refused() {
        let cases: Vec<(&str, serde_json::Value)> = vec![
            ("request", json!({"request_id": "req-0"})),
            ("component", json!({"component": "Other"})),
            ("generation", json!({"module_generation": 2})),
            (
                "file version",
                json!({"files": [{"name": "main.at", "version": 1, "epoch": 3, "bytes": 10}]}),
            ),
            (
                "file bytes",
                json!({"files": [{"name": "main.at", "version": 2, "epoch": 3, "bytes": 11}]}),
            ),
            (
                "file name",
                json!({"files": [{"name": "other.at", "version": 2, "epoch": 3, "bytes": 10}]}),
            ),
            (
                "compiler",
                json!({"identity": {"compiler": "x", "package": "p", "checker": "m4ce-event/1"}}),
            ),
            (
                "package",
                json!({"identity": {"compiler": "c", "package": "x", "checker": "m4ce-event/1"}}),
            ),
            (
                "checker",
                json!({"identity": {"compiler": "c", "package": "p", "checker": "m4ce-event/2"}}),
            ),
            ("no result", json!({"result": null})),
            (
                "failed",
                json!({"status": "failed", "code": "truncated", "stage": "transport"}),
            ),
            (
                "stale",
                json!({"status": "stale", "code": "stale-result", "stage": "check"}),
            ),
        ];
        for (what, patch) in cases {
            let mut response = ok_response();
            for (key, value) in patch.as_object().unwrap() {
                response[key.clone()] = value.clone();
            }
            let err = CheckedReport::from_response(&response, &expected())
                .err()
                .unwrap_or_else(|| panic!("a response with a different {what} must be refused"));
            assert!(
                err.code.starts_with("m4.event/") || err.stage != "ok",
                "{what}: {err:?}"
            );
        }
    }

    #[test]
    fn rejection_keeps_the_producer_code_stage_and_range() {
        let mut response = ok_response();
        response["status"] = json!("rejected");
        response["code"] = json!("source.type-mismatch");
        response["stage"] = json!("typecheck");
        response["message"] =
            json!("event payload argument 0 of message SelectDay disagrees with slot 0");
        response["diagnostic"] = json!({"range": [526, 530]});
        let err = CheckedReport::from_response(&response, &expected()).unwrap_err();
        assert_eq!(err.code, "source.type-mismatch");
        assert_eq!(err.stage, "typecheck");
        assert_eq!(err.range, Some((526, 530)));
        assert!(
            err.render().contains("at bytes 526..530"),
            "{}",
            err.render()
        );
    }

    #[test]
    fn bind_requires_the_same_send_and_argument_text() {
        let source = ".SelectDay(if .flag { \"yes\" } else { \"no\" }, .idx)";
        let span = split_send_at_start(source, 0).unwrap();
        let send = json!({
            "kind": "event-call", "msg": "SelectDay",
            "range": [span.start, span.end], "slice": span.slice(source),
            "args": span.args.iter().map(|(s, e)| json!({
                "kind": "expression", "range": [*s, *e], "type": "str", "slice": &source[*s..*e],
                "bindings": [], "fields": [], "indices": [], "branches": [], "placeholder": null
            })).collect::<Vec<_>>()
        });
        let report = |send: serde_json::Value| {
            let mut response = ok_response();
            response["result"]["sends"] = json!([send]);
            CheckedReport::from_response(&response, &expected()).unwrap()
        };
        assert!(report(send.clone()).bind(&span, source).is_ok());
        // Another author range, another text, another argument count.
        let mut other = send.clone();
        other["range"] = json!([1, span.end]);
        assert_eq!(
            report(other).bind(&span, source).unwrap_err().code,
            "m4.event/source-identity"
        );
        let mut other = send.clone();
        other["slice"] = json!(".SelectDay(\"x\", .idx)");
        assert!(report(other).bind(&span, source).is_err());
        let mut other = send.clone();
        other["args"] = json!([]);
        assert!(report(other).bind(&span, source).is_err());
        let mut other = send.clone();
        other["args"][1]["slice"] = json!(".idy");
        assert!(report(other).bind(&span, source).is_err());
    }

    #[test]
    fn overlapping_out_of_order_and_cross_file_spans_are_refused() {
        let source = ".SelectDay(.selected, .idx)";
        let span = split_send_at_start(source, 0).unwrap();
        let make_send = |args: serde_json::Value, module: &str| {
            json!({
                "kind": "event-call", "msg": "SelectDay", "module": module,
                "range": [span.start, span.end], "slice": span.slice(source),
                "args": args
            })
        };
        let a0 = span.args[0];
        let a1 = span.args[1];
        let good_args = json!([
            {
                "kind": "expression", "module": "app.main",
                "range": [a0.0, a0.1], "type": "str", "slice": &source[a0.0..a0.1],
                "bindings": [], "fields": [], "indices": [], "branches": [], "placeholder": null
            },
            {
                "kind": "expression", "module": "app.main",
                "range": [a1.0, a1.1], "type": "int", "slice": &source[a1.0..a1.1],
                "bindings": [], "fields": [], "indices": [], "branches": [], "placeholder": null
            }
        ]);

        // 1) Cross-file send module rejected.
        let mut resp = ok_response();
        resp["package"] = json!("app");
        resp["entry"] = json!("main");
        resp["result"]["sends"] = json!([make_send(good_args.clone(), "app.other")]);
        let err =
            CheckedReport::from_response_for_package(&resp, &expected(), Some("app"), Some("main"))
                .unwrap_err();
        assert_eq!(err.code, "m4.event/cross-file-span");

        // 2) Cross-file argument module rejected.
        let mut cross_arg = good_args.clone();
        cross_arg[1]["module"] = json!("app.other");
        let mut resp = ok_response();
        resp["package"] = json!("app");
        resp["entry"] = json!("main");
        resp["result"]["sends"] = json!([make_send(cross_arg, "app.main")]);
        let err =
            CheckedReport::from_response_for_package(&resp, &expected(), Some("app"), Some("main"))
                .unwrap_err();
        assert_eq!(err.code, "m4.event/cross-file-span");

        // 3) Out-of-order argument spans rejected.
        let swapped_args = json!([good_args[1].clone(), good_args[0].clone()]);
        let mut resp = ok_response();
        resp["package"] = json!("app");
        resp["entry"] = json!("main");
        resp["result"]["sends"] = json!([make_send(swapped_args, "app.main")]);
        let err =
            CheckedReport::from_response_for_package(&resp, &expected(), Some("app"), Some("main"))
                .unwrap_err();
        assert_eq!(err.code, "m4.event/out-of-order-span");

        // 4) Overlapping argument spans rejected.
        let mut overlap_args = good_args.clone();
        overlap_args[1]["range"] = json!([a0.1 - 1, a1.1]);
        let mut resp = ok_response();
        resp["package"] = json!("app");
        resp["entry"] = json!("main");
        resp["result"]["sends"] = json!([make_send(overlap_args, "app.main")]);
        let err =
            CheckedReport::from_response_for_package(&resp, &expected(), Some("app"), Some("main"))
                .unwrap_err();
        assert_eq!(err.code, "m4.event/overlapping-span");

        // 5) Overlapping sends rejected.
        let s1 = make_send(good_args.clone(), "app.main");
        let mut s2 = make_send(json!([]), "app.main");
        s2["range"] = json!([span.start + 1, span.end]);
        let mut resp = ok_response();
        resp["package"] = json!("app");
        resp["entry"] = json!("main");
        resp["result"]["sends"] = json!([s1, s2]);
        let err =
            CheckedReport::from_response_for_package(&resp, &expected(), Some("app"), Some("main"))
                .unwrap_err();
        assert_eq!(err.code, "m4.event/overlapping-span");

        // 6) Package mismatch rejected.
        let mut resp = ok_response();
        resp["package"] = json!("other_pkg");
        resp["entry"] = json!("main");
        resp["result"]["sends"] = json!([make_send(good_args, "other_pkg.main")]);
        let err =
            CheckedReport::from_response_for_package(&resp, &expected(), Some("app"), Some("main"))
                .unwrap_err();
        assert_eq!(err.code, "m4.event/identity");
    }
}
