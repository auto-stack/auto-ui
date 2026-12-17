//! Real AutoVM Debug Adapter Protocol (`--dap`) using `PausedRun` + `Script3HostGuard`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, BufReader, BufWriter};
use std::rc::Rc;
use std::sync::Arc;

use ace_av::cache::split_units;
use ace_av_core::abc::{decode_abc, encode_abc};
use ace_av_core::abc_verify;
use ace_av_core::av::{
    execute_program_steps_after_init, resume_program, PausedRun, SteppedOutcome,
};
use ace_av_core::contract::{ExecOutcome, SpanInfo};
use ace_av_core::function_code::FunctionCode;
use ace_av_core::mir_verify;
use ace_av_core::program_snapshot::ProgramSnapshot;
use ace_av_core::{CancelFlag, ExecLimits};
use ace_core::source::adapter::compile_language_source;
use ace_core::source::age_resources::CAP_AGE2D_SCRIPT3;
use ace_core::source::packages::PACKAGES_CAPABILITY;
use ace_lowering::lower_checked_auto_language;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::script_lsp::{read_content_length_frame, write_content_length_frame};
use crate::window2d::script3_host::{Script3BridgeShared, Script3HostGuard, Script3NodeRecord};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DapFrameInfo {
    pub id: usize,
    pub name: String,
    pub source: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DapPausedSnapshot {
    pub line: usize,
    pub function: String,
    pub frames: Vec<DapFrameInfo>,
    pub locals: Vec<(String, String)>,
    pub script3_vars: Vec<(String, String)>,
    pub terminated: bool,
    pub last_output: String,
}

fn byte_offset_to_1based_line(source: &str, span: Option<SpanInfo>) -> usize {
    let Some(sp) = span else {
        return 1;
    };
    let end = (sp.start as usize).min(source.len());
    1 + source[..end].bytes().filter(|&b| b == b'\n').count()
}

fn compile_snapshot(source_text: &str, source_name: &str, entry_fn: &str) -> Result<Arc<ProgramSnapshot>, String> {
    let caps = [
        PACKAGES_CAPABILITY.to_string(),
        "ac.runtime.text.v1".to_string(),
        CAP_AGE2D_SCRIPT3.to_string(),
    ];
    let compiled = compile_language_source(source_text, source_name, &caps).map_err(|ds| {
        ds.iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let def_id = if entry_fn.starts_with("d_") {
        entry_fn.to_string()
    } else {
        format!("d_{entry_fn}")
    };
    let mir = lower_checked_auto_language(&compiled.checked, &def_id, 0)
        .or_else(|_| lower_checked_auto_language(&compiled.checked, entry_fn, 0))
        .map_err(|e| format!("dap lower `{entry_fn}`: {e:?}"))?;
    let resolved_entry = mir.funcs[mir.entry as usize].name.clone();
    mir_verify::verify_mir(&mir).map_err(|e| format!("dap verify MIR: {e:?}"))?;
    let wire = encode_abc(&mir).map_err(|e| format!("dap encode abc: {e:?}"))?;
    let flat = wire.to_flat();
    let decoded = decode_abc(&flat).map_err(|e| format!("dap decode abc: {e:?}"))?;
    let loaded = abc_verify::verify_abc(decoded, &mir.owner).map_err(|e| format!("dap admit abc: {e:?}"))?;

    let unit_mirs = split_units(loaded.module())?;
    let mut codes = Vec::with_capacity(unit_mirs.len());
    for u in unit_mirs {
        mir_verify::verify_mir(&u).map_err(|e| format!("dap verify unit: {e:?}"))?;
        let u_wire = encode_abc(&u).map_err(|e| format!("dap encode unit: {e:?}"))?;
        let u_flat = u_wire.to_flat();
        let u_dec = decode_abc(&u_flat).map_err(|e| format!("dap decode unit: {e:?}"))?;
        let u_loaded = abc_verify::verify_abc(u_dec, &u.owner).map_err(|e| format!("dap admit unit: {e:?}"))?;
        codes.push(Arc::new(FunctionCode::admit_unit(u_loaded, 1)?));
    }

    Ok(Arc::new(ProgramSnapshot::link(codes, &resolved_entry, 1)?))
}

#[derive(Default)]
pub struct ScriptDapServer {
    pub seq: u64,
    pub source_name: String,
    pub source_text: String,
    pub entry_fn: String,
    pub breakpoints: BTreeSet<usize>,
    pub stop_on_entry: bool,
    pub initialized: bool,
    pub exited: bool,
    pub terminated: bool,
    pub last_output: String,
    paused: Option<PausedRun>,
    shared: Option<Rc<RefCell<Script3BridgeShared>>>,
}

impl ScriptDapServer {
    fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    fn make_event(&mut self, event: &str, body: Value) -> Value {
        let s = self.next_seq();
        json!({
            "seq": s,
            "type": "event",
            "event": event,
            "body": body,
        })
    }

    fn make_response(&mut self, req_seq: u64, command: &str, success: bool, body: Value) -> Value {
        let s = self.next_seq();
        json!({
            "seq": s,
            "type": "response",
            "request_seq": req_seq,
            "command": command,
            "success": success,
            "body": body,
        })
    }

    fn ensure_shared(&mut self) -> Rc<RefCell<Script3BridgeShared>> {
        if let Some(sh) = &self.shared {
            return sh.clone();
        }
        let mut shared = Script3BridgeShared::default();
        let sid = shared.state.ensure_node_id("ScriptNode");
        shared.self_id = sid;
        shared.nodes.push(Script3NodeRecord {
            id: sid,
            name: "ScriptNode".into(),
            tag: "script_node".into(),
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            rot: 0.0,
            hp: 100,
            anim: String::new(),
            visible: true,
            dirty_pos: false,
            dirty_vel: false,
            dirty_rot: false,
            dirty_hp: false,
            dirty_anim: false,
            dirty_visible: false,
        });
        let rc = Rc::new(RefCell::new(shared));
        self.shared = Some(rc.clone());
        rc
    }

    pub fn launch_source(
        &mut self,
        source_name: &str,
        source_text: &str,
        entry_fn: &str,
        stop_on_entry: bool,
    ) -> Result<(), String> {
        self.source_name = source_name.to_string();
        self.source_text = source_text.to_string();
        self.entry_fn = entry_fn.to_string();
        self.stop_on_entry = stop_on_entry;
        self.terminated = false;
        self.last_output.clear();
        self.shared = None;
        let snap = compile_snapshot(source_text, source_name, entry_fn)?;
        let shared = self.ensure_shared();
        let guard = Script3HostGuard::install(shared);
        let outcome = execute_program_steps_after_init(
            &snap,
            &ExecLimits::default(),
            &CancelFlag::new(false),
            0,
        );
        drop(guard);
        match outcome {
            SteppedOutcome::Paused(p) => {
                self.paused = Some(p);
                Ok(())
            }
            SteppedOutcome::Finished(out, _) => {
                self.paused = None;
                self.terminated = true;
                self.last_output = format!("{out:?}");
                Ok(())
            }
        }
    }

    pub fn snapshot(&self) -> DapPausedSnapshot {
        let mut frames = Vec::new();
        let mut locals = Vec::new();
        let mut cur_line = 1usize;
        let mut cur_fn = self.entry_fn.clone();

        if let Some(paused) = &self.paused {
            if let Some(pos) = paused.debug_position() {
                cur_line = byte_offset_to_1based_line(&self.source_text, pos.span);
                cur_fn = pos.function;
            }
            let snap = paused.debug_snapshot();
            for (idx, fr) in snap.frames.iter().rev().enumerate() {
                let fline = byte_offset_to_1based_line(&self.source_text, fr.span);
                frames.push(DapFrameInfo {
                    id: idx + 1,
                    name: fr.function.clone(),
                    source: self.source_name.clone(),
                    line: fline,
                });
            }
            if let Some(top) = snap.frames.last() {
                for l in &top.locals {
                    let label = l
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("slot_{}", l.slot));
                    locals.push((label, l.value.clone()));
                }
            }
        }

        let mut script3_vars = Vec::new();
        if let Some(sh) = &self.shared {
            let b = sh.borrow();
            for (nid, kv) in &b.state.node_kv {
                for (k, v) in kv {
                    script3_vars.push((format!("node{nid}.{k}"), v.display_value()));
                }
            }
            for (ckey, coro) in &b.state.coros {
                script3_vars.push((
                    format!("coro.{ckey}"),
                    format!("stage={} wait_f={} wait_s={:.2}", coro.stage, coro.wait_frames, coro.wait_sec),
                ));
            }
        }

        DapPausedSnapshot {
            line: cur_line,
            function: cur_fn,
            frames,
            locals,
            script3_vars,
            terminated: self.terminated,
            last_output: self.last_output.clone(),
        }
    }

    pub fn step_next_line(&mut self) -> DapPausedSnapshot {
        let Some(mut paused) = self.paused.take() else {
            self.terminated = true;
            return self.snapshot();
        };
        let start_line = paused
            .debug_position()
            .map(|p| byte_offset_to_1based_line(&self.source_text, p.span))
            .unwrap_or(1);
        let shared = self.ensure_shared();
        let cancel = CancelFlag::new(false);

        for _ in 0..20_000 {
            let guard = Script3HostGuard::install(shared.clone());
            let outcome = resume_program(paused, &cancel, Some(1));
            drop(guard);
            match outcome {
                SteppedOutcome::Paused(next_p) => {
                    if let Some(pos) = next_p.debug_position() {
                        if pos.span.is_some() {
                            let line = byte_offset_to_1based_line(&self.source_text, pos.span);
                            if line != start_line || self.breakpoints.contains(&line) {
                                self.paused = Some(next_p);
                                return self.snapshot();
                            }
                        }
                    }
                    paused = next_p;
                }
                SteppedOutcome::Finished(out, _) => {
                    self.terminated = true;
                    self.last_output = Self::format_outcome(&out);
                    return self.snapshot();
                }
            }
        }
        self.paused = Some(paused);
        self.snapshot()
    }

    pub fn continue_run(&mut self) -> DapPausedSnapshot {
        let Some(mut paused) = self.paused.take() else {
            self.terminated = true;
            return self.snapshot();
        };
        let start_line = paused
            .debug_position()
            .map(|p| byte_offset_to_1based_line(&self.source_text, p.span))
            .unwrap_or(1);
        let mut left_start_line = self.stop_on_entry && !self.breakpoints.contains(&start_line);
        let shared = self.ensure_shared();
        let cancel = CancelFlag::new(false);

        for _ in 0..50_000 {
            let guard = Script3HostGuard::install(shared.clone());
            let outcome = resume_program(paused, &cancel, Some(1));
            drop(guard);
            match outcome {
                SteppedOutcome::Paused(next_p) => {
                    if let Some(pos) = next_p.debug_position() {
                        if pos.span.is_some() {
                            let line = byte_offset_to_1based_line(&self.source_text, pos.span);
                            if line != start_line {
                                left_start_line = true;
                            }
                            if left_start_line && self.breakpoints.contains(&line) {
                                self.paused = Some(next_p);
                                return self.snapshot();
                            }
                        }
                    }
                    paused = next_p;
                }
                SteppedOutcome::Finished(out, _) => {
                    self.terminated = true;
                    self.last_output = Self::format_outcome(&out);
                    return self.snapshot();
                }
            }
        }
        self.paused = Some(paused);
        self.snapshot()
    }

    fn format_outcome(out: &ExecOutcome) -> String {
        match out {
            ExecOutcome::Success { value, .. } => format!("{value:?}"),
            other => format!("{other:?}"),
        }
    }

    pub fn handle_message(&mut self, msg: &Value) -> Vec<Value> {
        let cmd = msg.get("command").and_then(Value::as_str).unwrap_or("");
        let req_seq = msg.get("seq").and_then(Value::as_u64).unwrap_or(0);
        let args = msg.get("arguments").cloned().unwrap_or_else(|| json!({}));
        let mut out = Vec::new();

        match cmd {
            "initialize" => {
                self.initialized = true;
                out.push(self.make_response(
                    req_seq,
                    cmd,
                    true,
                    json!({
                        "supportsConfigurationDoneRequest": true,
                        "supportsFunctionBreakpoints": false,
                        "supportsStepBack": false,
                        "supportsEvaluateForHovers": false,
                    }),
                ));
                out.push(self.make_event("initialized", json!({})));
            }
            "launch" => {
                let entry = args
                    .get("entry_fn")
                    .or_else(|| args.get("entry"))
                    .and_then(Value::as_str)
                    .unwrap_or("on_update")
                    .to_string();
                let stop_on_entry = args
                    .get("stopOnEntry")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let prog_path = args
                    .get("program")
                    .and_then(Value::as_str)
                    .unwrap_or("script.at")
                    .to_string();
                let source_res = if let Some(inline) = args.get("source").and_then(Value::as_str) {
                    Ok(inline.to_string())
                } else {
                    fs::read_to_string(&prog_path)
                        .map_err(|e| format!("read `{prog_path}`: {e}"))
                };
                match source_res.and_then(|src| self.launch_source(&prog_path, &src, &entry, stop_on_entry)) {
                    Ok(()) => {
                        out.push(self.make_response(req_seq, cmd, true, json!({})));
                    }
                    Err(e) => {
                        out.push(self.make_response(
                            req_seq,
                            cmd,
                            false,
                            json!({ "message": e }),
                        ));
                    }
                }
            }
            "setBreakpoints" => {
                self.breakpoints.clear();
                let mut verified_bps = Vec::new();
                if let Some(bps) = args.get("breakpoints").and_then(Value::as_array) {
                    for bp in bps {
                        let line = bp.get("line").and_then(Value::as_u64).unwrap_or(1) as usize;
                        self.breakpoints.insert(line);
                        verified_bps.push(json!({ "verified": true, "line": line }));
                    }
                }
                out.push(self.make_response(
                    req_seq,
                    cmd,
                    true,
                    json!({ "breakpoints": verified_bps }),
                ));
            }
            "configurationDone" => {
                out.push(self.make_response(req_seq, cmd, true, json!({})));
                if self.paused.is_some() {
                    if self.stop_on_entry {
                        let snap = self.snapshot();
                        out.push(self.make_event(
                            "stopped",
                            json!({ "reason": "entry", "threadId": 1, "line": snap.line }),
                        ));
                    } else {
                        let snap = self.continue_run();
                        if snap.terminated {
                            out.push(self.make_event("terminated", json!({ "output": snap.last_output })));
                        } else {
                            out.push(self.make_event(
                                "stopped",
                                json!({ "reason": "breakpoint", "threadId": 1, "line": snap.line }),
                            ));
                        }
                    }
                }
            }
            "threads" => {
                out.push(self.make_response(
                    req_seq,
                    cmd,
                    true,
                    json!({ "threads": [{ "id": 1, "name": "AutoVM MainThread" }] }),
                ));
            }
            "stackTrace" => {
                let snap = self.snapshot();
                let frames: Vec<Value> = snap
                    .frames
                    .iter()
                    .map(|f| {
                        json!({
                            "id": f.id,
                            "name": f.name,
                            "source": { "name": f.source, "path": f.source },
                            "line": f.line,
                            "column": 1,
                        })
                    })
                    .collect();
                out.push(self.make_response(
                    req_seq,
                    cmd,
                    true,
                    json!({ "stackFrames": frames, "totalFrames": frames.len() }),
                ));
            }
            "scopes" => {
                out.push(self.make_response(
                    req_seq,
                    cmd,
                    true,
                    json!({
                        "scopes": [
                            { "name": "Locals", "variablesReference": 1, "expensive": false },
                            { "name": "Script3 State", "variablesReference": 2, "expensive": false },
                        ]
                    }),
                ));
            }
            "variables" => {
                let var_ref = args.get("variablesReference").and_then(Value::as_u64).unwrap_or(1);
                let snap = self.snapshot();
                let list = if var_ref == 2 {
                    &snap.script3_vars
                } else {
                    &snap.locals
                };
                let vars: Vec<Value> = list
                    .iter()
                    .map(|(n, v)| {
                        json!({
                            "name": n,
                            "value": v,
                            "variablesReference": 0,
                        })
                    })
                    .collect();
                out.push(self.make_response(req_seq, cmd, true, json!({ "variables": vars })));
            }
            "next" | "stepIn" => {
                out.push(self.make_response(req_seq, cmd, true, json!({})));
                let snap = self.step_next_line();
                if snap.terminated {
                    out.push(self.make_event("terminated", json!({ "output": snap.last_output })));
                } else {
                    out.push(self.make_event(
                        "stopped",
                        json!({ "reason": "step", "threadId": 1, "line": snap.line }),
                    ));
                }
            }
            "continue" => {
                out.push(self.make_response(
                    req_seq,
                    cmd,
                    true,
                    json!({ "allThreadsContinued": true }),
                ));
                let snap = self.continue_run();
                if snap.terminated {
                    out.push(self.make_event("terminated", json!({ "output": snap.last_output })));
                } else {
                    out.push(self.make_event(
                        "stopped",
                        json!({ "reason": "breakpoint", "threadId": 1, "line": snap.line }),
                    ));
                }
            }
            "disconnect" | "terminate" => {
                self.exited = true;
                self.terminated = true;
                self.paused = None;
                out.push(self.make_response(req_seq, cmd, true, json!({})));
            }
            _ => {
                out.push(self.make_response(req_seq, cmd, true, json!({})));
            }
        }
        out
    }

    pub fn breakpoints_sorted(&self) -> Vec<usize> {
        self.breakpoints.iter().copied().collect()
    }
}

pub fn run_stdio() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    let mut server = ScriptDapServer::default();

    while let Some(msg) = read_content_length_frame(&mut reader)? {
        for resp in server.handle_message(&msg) {
            write_content_length_frame(&mut writer, &resp)?;
        }
        if server.exited {
            break;
        }
    }
    Ok(())
}
