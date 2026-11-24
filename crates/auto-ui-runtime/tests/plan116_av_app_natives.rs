//! PLAN-116 T-03 / R-23：受检面没有对应物的两个 VM native，在包面 prep 里按合同处理。
//!
//! 030 的 `.LocalPick`（VM 本地播放分支）调用原生文件对话框 `dialog_open(filter)` 与
//! `file_basename(p)`；受检 AGE 面没有对话框效应，整包因此编译不过。按 VM 合同，宿主没有
//! 这个能力时对话框的回答是空串，调用方把它当"取消"（030 的 handler 随即什么都不做，与它
//! 自己的注释一致）；`file_basename` 是纯文本函数，由 prep 注入的纯 Auto 实现顶上。
//!
//! 需要按序跑（`--test-threads=1`）：用例共用进程级的 ui980 宿主。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use std::path::{Path, PathBuf};

use auto_ui_runtime::ui::ace_node_desktop::{NodeDesktopBridge, ScriptStep};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

const APP: &str = r#"use player_store: PlayerStore

widget App {
    msg { Init, LocalPick }

    view {
        col {
            button "pick" { onclick: .LocalPick }
        }
    }

    on {
        .Init -> { store.Load() }
        .LocalPick -> { store.LocalPick() }
    }
}
"#;

/// 030 `.LocalPick` 的形（为可观察取消分支多了一个 else 计数）。
const STORE: &str = r#"store PlayerStore {
    model {
        var win str = ""
        var posix str = ""
        var bare str = ""
        var picked str = ""
        var cancelled int = 0
    }

    on {
        .Load -> {
            .win = file_basename("E:\\Video\\caelestia.mp4")
            .posix = file_basename("/a/b/c.mkv")
            .bare = file_basename("name")
        }

        .LocalPick -> {
            var p str = dialog_open("mp4, mkv, webm, mov, avi, m4v")
            if p != "" {
                PlayerStore.LocalPicked(p, file_basename(p))
            } else {
                .cancelled = .cancelled + 1
            }
        }

        .LocalPicked(url str, name str) -> {
            .picked = name
        }
    }
}
"#;

fn project(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "p116-app-natives-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let front = root.join("src/front");
    std::fs::create_dir_all(&front).unwrap();
    std::fs::write(root.join("pac.at"), "name: \"app\"\nversion: \"1.0.0\"\n").unwrap();
    std::fs::write(front.join("app.at"), APP).unwrap();
    std::fs::write(front.join("player_store.at"), STORE).unwrap();
    root
}

fn load(root: &Path) -> NodeDesktopBridge {
    let app_at = root.join("src/front/app.at");
    NodeDesktopBridge::load_app(&app_at, 1, &|source| source.to_string())
        .unwrap_or_else(|error| panic!("the package with the two natives must load: {error}"))
}

fn text(bridge: &NodeDesktopBridge, field: &str) -> String {
    bridge
        .states(0)
        .unwrap_or_else(|| panic!("instance 0 live"))
        .into_iter()
        .find(|(name, _)| name == field)
        .map(|(_, value)| match value {
            AceStateValue::Str(text) => text,
            AceStateValue::Int(value) => value.to_string(),
            other => panic!("{field} is not text: {other:?}"),
        })
        .unwrap_or_else(|| panic!("field {field} present"))
}

#[test]
fn a_native_dialog_answers_cancelled_and_basename_is_a_pure_helper() {
    ui980::require_prepared();
    let root = project("natives");
    let mut bridge = load(&root);
    bridge.open().expect("open: the store loads through Init");
    // `file_basename`：Windows 路径、POSIX 路径、无分隔符。
    assert_eq!(text(&bridge, "st_win"), "caelestia.mp4");
    assert_eq!(text(&bridge, "st_posix"), "c.mkv");
    assert_eq!(text(&bridge, "st_bare"), "name");

    let actions = bridge.evidence()["sessions"].as_array().unwrap().last().unwrap()["package_actions"][0]
        .as_array()
        .unwrap()
        .clone();
    let pick = actions.iter()
        .find(|action| action["message"] == "LocalPick")
        .expect("the pick button is a reachable action")["target"]
        .as_u64()
        .unwrap() as usize;
    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target: pick })]);
    for _ in 0..6 {
        let _ = bridge.step();
    }
    assert!(bridge.script_settled(), "the scripted click was consumed");
    // 对话框在受检面没有宿主：按合同回答空串，handler 走取消分支，什么都没选中。
    assert_eq!(text(&bridge, "st_cancelled"), "1");
    assert_eq!(text(&bridge, "st_picked"), "");
    with_bridge_errors(|errors| assert!(errors.is_empty(), "{errors:?}"));
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

fn with_bridge_errors(f: impl FnOnce(&[String])) {
    auto_ui_runtime::ui::ace_node_desktop::with_bridge(|bridge| f(&bridge.errors));
}
