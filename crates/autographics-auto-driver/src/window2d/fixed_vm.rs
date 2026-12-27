//! Restricted Auto entries for fixed_v1. Each invocation sees only the
//! supplied context and a private copy of the current tick's integer state.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use ace_av_core::age_gfx::{AgeGfxFault, AgeGfxHost, AgeGfxReturn};
use ace_av_core::contract::Value;
use ace_av_core::mir::{CalleeRef, MirInstr, MirModule, MirType};
use agp::assets::AssetSource;
use agp::render2d::tileset::is_safe_relative;
use sha2::{Digest, Sha256};

// Compile and fingerprint exactly the same bytes, even with a file watcher.
struct Snapshot {
    path: String,
    bytes: Vec<u8>,
}

impl AssetSource for Snapshot {
    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        if self.exists(path) {
            Ok(self.bytes.clone())
        } else {
            Err(format!("fixed_v1: no script {path}"))
        }
    }
    fn exists(&self, path: &str) -> bool {
        path == self.path
    }
    fn list_files(&self) -> Vec<String> {
        vec![self.path.clone()]
    }
    fn source_kind(&self) -> &'static str {
        "memory"
    }
}

use super::super::script3_host::{extract_av_str, Script3HostGuard};
use super::{AutoScript2dConfig, AutoScript2dHost};

const SELF: &str = "age.node2d.self_id.v1";
const GET: &str = "age.state.get_i32.v1";
const SET: &str = "age.state.set_i32.v1";
// This provider has exactly one local identity, independent of scene or session IDs.
const SELF_ID: i32 = 1;

struct IntegerBridge(Rc<RefCell<BTreeMap<String, i32>>>);

impl AgeGfxHost for IntegerBridge {
    fn dispatch(&mut self, symbol: &str, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        let value = match (symbol, args) {
            (SELF, []) => SELF_ID,
            (GET | SET, [Value::I32(id), key, Value::I32(n)])
                if matches!(key, Value::Str(_) | Value::StrView(_)) =>
            {
                if *id != SELF_ID {
                    return Err(AgeGfxFault::new(
                        "fixed.foreign-node",
                        format!("{symbol} requires the current node, got {id}"),
                    ));
                }
                let key = extract_av_str(Some(key));
                if symbol == GET {
                    self.0.borrow().get(&key).copied().unwrap_or(*n)
                } else {
                    self.0.borrow_mut().insert(key, *n);
                    *n
                }
            }
            _ => {
                return Err(AgeGfxFault::new(
                    "fixed.denied",
                    format!("denied call {symbol}"),
                ))
            }
        };
        Ok(AgeGfxReturn::Scalar(Value::I32(value)))
    }
}

// Check the verified module, including helper functions. Keep this profile
// closed to new effectful opcodes even if the general VM gains providers.
fn validate_entry(module: &MirModule, hook: &str) -> Result<(), String> {
    let entry = &module.funcs[module.entry as usize];
    if entry.name != format!("d_{hook}") {
        return Err(format!("missing entry {hook}"));
    }
    if !matches!(&module.types[entry.sig as usize], MirType::Fn(sig)
        if matches!(sig.params.as_slice(), [p] if module.types[*p as usize] == MirType::StrView)
            && matches!(module.types[sig.result as usize], MirType::StrView | MirType::Str))
    {
        return Err(format!("{hook} requires (ctx str) str"));
    }
    if !module.globals.is_empty() || !module.init.is_empty() {
        return Err("module globals and initialization are forbidden".into());
    }
    if let Some(import) = module.host_imports.first() {
        return Err(format!("forbidden host import {}", import.symbol));
    }
    for import in &module.imports {
        if !matches!(import.symbol.as_str(), SELF | GET | SET) {
            return Err(format!("forbidden import {}", import.symbol));
        }
    }
    // The compiler also links unused standard-library routines. Follow all
    // reachable calls (including helper cycles), never only the entry body.
    let mut seen = vec![false; module.funcs.len()];
    let mut work = vec![module.entry];
    while let Some(index) = work.pop() {
        if std::mem::replace(&mut seen[index as usize], true) {
            continue;
        }
        let func = &module.funcs[index as usize];
        for op in func.blocks.iter().flat_map(|block| &block.instrs) {
            use MirInstr::*;
            match op {
                Const { .. }
                | Copy { .. }
                | Bin { .. }
                | Un { .. }
                | Conv { .. }
                | Call {
                    callee: CalleeRef::Import(_),
                    ..
                }
                | Clone { .. }
                | Move { .. }
                | View { .. }
                | BorrowEnd { .. }
                | Drop { .. }
                | StrLen { .. }
                | StrLenBytes { .. }
                | StrFind { .. }
                | StrTrim { .. }
                | StrUpper { .. }
                | StrLower { .. }
                | StrCharAt { .. }
                | StrSlice { .. }
                | StrConcat { .. }
                | StrToOwned { .. }
                | StrFromChar { .. }
                | StrCmp { .. }
                | CharToCodepoint { .. }
                | CharFromCodepoint { .. }
                | TextDisplay { .. } => {}
                Call {
                    callee: CalleeRef::Func(child),
                    ..
                } => work.push(*child),
                _ => return Err(format!("forbidden operation in {}: {op:?}", func.name)),
            }
        }
    }
    Ok(())
}

pub(crate) struct FixedVm {
    pub(crate) script_hash: [u8; 32],
    host: AutoScript2dHost,
    script: String,
    node: String,
}

impl FixedVm {
    pub(crate) fn new(source: &dyn AssetSource, cfg: &AutoScript2dConfig) -> Result<Self, String> {
        let [binding] = cfg.node_scripts.as_slice() else {
            return Err("fixed_v1 requires exactly one authority node".into());
        };
        if !cfg.modules.is_empty()
            || !cfg.extra_entries.is_empty()
            || !cfg.initial_state.is_empty()
            || cfg.interact_replace_tile.is_some()
            || !binding.exports.is_empty()
            || binding.on_ready.is_some()
            || binding.on_update.is_some()
            || binding.on_signal.is_some()
            || binding.on_ui_action.is_some()
            || binding.on_tile_click.is_some()
            || binding.on_interact.is_some()
            || binding.on_timer.is_some()
            || binding.on_area_enter.is_some()
            || binding.on_area_exit.is_some()
        {
            return Err("fixed_v1 forbids legacy modules, state and hooks".into());
        }
        if binding.node_name.trim().is_empty() || !binding.typed_ffi {
            return Err("fixed_v1 requires node_name and typed_ffi=true".into());
        }
        let required = |field: &str, value: &Option<String>| {
            value
                .clone()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| format!("fixed_v1 node {} missing {field}", binding.node_name))
        };
        let script = required("script", &binding.script)?;
        let command = required("on_fixed_command", &binding.on_fixed_command)?;
        let tick = required("on_fixed_tick", &binding.on_fixed_tick)?;
        if !is_safe_relative(&script) {
            return Err(format!("fixed_v1: unsafe script path {script}"));
        }
        let snapshot = Snapshot {
            path: script.clone(),
            bytes: source.read_bytes(&script)?,
        };
        let script_hash = Sha256::digest(&snapshot.bytes).into();
        let mut host = AutoScript2dHost::compile_from_source(&snapshot, cfg)
            .map_err(|e| format!("fixed_v1 node {}: {e}", binding.node_name))?;
        for hook in [command, tick] {
            let key = format!("{script}::{hook}");
            let module = host
                .text_entries
                .get(&key)
                .ok_or_else(|| format!("fixed_v1 missing entry {key}"))?;
            validate_entry(module.module(), &hook).map_err(|e| format!("fixed_v1 {key}: {e}"))?;
        }
        // Instruction fuel, call-depth and live-slot limits still apply. Wall
        // time must not decide how far a replay runs under different CPU loads.
        host.limits.wall = std::time::Duration::MAX;
        Ok(Self {
            script_hash,
            host,
            script,
            node: binding.node_name.clone(),
        })
    }

    pub(crate) fn node_name(&self) -> &str {
        &self.node
    }

    pub(crate) fn invoke(
        &mut self,
        hook: &str,
        ctx: &str,
        state: &mut BTreeMap<String, i32>,
    ) -> Result<(), String> {
        let key = format!("{}::{hook}", self.script);
        let staged = Rc::new(RefCell::new(state.clone()));
        let result = catch_unwind(AssertUnwindSafe(|| {
            let _guard = Script3HostGuard::install_host(Box::new(IntegerBridge(staged.clone())));
            self.host.call_text(&key, ctx)
        }))
        .map_err(|_| format!("fixed_v1 AutoVM panic in {key}"))??;
        // Never pass a result through the permissive legacy command parser.
        if !result.is_empty() {
            return Err(format!("fixed_v1 {key} requires an empty return string"));
        }
        *state = staged.take();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Source(&'static str);

    impl AssetSource for Source {
        fn read_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
            assert!(self.exists(path));
            Ok(self.0.as_bytes().to_vec())
        }
        fn exists(&self, path: &str) -> bool {
            path == "test.at"
        }
        fn list_files(&self) -> Vec<String> {
            vec!["test.at".into()]
        }
        fn source_kind(&self) -> &'static str {
            "memory"
        }
    }

    fn config() -> AutoScript2dConfig {
        serde_json::from_value(serde_json::json!({"node_scripts":[{
            "node_name":"Test", "script":"test.at", "typed_ffi":true,
            "on_fixed_command":"command", "on_fixed_tick":"advance"
        }]}))
        .unwrap()
    }

    #[test]
    fn fixed_replay_vm_isolates_calls_and_rejects_side_effects() {
        let src = Source(
            r#"
fn command(ctx str) str {
    let me = node2d.self_id()
    let written = state.set_i32(me, "q", 7)
    if ctx.contains("cross") {
        let bad = state.set_i32(me + 1, "q", 8)
        return ""
    }
    return "kv_set|q|9"
}
fn advance(ctx str) str {
    let me = node2d.self_id()
    let q = state.get_i32(me, "q", 0)
    let written = state.set_i32(me, "q", q + 1)
    return ""
}
"#,
        );
        let mut vm = FixedVm::new(&src, &config()).unwrap();
        let mut state = BTreeMap::new();
        vm.invoke("advance", "", &mut state).unwrap();
        for (ctx, reason) in [("cross", "fixed.foreign-node"), ("output", "empty return")] {
            let error = vm.invoke("command", ctx, &mut state).unwrap_err();
            assert!(error.contains(reason), "{error}");
            assert_eq!(state["q"], 1);
        }
        vm.invoke("advance", "", &mut state).unwrap();
        assert_eq!(state["q"], 2);
        state.clear();
        vm.invoke("advance", "", &mut state).unwrap();
        assert_eq!(state["q"], 1);
    }

    #[test]
    fn fixed_replay_vm_rejects_world_access_at_load() {
        let src = Source(
            r#"
fn command(ctx str) str {
    let other = node2d.find("Player")
    return ""
}
fn advance(ctx str) str { return "" }
"#,
        );
        let error = FixedVm::new(&src, &config())
            .err()
            .expect("world access admitted");
        assert!(error.contains("age.node2d.find.v1"), "{error}");
    }
}
