//! PLAN-131 T-20：013 Todo 在 **AV 桥组件面**的装载与 `ToggleAll` 状态读回——不依赖窗口。
//!
//! 105 的原收据是 `--source` + `P105_MEM_BACKEND=1` + 两次 `ToggleAll`。1112 之后
//! 013 源自带 `List<Todo>` 列表字段、`Env.track()` 双轨守卫和记录载荷 handler，
//! 组件面在四处被挡（见 `ace_source_prep.rs` / auto-lang `age_component.rs` 的
//! PLAN-131 T-20 注释）。本例沿同一条真实路径钉住结果：
//!
//! * `Init` 后派生计数来自种子列表（3 个未完成）；
//! * 第一次 `ToggleAll`：全部未完成 ⇒ 计数 4、预览是三个未完成项；
//! * 第二次 `ToggleAll`：全部完成 ⇒ 计数 0、预览清空；
//! * 全程 `errors` 为空。
//!
//! 按序跑（`--test-threads=1`）：`P105_MEM_BACKEND` 是进程级 env 开关，用例共用
//! 进程级的 ui 宿主。
#![cfg(all(windows, feature = "ace-bridge"))]

use auto_ui_runtime::ui::ace_node_desktop::{NodeDesktopBridge, StepOutcome};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

fn env_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn state(bridge: &NodeDesktopBridge, field: &str) -> String {
    bridge
        .states(0)
        .unwrap_or_else(|| panic!("instance 0 live"))
        .into_iter()
        .find(|(name, _)| name == field)
        .map(|(_, value)| format!("{value:?}"))
        .unwrap_or_else(|| panic!("field {field} present"))
}

fn step_until(what: &str, bridge: &mut NodeDesktopBridge, mut done: impl FnMut(&NodeDesktopBridge) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(bridge) {
        assert!(
            Instant::now() < deadline,
            "condition not reached: {what}; errors {:?}",
            bridge.errors
        );
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn send(bridge: &mut NodeDesktopBridge, msg: &str, until: &str, mut done: impl FnMut(&NodeDesktopBridge) -> bool) {
    match bridge.dispatch_typed(0, msg, &[]) {
        StepOutcome::Idle | StepOutcome::Dispatched { .. } => {}
        other => panic!("`{msg}` must be accepted: {other:?}"),
    }
    step_until(until, bridge, |b| done(b));
}

fn int(bridge: &NodeDesktopBridge, field: &str) -> i32 {
    state(bridge, field)
        .trim_start_matches("Int(")
        .trim_end_matches(')')
        .parse()
        .unwrap_or_else(|e| panic!("`{field}` must read back as an int state ({e}): {}", state(bridge, field)))
}

#[test]
fn plan131_013_todo_loads_and_toggle_all_reads_back_through_the_component_lane() {
    let _env = env_lock().lock().unwrap();
    let app_root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/013-todo");
    let app_at = app_root.join("src/front/app.at");
    let src = std::fs::read_to_string(&app_at).expect("app source");
    std::env::set_var("P105_MEM_BACKEND", "1");
    let prepared = auto_ui_runtime::ui::ace_source_prep::prepare_component_source(&app_root, &src)
        .expect("prepare")
        .source;
    std::env::remove_var("P105_MEM_BACKEND");

    let mut bridge = NodeDesktopBridge::load(&prepared, app_at.to_str().unwrap(), 1)
        .unwrap_or_else(|e| panic!("013 must load through the AV bridge: {e}"));
    bridge.open().expect("open");
    step_until("states live", &mut bridge, |b| b.states(0).is_some());
    // 列表字段不是可观测状态；派生计数在 Init 之前保持声明初值。
    assert!(bridge.states(0).unwrap().iter().all(|(n, _)| n != "st_todos"));
    assert_eq!(int(&bridge, "st_active_count"), 0);

    send(&mut bridge, "Init", "derived counts from the seeded list", |b| int(b, "st_active_count") == 3);
    assert_eq!(state(&bridge, "st_preview1"), "Str(\"Build a TodoMVC app\")");

    // 种子里 3 个未完成：第一次 ToggleAll 把全部置为完成 ⇒ 计数 0、预览清空。
    send(&mut bridge, "ToggleAll", "first toggle", |b| int(b, "st_active_count") == 0);
    assert_eq!(state(&bridge, "st_preview1"), "Str(\"\")");
    // 再一次：没有未完成项 ⇒ 全部置回未完成 ⇒ 计数 4，预览从首个种子起。
    send(&mut bridge, "ToggleAll", "second toggle", |b| int(b, "st_active_count") == 4);
    assert_eq!(state(&bridge, "st_preview1"), "Str(\"Learn Auto Language\")");
    assert_eq!(int(&bridge, "st_next_id"), 4);
    assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
}
