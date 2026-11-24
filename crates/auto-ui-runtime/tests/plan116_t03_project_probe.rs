//! PLAN-116 T-03 诊断入口：不开窗，按**产品路径**装载并打开一个多单元应用
//! （`NodeDesktopBridge::load_app` + 相对地址前缀化），打印结果与关键模型字段。
//!
//! 用来看真窗之前的装载期与 `Init` 期缺口（装载失败、MIR 校验拒绝、会话入口陷阱）。
//! 环境变量（都未设时本用例直接返回）：
//! * `P116_APP=<app.at>`——入口文件；
//! * `P116_APP_ID=<id>`——back proxy 的应用 id（缺省 `probe`）；
//! * `P116_MEDIA_ROOT=<dir>`——给真实 back proxy 扫描的媒体根（真实路由）；
//!   未设时改用 `P116_SCAN=<json 文件>` 的前 `P116_N`（缺省 3）条作应答。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::Duration;

use auto_ui_runtime::ui::ace_node_desktop::NodeDesktopBridge;

fn backend(body: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("accept");
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer);
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    base
}

#[test]
fn plan116_t03_project_probe() {
    let Ok(app) = std::env::var("P116_APP").map(PathBuf::from) else {
        eprintln!("PROBE: set P116_APP to load a project through the product path");
        return;
    };
    ui980::require_prepared();
    let app_id = std::env::var("P116_APP_ID").unwrap_or_else(|_| "probe".into());
    // 给了媒体根就走真实 back proxy（与窗口宿主同一条路），否则用现成的扫描应答。
    let proxy = std::env::var("P116_MEDIA_ROOT").ok().map(|root| {
        auto_ui_runtime::back_proxy::start(auto_ui_runtime::back_proxy::BackProxyConfig {
            lazy_sessions: false,
            port: 0,
            sessions: Vec::new(),
            native_media: vec![auto_ui_runtime::back_proxy::NativeMediaApp {
                app_id: app_id.clone(),
                media_root: Some(root),
            }],
            native_photos: Vec::new(),
        })
        .expect("the media proxy starts")
    });
    let origin = match &proxy {
        Some(proxy) => format!("http://127.0.0.1:{}", proxy.port),
        None => {
            let real = std::fs::read_to_string(std::env::var("P116_SCAN").expect("P116_SCAN or P116_MEDIA_ROOT")).unwrap();
            let value: serde_json::Value = serde_json::from_str(&real).unwrap();
            let entries = value["entries"].as_array().unwrap();
            let count: usize = std::env::var("P116_N").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
            let body = serde_json::json!({
                "entries": &entries[..count.min(entries.len())],
                "root_missing": false,
            })
            .to_string();
            backend(body)
        }
    };
    let id = app_id.clone();
    let rewrite = move |source: &str| {
        auto_lang_core::back_prefix::prefix_api_url_literals(source, &origin, &id)
    };
    let outcome = match NodeDesktopBridge::load_app(&app, 1, &rewrite) {
        Err(error) => format!("LOAD-ERR {error}"),
        Ok(mut bridge) => match bridge.open() {
            Err(error) => format!("OPEN-ERR {error}"),
            Ok(_) => {
                let states = bridge.states(0).unwrap_or_default();
                let pick = |suffix: &str| {
                    states.iter().find(|(name, _)| name.ends_with(suffix)).map(|(_, v)| format!("{v:?}"))
                };
                let text = format!(
                    "OK item_count={:?} title={:?} duration={:?} playing={:?}",
                    pick("item_count"),
                    pick("current_title"),
                    pick("duration"),
                    pick("is_playing")
                );
                let _ = bridge.close_session();
                text
            }
        },
    };
    // 诊断是给人和日志读的；压掉空白后截断，保持 PROBE 一行一条。
    let mut text: String = outcome.chars().filter(|c| !c.is_whitespace()).collect();
    text.truncate(900);
    eprintln!("PROBE {text}");
}
