//! PLAN-980 MIN-A-UI 桌面窗口 exe：Node 源 → AV→ui980 FFI 实际 UI 更新 →
//! Iced 真窗；typed 事件脚本（0→1→0→0 / 两实例 2:1 / close-reopen-late）经
//! tick 受控点回 AV 重放；证据 JSON 收口后自动退出（窗口单例纪律）。
//!
//! 用法：ace_node_desktop_window.exe --source <app.at> --evidence <out.json>
//!   [--instances 2] [--hold-ms 8000] [--min-frames 4]
//!   [--file-root <directory>] [--file-writes <create,copy,rename,delete>]
//!   [--sqlite-db <path>]（PLAN-113 T-03：安装真实 SQLite 宿主桥）
//!   [--script "3:click:0:2,5:click:0:2,7:click:1:2,9:close,11:late,13:reopen"]
//!   （脚本语法 tick:动作[:实例:目标]；动作 click/type/send/close/late/reopen；
//!   send 为 tick:send:实例:消息:数值。）
//!   [--project <app.at> [--app-id <id> --media-root <directory>]]
//!   （多单元应用：入口与 `src/front` 兄弟单元经产品单元构建进 AGE 包面；
//!   给 `--media-root` 时同时起真实 back proxy 的原生 media 路由——
//!   `/api/media/scan` 与 HTTP 206 的 `/api/media/stream/:id`——并把前端源里的
//!   相对 `/api/…` 地址在内存态前缀化，语料文件不动。）

use auto_lang_core::file_session::FileWritePermissions;
use auto_ui_runtime::ui::ace_node_desktop::{
    install_bridge, AceNodeDesktopWindow, NodeDesktopBridge, PenPhase, ScriptStep, SendValue,
};
#[cfg(feature = "mpv-widget")]
use auto_ui_runtime::ui::mpv::VideoHostCommand;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

fn main() {
    auto_lang_core::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();

    let mut source: Option<String> = None;
    let mut evidence_path: Option<String> = None;
    let mut instances: usize = 2;
    let mut hold_ms: u64 = 8000;
    let mut min_frames: usize = 4;
    let mut script_spec: Option<String> = None;
    // PLAN-980 ④-A #2b：AGE 包闭包输入（多单元 + 入口）——与 --source 二选一。
    let mut package_spec: Option<String> = None;
    let mut package_entry: Option<String> = None;
    // PLAN-116 T-03：多单元应用的产品路径入口，及其后端供给。
    let mut project_app: Option<String> = None;
    let mut stream_routes: Vec<Option<String>> = Vec::new();
    let mut app_id: Option<String> = None;
    let mut media_root: Option<String> = None;
    // PLAN-110：直接指向一个已运行的 HTTP 后端（不经过 back_proxy）——把源里
    // `"/api/…"` 字面量前缀化为 `<origin>/api/…`，用于 AV 真实端点证据。
    let mut back_origin: Option<String> = None;
    let mut file_root: Option<String> = None;
    let mut file_writes = FileWritePermissions::default();
    // PLAN-113 T-03：真实 SQLite 宿主桥（V-03 opt-in；证据入 bridge evidence）。
    let mut sqlite_db: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--source" => source = args.next(),
            "--evidence" => evidence_path = args.next(),
            "--instances" => instances = args.next().and_then(|v| v.parse().ok()).unwrap_or(2),
            "--hold-ms" => hold_ms = args.next().and_then(|v| v.parse().ok()).unwrap_or(8000),
            "--min-frames" => min_frames = args.next().and_then(|v| v.parse().ok()).unwrap_or(4),
            "--script" => script_spec = args.next(),
            "--package" => package_spec = args.next(),
            "--entry" => package_entry = args.next(),
            "--project" => project_app = args.next(),
            // PLAN-110（Q8）：`变体=根消息`，把一个流变体改派到指定的根消息（可重复）。
            "--stream-route" => stream_routes.push(args.next()),
            "--app-id" => app_id = args.next(),
            "--media-root" => media_root = args.next(),
            "--back-origin" => back_origin = args.next(),
            "--file-root" => file_root = Some(args.next().expect("--file-root <directory>")),
            "--sqlite-db" => sqlite_db = Some(args.next().expect("--sqlite-db <path>")),
            "--file-writes" => {
                let value = args.next().expect("--file-writes <create,copy,rename,delete>");
                file_writes = value.parse().unwrap_or_else(|error| {
                    eprintln!("ace_node_desktop_window: {error}");
                    std::process::exit(2);
                });
            }
            "--prep-only" => {
                // 预构建档：注册 provider（构建/命中缓存）后即退出——排窗前的
                // 准备阶段，不真开窗。
                auto_ui_runtime::ui::ace_node_desktop::ensure_ui980_provider()
                    .expect("ui980 provider prep");
                return;
            }
            other => {
                eprintln!("ace_node_desktop_window: unknown arg `{other}`");
                std::process::exit(2);
            }
        }
    }
    let evidence_path = evidence_path.expect("--evidence <out.json> is required");
    // The back proxy outlives the window: the program's media requests keep
    // being answered for as long as the session is open.
    let mut media_proxy = None;
    let mut bridge = if let Some(app) = &project_app {
        let rewrite: Box<dyn Fn(&str) -> String + Sync> = if let Some(origin) = &back_origin {
            let origin = origin.trim_end_matches('/').to_string();
            Box::new(move |source| {
                source
                    .replace("\"/api/", &format!("\"{origin}/api/"))
                    .replace("'/api/", &format!("'{origin}/api/"))
                    // PLAN-1146: an app whose calls go through the generated checked
                    // backend binding addresses it as `auto:back:`; point that at the
                    // real backend too.
                    .replace("\"auto:back:/api/", &format!("\"{origin}/api/"))
            })
        } else { match (&media_root, &app_id) {
            (Some(root), Some(id)) => {
                let proxy = auto_ui_runtime::back_proxy::start(auto_ui_runtime::back_proxy::BackProxyConfig {
                    lazy_sessions: false,
                    port: 0,
                    sessions: Vec::new(),
                    native_media: vec![auto_ui_runtime::back_proxy::NativeMediaApp {
                        app_id: id.clone(),
                        media_root: Some(root.clone()),
                    }],
                    native_photos: Vec::new(),
                })
                .unwrap_or_else(|error| {
                    eprintln!("ace_node_desktop_window: back proxy start failed: {error}");
                    std::process::exit(10);
                });
                // The rewrite adds the `/apps/{id}` segment itself, so it
                // takes the origin only: a base that already carries the
                // sub-prefix would double it and the proxy would answer 404.
                let origin = format!("http://127.0.0.1:{}", proxy.port);
                eprintln!(
                    "ace_node_desktop_window: media backend for `{id}` at {} (media root {root})",
                    proxy.base_url_for(id)
                );
                media_proxy = Some(proxy);
                Box::new(move |source| auto_lang_core::back_prefix::prefix_api_url_literals(source, &origin, id))
            }
            // A back end without a declared media root, or no back end at all.
            _ => Box::new(|source| source.to_string()),
        }};
        match NodeDesktopBridge::load_app(std::path::Path::new(app), instances, rewrite.as_ref()) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("ace_node_desktop_window: project load failed: {e}");
                std::process::exit(4);
            }
        }
    } else if let Some(spec) = &package_spec {
        // --package "app::main=<path>; util::steps=<path>" --entry app::main
        let entry = package_entry.expect("--entry <pkg::module> is required with --package");
        let mut units = Vec::new();
        for item in spec.split(';') {
            let Some((key, path)) = item.trim().split_once('=') else {
                eprintln!("ace_node_desktop_window: bad --package item {item}");
                std::process::exit(2);
            };
            let Some((pkg, id)) = key.trim().split_once("::") else {
                eprintln!("ace_node_desktop_window: package unit key must be pkg::module: {key}");
                std::process::exit(2);
            };
            let src = match std::fs::read_to_string(path.trim()) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ace_node_desktop_window: read unit {key} failed: {e}");
                    std::process::exit(3);
                }
            };
            units.push(ace_core::source::packages::PackageModuleInput {
                package: pkg.trim().to_string(),
                version: "1.0.0".to_string(),
                id: id.trim().to_string(),
                source: src,
                provider: None,
            });
        }
        match NodeDesktopBridge::load_package(units, &entry, instances) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("ace_node_desktop_window: package load failed: {e}");
                std::process::exit(4);
            }
        }
    } else {
        let source_path = source.expect("--source <app.at> is required (or --package)");
        let src = match std::fs::read_to_string(&source_path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("ace_node_desktop_window: read source failed: {e}");
                std::process::exit(3);
            }
        };
        // PLAN-105 T-02：真实工程源（带 `use`/依赖样式/类型化列表数据字段）先过
        // 组件面源准备（工程根=最近的 `pac.at` 祖先）；无 `pac.at` 的源原样装载
        // （104 的简单源行为不变）。
        let prepared = if auto_lang_core::use_scanner::scan_use_statements(&src)
            .iter().any(|import| import.module == "back.api")
        {
            // Checked backend imports bind to the authored contract in the
            // package loader. Component preparation removes those imports.
            src
        } else {
            std::path::Path::new(&source_path)
            .ancestors()
            .find(|p| p.join("pac.at").is_file())
            .map(|root| {
                auto_ui_runtime::ui::ace_source_prep::prepare_component_source(root, &src)
                    .map(|p| p.source)
                    .unwrap_or_else(|_| src.clone())
            })
            .unwrap_or(src)
        };
        let bridge = if sqlite_db.is_some() {
            NodeDesktopBridge::load_sqlite_component(&prepared, &source_path, instances)
        } else {
            NodeDesktopBridge::load(&prepared, &source_path, instances)
        };
        match bridge {
            Ok(b) => b,
            Err(e) => {
                eprintln!("ace_node_desktop_window: load failed: {e}");
                std::process::exit(4);
            }
        }
    };
    if let Some(spec) = &script_spec {
        bridge.install_script(parse_script(spec));
    }
    if let Some(db) = &sqlite_db {
        let bridge_sqlite = auto_ui_runtime::ui::ace_sqlite_bridge::SqliteHostBridge::open(
            std::path::Path::new(db),
        )
        .unwrap_or_else(|e| {
            eprintln!("ace_node_desktop_window: sqlite bridge install failed: {e}");
            std::process::exit(9);
        });
        bridge.install_sqlite_bridge(bridge_sqlite);
    }
    let opened = match &file_root {
        Some(root) => bridge.open_with_file_access(std::path::Path::new(root), file_writes),
        None => bridge.open(),
    };
    if let Err(e) = opened {
        eprintln!("ace_node_desktop_window: open failed: {e}");
        std::process::exit(5);
    }
    let mut bridge = bridge;
    // PLAN-110（Q8）：有真后端时订阅它的 `~Stream` 端点（SSE），事件按变体派发给根消息。
    if let (Some(app), Some(origin)) = (&project_app, &back_origin) {
        if let Some(root) = std::path::Path::new(app).ancestors().find(|p| p.join("pac.at").is_file()) {
            let endpoints = auto_ui_compiler::ui_gen::api::resolve_stream_endpoints_for_project(&root.to_string_lossy());
            // 一条参数里可写多段（逗号分隔），也可重复给参数。
            let overrides: Vec<(String, String)> = stream_routes
                .iter()
                .flatten()
                .flat_map(|spec| spec.split(','))
                .filter_map(|spec| spec.split_once('=').map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned())))
                .collect();
            bridge.subscribe_streams(origin.trim_end_matches('/'), &endpoints, &overrides);
        }
    }
    install_bridge(bridge);

    // Observe the window thread's progress and preserve the snapshot on timeout.
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_millis(hold_ms.max(1000));
        let (completed, app_exit) = loop {
            // PLAN-120（T-05）：受检 `Process.exit` 的退出请求——provider 记录
            // 了应用请求的退出码；窗口宿主在此把它变成真实的进程退出，否则
            // 041 的 `.ActQuit` 只是记一条日志（T-01「退出进程结束」无观测）。
            let requested = auto_ui_runtime::ui::ace_widget_host::requested_exit_code();
            if let Some(code) = requested {
                break (true, Some(code));
            }
            let settled = auto_ui_runtime::ui::ace_node_desktop::with_bridge(|bridge| {
                bridge.script_settled()
            })
            .unwrap_or(false);
            let frames =
                auto_ui_runtime::ui::ace_node_desktop::NODE_DESKTOP_FRAMES.load(Ordering::Relaxed);
            if settled && frames >= min_frames {
                break (true, None);
            }
            if Instant::now() >= deadline {
                eprintln!(
                    "ace_node_desktop_window: deadline reached (frames={frames}/{min_frames}, script_settled={settled})"
                );
                break (false, None);
            }
            std::thread::sleep(Duration::from_millis(40));
        };
        let mut json = auto_ui_runtime::ui::ace_node_desktop::with_bridge(|b| b.evidence())
            .unwrap_or_else(|| serde_json::json!({"error": "bridge gone"}));
        if let Some(code) = app_exit {
            if let Some(object) = json.as_object_mut() {
                object.insert("app_exit_code".into(), serde_json::json!(code));
            }
        }
        if let Err(error) = std::fs::write(&evidence_path, serde_json::to_string_pretty(&json).unwrap()) {
            eprintln!("ace_node_desktop_window: writing evidence `{evidence_path}` failed: {error}");
            std::process::exit(8);
        }
        std::process::exit(match (completed, app_exit) {
            (true, Some(code)) => code,
            (true, None) => 0,
            (false, _) => 6,
        });
    });

    match auto_ui_runtime::ui::iced::run_app::<AceNodeDesktopWindow>() {
        Ok(()) => eprintln!("ace_node_desktop_window: window closed before verification completed"),
        Err(e) => eprintln!("ace_node_desktop_window: window run failed: {e:?}"),
    }
    std::process::exit(7);
}

fn parse_script(spec: &str) -> Vec<(usize, ScriptStep)> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let mut fields = part.split(':');
        let Some(tick) = fields.next().and_then(|t| t.parse::<usize>().ok()) else {
            eprintln!("ace_node_desktop_window: bad script entry `{part}`");
            std::process::exit(2);
        };
        let action = fields.next().unwrap_or("");
        let step = match action {
            // PLAN-120（T-15）：受检编辑器的内容变化（同 Iced 编辑器的
            // `on_change`）：tick:edit:实例:目标。
            "edit" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let target = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                ScriptStep::Edit { instance, target }
            }
            "click" | "pageclick" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let target = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                if action == "pageclick" {
                    ScriptStep::ClickPage { instance, target }
                } else {
                    ScriptStep::Click { instance, target }
                }
            }
            // B-AV U01：键入事件——tick:type:实例:目标:文本（文本=余段，
            // 不含逗号；中文可用）。
            "type" | "pagetype" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let target = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let text = fields.collect::<Vec<_>>().join(":");
                if action == "pagetype" {
                    ScriptStep::TypePageText {
                        instance,
                        target,
                        text,
                    }
                } else {
                    ScriptStep::TypeText {
                        instance,
                        target,
                        text,
                    }
                }
            }
            // PLAN-118：画布 tap——tick:tap:实例:目标:x:y（场景 hit_test
            // → onhit 载荷；与渲染层同一条命中函数）。
            "tap" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let target = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let x = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                let y = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                ScriptStep::Tap { instance, target, x, y }
            }
            // PLAN-118：画布笔事件——tick:pen:实例:目标:x:y:阶段(start|move|end)。
            "pen" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let target = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let x = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                let y = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                let phase = match fields.next().unwrap_or("move") {
                    "start" => PenPhase::Start,
                    "end" => PenPhase::End,
                    "move" => PenPhase::Move,
                    other => {
                        eprintln!("ace_node_desktop_window: unknown pen phase `{other}`");
                        std::process::exit(2);
                    }
                };
                ScriptStep::Pen { instance, target, x, y, phase }
            }
            // PLAN-116 T-03：typed 宿主事件——tick:send:实例:消息:数值（带小数点
            // 按 float 载荷，否则按 int）。
            "send" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let message = fields.next().unwrap_or("").to_owned();
                // 值位可以含 `:`（JSON 载荷），所以余下各段重新拼回。
                let payload: Vec<&str> = fields.collect();
                if payload.is_empty() {
                    eprintln!("ace_node_desktop_window: bad script entry `{part}`: send needs a value");
                    std::process::exit(2);
                }
                let payload = payload.join(":");
                // PLAN-120（T-15）：数值位解析不出数时按**文本载荷**理解
                // （树节点消息是 `str`；`send:0:TreeSelect:src/main.at`）；
                // `%XX` 转义可承载 JSON（`send:0:SaveAccepted:%7B…%7D`）。
                let value = match payload.parse::<f64>() {
                    Ok(value) if payload.contains('.') => SendValue::Float(value),
                    Ok(value) => SendValue::Int(value as i64),
                    Err(_) => SendValue::Text(percent_decode(&payload)),
                };
                ScriptStep::Send { instance, message, value }
            }
            // PLAN-115: tick:media:<playpause|seek:<seconds>|mute> — operate the native
            // <video controls> bar (same channel as a real click).
            #[cfg(feature = "mpv-widget")]
            "media" => {
                let control = fields.next().unwrap_or("");
                let seconds = fields.next();
                let command = match control {
                    "playpause" => VideoHostCommand::TogglePause,
                    "mute" => VideoHostCommand::ToggleMute,
                    "seek" => VideoHostCommand::Seek(seconds.unwrap_or("").parse().unwrap_or_else(|_| {
                        eprintln!("ace_node_desktop_window: media seek needs a number of seconds");
                        std::process::exit(2);
                    })),
                    other => {
                        eprintln!("ace_node_desktop_window: unknown media action `{other}`");
                        std::process::exit(2);
                    }
                };
                ScriptStep::Media { command }
            }
            // PLAN-131：按序号激活 widget tree 控件——tick:control:实例:序号。
            "control" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let Some(index) = fields.next().and_then(|v| v.parse::<usize>().ok()) else {
                    eprintln!("ace_node_desktop_window: control needs an index: tick:control:instance:index");
                    std::process::exit(2);
                };
                ScriptStep::Control { instance, index }
            }
            // PLAN-131 P5：向第 N 个输入控件键入——tick:typecontrol:实例:序号:文本。
            "typecontrol" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let Some(index) = fields.next().and_then(|v| v.parse::<usize>().ok()) else {
                    eprintln!("ace_node_desktop_window: typecontrol needs an index and text");
                    std::process::exit(2);
                };
                let text = fields.collect::<Vec<_>>().join(":");
                ScriptStep::TypeControl { instance, index, text }
            }
            "navigate" => ScriptStep::Navigate { path: fields.collect::<Vec<_>>().join(":") },
            "close" => ScriptStep::Close,
            "reopen" => ScriptStep::Reopen,
            "late" => ScriptStep::LateClick,
            other => {
                eprintln!("ace_node_desktop_window: unknown script action `{other}`");
                std::process::exit(2);
            }
        };
        out.push((tick, step));
    }
    out
}
/// PLAN-120（T-15）：脚本值位的 `%XX` 转义解码（UTF-8 字节序列）。
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(byte) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

