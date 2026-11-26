//! PLAN-1134（T-04，AC-04）：受检包车道上**服务拒绝**能否被 `try/catch` 收下。
//!
//! 025 的 `.ConfirmKill` 用 `kill_process(target).await` 结束进程。授权拒绝是
//! HTTP 403 + `sys.kill.permission_denied`（§5：服务拒绝走语言错误），所以
//! 示例把它放进 `try { … } catch { … }`，好在拒绝时也把对话框收尾。本文件钉住
//! 该前提：一次被拒的 Http 调用**必须**落到 `catch` 分支，而不是让整个事件
//! 以宿主级错误中止（那样 `.kill_dialog_open` 就留在了 true）。
#![cfg(all(windows, feature = "ace-bridge"))]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_package_bridge::PackageStateEngine;
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

fn unit(package: &str, id: &str, source: &str) -> PackageModuleInput {
    PackageModuleInput {
        package: package.into(),
        version: "1.0.0".into(),
        id: id.into(),
        source: source.into(),
        provider: None,
    }
}

/// 一律 403 + 稳定码的本地后端（`sys.kill.permission_denied` 的同形）。
fn refusing_backend() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            let mut bytes = Vec::new();
            let mut buffer = [0u8; 1024];
            loop {
                let read = stream.read(&mut buffer).unwrap_or(0);
                if read == 0 {
                    break;
                }
                bytes.extend_from_slice(&buffer[..read]);
                if bytes.ends_with(b"\n\r\n") || bytes.ends_with(b"\n\n") {
                    break;
                }
            }
            let body = r#"{"ok":false,"code":"sys.kill.permission_denied"}"#;
            let head = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
            let _ = stream.flush();
        }
    });
    base
}

#[test]
fn a_refused_checked_request_is_catchable_by_the_handler() {
    let base = refusing_backend();
    let store = format!(
        "store RefusalStore {{\n    model {{\n        var caught bool = false\n        var message str = \"\"\n    }}\n\n    on {{\n        \
        .Confirm -> {{\n            \
            try {{\n                \
                let reply = Http.get_json(\"{base}/api/kill\")\n                \
                .message = \"allowed\"\n            \
            }} catch {{\n                \
                .caught = true\n                \
                .message = \"refused\"\n            \
            }}\n        }}\n    }}\n}}\n"
    );
    let app = "use refusal_store: RefusalStore\nwidget App {\n    view {\n        text \"x\" {\n        }\n    }\n}\n";
    let units = vec![
        unit("app", "refusal_store", &store),
        unit("app", "main", app),
    ];
    let mut engine = PackageStateEngine::new(units, "app::main", LegacyWidgetAlias::Accept)
        .unwrap_or_else(|errors| panic!("the probe package compiles: {errors}"));
    engine.mount("a", vec![]).expect("mount");
    engine
        .dispatch("a", "St_Confirm")
        .unwrap_or_else(|error| panic!("a refused call must settle through the handler, not abort the event: {error}"));
    let states: std::collections::BTreeMap<String, AceStateValue> = engine
        .read_all("a")
        .expect("the instance is live")
        .into_iter()
        .collect();
    let flag = |name: &str| states.get(name).or_else(|| states.get(&format!("st_{name}"))).cloned();
    assert_eq!(
        flag("caught"),
        Some(AceStateValue::Bool(true)),
        "the catch branch must run: {states:?}"
    );
    assert_eq!(
        flag("message").and_then(|value| match value {
            AceStateValue::Str(text) => Some(text),
            _ => None,
        }),
        Some("refused".to_string())
    );
}