//! PLAN-111：受检包面路由页的文本输入（脚本 `pagetype` 走生产事件队列）。
//!
//! 023 的登录/注册/编辑页都以 `input (value: .field) { oninput: .Changed }`
//! 收集文本：受检 lane 把键入落成 `<隐藏消息>(text) { .field = text; .Changed() }`。
//! 本用例钉住这条路径——键入后模型的绑定字段必须是键入值；并额外覆盖 023 登录页
//! 的**括号属性块**拼写与「回调体是 `.field = .field`」的作者写法。
//!
//! 两种形态共用宿主全局态（同一进程一次只挂一座桥），故合并在一个用例里顺序执行。

use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_node_desktop::{NodeDesktopBridge, ScriptStep};

#[path = "support/ui980.rs"]
mod ui980;

fn unit(id: &str, source: &str) -> PackageModuleInput {
    PackageModuleInput {
        package: "fixture".into(),
        version: "1.0.0".into(),
        id: id.into(),
        source: source.into(),
        provider: None,
    }
}

const APP: &str = r#"widget App {
    routes {
        "/" -> use form
    }
    view {
        col {
            text "Shell"
            outlet
        }
    }
}
"#;

const FORM: &str = r#"widget Form {
    msg { SetNote(str) }
    model { var note str = "" }
    view {
        col {
            input (value: .note) { oninput: .SetNote }
            text .note {}
        }
    }
    on {
        .SetNote(s str) -> { .note = s }
    }
}
"#;

/// 023 登录页的形态：括号属性块 + 回调体 `.field = .field`（靠绑定写值）。
const LOGIN_SHAPE: &str = r#"widget Form {
    msg { Init, PasswordChanged, Submit }
    model {
        var password str = "password"
        var error str = ""
    }
    view {
        col {
            input {
                placeholder: "Password",
                type: "password",
                value: .password,
                oninput: .PasswordChanged,
                style: "px-3 py-2"
            }
            button "Sign in" { onclick: .Submit }
        }
    }
    on {
        .Init -> {}
        .PasswordChanged -> { .password = .password }
        .Submit -> { .error = .password }
    }
}
"#;

/// 证据里任一已发布帧的字段值（后写覆盖先写）。
fn state_of(evidence: &serde_json::Value, field: &str) -> Option<String> {
    let mut found = None;
    for session in evidence["sessions"].as_array().into_iter().flatten() {
        for frame in session["package_states"].as_array().into_iter().flatten() {
            for pair in frame.as_array().into_iter().flatten() {
                if pair.get(0).and_then(serde_json::Value::as_str) == Some(field) {
                    found = pair.get(1).and_then(serde_json::Value::as_str).map(str::to_owned);
                }
            }
        }
    }
    found
}

fn run(page: &str, script: Vec<(usize, ScriptStep)>, steps: usize) -> serde_json::Value {
    let mut bridge = NodeDesktopBridge::load_package(
        vec![unit("app", APP), unit("form", page)],
        "fixture::app",
        1,
    )
    .expect("routed package");
    bridge.open().expect("open");
    bridge.install_script(script);
    for _ in 0..steps {
        let _ = bridge.step();
    }
    let evidence = bridge.evidence();
    let _ = bridge.close_session();
    evidence
}

#[test]
fn plan111_a_routed_page_text_input_writes_the_bound_field() {
    ui980::require_prepared();

    // ① 普通拼写：键入直接写字段。
    let evidence = run(
        FORM,
        vec![
            (2, ScriptStep::Navigate { path: "/".to_string() }),
            (
                6,
                ScriptStep::TypePageText {
                    instance: 0,
                    target: 0,
                    text: "hello".to_string(),
                },
            ),
        ],
        14,
    );
    assert_eq!(
        state_of(&evidence, "note").as_deref(),
        Some("hello"),
        "typing must write the bound field: {evidence}"
    );

    // ② 023 登录页形态：括号属性块 + 空回调体，键入后点击按钮读回。
    let evidence = run(
        LOGIN_SHAPE,
        vec![
            (2, ScriptStep::Navigate { path: "/".to_string() }),
            (
                6,
                ScriptStep::TypePageText {
                    instance: 0,
                    target: 0,
                    text: "sarah-secret".to_string(),
                },
            ),
            (10, ScriptStep::ClickPage { instance: 0, target: 1 }),
        ],
        18,
    );
    assert_eq!(
        state_of(&evidence, "error").as_deref(),
        Some("sarah-secret"),
        "the typed value reaches the login-shaped page model: {evidence}"
    );
}
