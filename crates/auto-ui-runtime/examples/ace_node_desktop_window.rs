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

use auto_host_runtime::file_session::FileWritePermissions;
use auto_ui_runtime::ui::ace_node_desktop::{
    install_bridge, AceNodeDesktopWindow, NodeDesktopBridge, PenPhase, ScriptStep, SendValue,
};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

// The example bypasses auto-ui-tools. Register the same checked in-process
// provider before opening the session, and retain the guard for the window.
fn prepare_source_backend(
    entry: &std::path::Path,
) -> Result<Option<auto_ui_runtime::native_proxy::CheckedRustBackend>, String> {
    let Some(root) = entry.ancestors().find(|dir| dir.join("pac.at").is_file()) else {
        return Ok(None);
    };
    let Some(api) = auto_ace_config::config::resolve_back_api(root) else {
        return Ok(None);
    };
    let descriptor = auto_project_model::parse_file(&root.join("pac.at"))
        .map_err(|err| format!("read project manifest: {err}"))?;
    if let Some(prop) = descriptor.raw_props.iter().rfind(|p| p.key == "desktop_api") {
        return match prop.value.as_ref() {
            Some(auto_val::Value::Str(value)) if value.as_str() == "av" => Ok(None),
            _ => Err(format!("invalid desktop_api at line {}", prop.line)),
        };
    }
    if descriptor.runtime.api.as_deref() != Some("rust") {
        return Ok(None);
    }
    let artifact = auto_web::api_gen::prepare_merged_backend(root)
        .map_err(|err| format!("prepare Rust backend: {err}"))?;
    auto_ui_runtime::native_proxy::register_checked_rust_backend(&api, artifact).map(Some)
}

fn main() {
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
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
    let mut app_id: Option<String> = None;
    let mut media_root: Option<String> = None;
    let mut file_root: Option<String> = None;
    let mut file_writes = FileWritePermissions::default();
    // PLAN-113 T-03：真实 SQLite 宿主桥（V-03 opt-in；证据入 bridge evidence）。
    let mut sqlite_db: Option<String> = None;
    // PLAN-132：对拍用的主题输入（light/dark/system）与强调色预设名；不给出时
    // 保持此前的默认（线程局部默认档），与 `run_node_desktop_window` 同一安装顺序。
    let mut theme: Option<String> = None;
    let mut accent: Option<String> = None;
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
            "--app-id" => app_id = args.next(),
            "--media-root" => media_root = args.next(),
            "--file-root" => file_root = Some(args.next().expect("--file-root <directory>")),
            "--sqlite-db" => sqlite_db = Some(args.next().expect("--sqlite-db <path>")),
            "--file-writes" => {
                let value = args.next().expect("--file-writes <create,copy,rename,delete>");
                file_writes = value.parse().unwrap_or_else(|error| {
                    eprintln!("ace_node_desktop_window: {error}");
                    std::process::exit(2);
                });
            }
            "--theme" => theme = args.next(),
            "--accent" => accent = args.next(),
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
    // PLAN-1134（T-04，AC-04）：输入到绘制采样（验收入口显式开启）。
    let mut wm_null_probe = None;
    if std::env::var("PLAN1134_AC04_SAMPLING").as_deref() == Ok("1") {
        auto_ui_runtime::ui::ace_node_desktop::enable_input_draw_sampling();
        wm_null_probe = Some(spawn_wm_null_probe());
    }
    // PLAN-1134（T-04，AC-04）：split 拓扑——起受检 back proxy 并发布回环基址，
    // 桌面桥据此不挂进程内会话（与启动器 `prepare_checked_back_topology` 同一
    // 开关；验收 example 不经 auto-ui-tools，故在此就位）。
    let mut _split_proxy = None;
    if std::env::var("AUTO_UI_BACK_TOPOLOGY").as_deref() == Ok("split") {
        let project = project_app
            .as_ref()
            .and_then(|app| std::path::Path::new(app).parent().and_then(|front| front.parent()))
            .expect("split topology needs a project directory above the entry");
        let api = auto_ace_config::config::resolve_back_api(project)
            .expect("split topology requires src/back/api.at");
        let proxy = auto_ui_runtime::native_proxy::start(auto_ui_runtime::native_proxy::BackProxyConfig {
            sessions: vec![auto_ui_runtime::native_proxy::SessionSpec {
                app_id: "checked-desktop".into(),
                back_entry: api,
            }],
            // PLAN-1135: gallery window reads and photo bytes share one proxy.
            native_photos: vec![auto_ui_runtime::native_proxy::NativePhotoApp {
                app_id: "checked-desktop".into(),
                photo_root: None,
            }],
            ..Default::default()
        })
        .expect("checked native proxy starts");
        let base = format!("http://127.0.0.1:{}/apps/checked-desktop", proxy.port);
        std::env::set_var(
            auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV,
            &base,
        );
        eprintln!("[ace-desktop] topology: split (loopback {base})");
        _split_proxy = Some(proxy);
    } else {
        std::env::remove_var(auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV);
        // PLAN-1135: gallery window reads register under the checked session's
        // application identity (root from AUTO_PHOTO_ROOT).
        auto_ui_runtime::native_proxy::register_checked_photos("checked-desktop", None, "");
        eprintln!("[ace-desktop] topology: merged (in-process backend, zero TCP)");
    }
    // The native proxy outlives the window: the program's media requests keep
    // being answered for as long as the session is open.
    let mut media_proxy = None;
    let mut _source_backend = None;
    let mut bridge = if let Some(app) = &project_app {
        let rewrite: Box<dyn Fn(&str) -> String + Sync> = match (&media_root, &app_id) {
            (Some(root), Some(id)) => {
                let proxy = auto_ui_runtime::native_proxy::start(auto_ui_runtime::native_proxy::BackProxyConfig {
                    lazy_sessions: false,
                    port: 0,
                    sessions: Vec::new(),
                    native_media: vec![auto_ui_runtime::native_proxy::NativeMediaApp {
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
                Box::new(move |source| auto_host_runtime::back_prefix::prefix_api_url_literals(source, &origin, id))
            }
            // PLAN-1153: under the split topology the relative `/api/…` literals
            // point at the checked back proxy that this process just started
            // (018's own `src/back/api.at`).
            _ if std::env::var(auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV).is_ok() => {
                let base = std::env::var(auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV)
                    .unwrap_or_default()
                    .trim_end_matches('/')
                    .to_string();
                Box::new(move |source| {
                    source
                        .replace("\"/api/", &format!("\"{base}/api/"))
                        .replace("'/api/", &format!("'{base}/api/"))
                })
            }
            // A back end without a declared media root, or no back end at all.
            _ => Box::new(|source| source.to_string()),
        };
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
        let prepared = if auto_ui_runtime::ui::ace_source_prep::source_imports_app_backend(
            std::path::Path::new(&source_path),
            &src,
        )
        .unwrap_or_else(|err| {
            eprintln!("ace_node_desktop_window: {err}");
            std::process::exit(4);
        }) {
            _source_backend = prepare_source_backend(std::path::Path::new(&source_path))
                .unwrap_or_else(|err| {
                    eprintln!("ace_node_desktop_window: {err}");
                    std::process::exit(4);
                });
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
    if bridge.needs_todo_service() {
        if let Some(project) = project_app
            .as_ref()
            .and_then(|app| {
                std::path::Path::new(app)
                    .ancestors()
                    .find(|dir| dir.join("src/back/api.at").is_file())
            })
        {
            use ase_m0::todo_service::{RealmId, ServiceBinding, TODO_APP, TODO_VERSION};
            use ase_m0::{Registry, RegistryApp};
            let registry = Registry {
                dir: project.to_path_buf(),
                apps: vec![RegistryApp {
                    identity: TODO_APP.into(),
                    version: TODO_VERSION.into(),
                    package: "todo".into(),
                    root: "src/back".into(),
                    entry: "api".into(),
                    sources: vec!["api.at".into(), "db.at".into()],
                    capabilities: Vec::new(),
                }],
            };
            let code_root = std::env::temp_dir()
                .join(format!("ace-desktop-todo-code-{}", std::process::id()));
            let service = ServiceBinding::new(registry, code_root);
            if let Err(e) = bridge.install_todo_service(service, RealmId(1)) {
                eprintln!("ace_node_desktop_window: todo service install failed: {e}");
                std::process::exit(9);
            }
        }
    }
    let opened = match &file_root {
        Some(root) => bridge.open_with_file_access(std::path::Path::new(root), file_writes),
        None => bridge.open(),
    };
    if let Err(e) = opened {
        eprintln!("ace_node_desktop_window: open failed: {e}");
        std::process::exit(5);
    }
    install_bridge(bridge);

    // Observe the window thread's progress and preserve the snapshot on timeout.
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_millis(hold_ms.max(1000));
        let completed = loop {
            let settled = auto_ui_runtime::ui::ace_node_desktop::with_bridge(|bridge| {
                bridge.script_settled()
            })
            .unwrap_or(false);
            let frames =
                auto_ui_runtime::ui::ace_node_desktop::NODE_DESKTOP_FRAMES.load(Ordering::Relaxed);
            if settled && frames >= min_frames {
                break true;
            }
            if Instant::now() >= deadline {
                eprintln!(
                    "ace_node_desktop_window: deadline reached (frames={frames}/{min_frames}, script_settled={settled})"
                );
                break false;
            }
            std::thread::sleep(Duration::from_millis(40));
        };
        // PLAN-1134（T-04）：最后一个输入被消费后，它那一帧的绘制结账还在路上
        // ——多等几拍再取证据，免得末样本被截掉。
        if completed {
            std::thread::sleep(Duration::from_millis(750));
        }
        let mut json = auto_ui_runtime::ui::ace_node_desktop::with_bridge(|b| b.evidence())
            .unwrap_or_else(|| serde_json::json!({"error": "bridge gone"}));
        // PLAN-1134（D-1134-07）：完成唤醒计数与步进周期——"空闲 → 完成 → 呈现"的
        // 证据面（周期被 `AUTO_UI_TICK_INTERVAL_MS` 调大时，远快于周期的结算只能
        // 来自完成唤醒，而不是计时器步进）。
        if let Some(object) = json.as_object_mut() {
            object.insert(
                "backend_wakes".into(),
                serde_json::json!(auto_ui_runtime::ui::ace_node_desktop::backend_wake_count()),
            );
            let (views, view_micros, view_max) =
                auto_ui_runtime::ui::ace_node_desktop::ui_view_stats();
            object.insert(
                "view_ms".into(),
                serde_json::json!({
                    "count": views,
                    "avg": if views == 0 { 0.0 } else { view_micros as f64 / 1000.0 / views as f64 },
                    "max": view_max as f64 / 1000.0,
                }),
            );
            object.insert(
                "tick_interval_ms".into(),
                serde_json::json!(
                    auto_ui_runtime::ui::ace_node_desktop::tick_interval_override_ms().unwrap_or(20)
                ),
            );
        }
        // PLAN-1134（T-04，AC-04）：把输入到绘制样本一并落进证据 JSON。
        if auto_ui_runtime::ui::ace_node_desktop::input_draw_sampling_on() {
            let raw = auto_ui_runtime::ui::ace_node_desktop::take_input_draw_samples();
            let mut latched: Vec<f64> =
                raw.iter().filter(|(_, latch)| *latch).map(|(ms, _)| *ms).collect();
            let all: Vec<f64> = raw.iter().map(|(ms, _)| *ms).collect();
            latched.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let p95_of = |values: &[f64]| -> Option<f64> {
                if values.is_empty() {
                    return None;
                }
                let index = ((values.len() as f64) * 0.95).ceil() as usize;
                values.get(index.saturating_sub(1)).copied()
            };
            if let Some(probe) = &wm_null_probe {
                let stats = probe.lock().unwrap();
                if let Some(object) = json.as_object_mut() {
                    object.insert(
                        "wm_null_probe".into(),
                        serde_json::json!({
                            "timeout_ms": WM_NULL_TIMEOUT_MS,
                            "sent": stats.sent,
                            "timeouts": stats.timeouts,
                            "max_ms": stats.max_ms,
                            "timeout_offsets_ms": stats.timeout_offsets_ms,
                            "timeout_diagnostics": stats.timeout_diagnostics,
                            "latencies_ms": stats.latencies_ms,
                        }),
                    );
                }
            }
            if let Some(object) = json.as_object_mut() {
                object.insert(
                    "input_to_draw_ms".into(),
                    serde_json::json!({
                        "samples_all": all,
                        "samples_latched": latched,
                        "count_all": raw.len(),
                        "count_latched": latched.len(),
                        "p95_latched": p95_of(&latched),
                        "max_latched": latched.last().copied(),
                        "p95_all": p95_of(&all),
                    }),
                );
            }
        }
        if let Err(error) = std::fs::write(&evidence_path, serde_json::to_string_pretty(&json).unwrap()) {
            eprintln!("ace_node_desktop_window: writing evidence `{evidence_path}` failed: {error}");
            std::process::exit(8);
        }
        std::process::exit(if completed { 0 } else { 6 });
    });

    let appearance = Appearance::install(theme.as_deref(), accent.as_deref());
    let run = auto_ui_runtime::ui::iced::renderer::run_app_with_theme::<AceNodeDesktopWindow>(
        auto_ui_runtime::ui::iced::renderer::shadcn_theme(appearance.dark),
    );
    appearance.restore();
    match run {
        Ok(()) => eprintln!("ace_node_desktop_window: window closed before verification completed"),
        Err(e) => eprintln!("ace_node_desktop_window: window run failed: {e:?}"),
    }
    std::process::exit(7);
}

/// PLAN-1134（T-04，AC-04）：`WM_NULL` 探测——跨线程向宿主窗发 `WM_NULL`
/// （`SendMessageTimeoutW`，超时 250 ms）。消息泵若被在途工作卡住，探测即超时；
/// 判据 = **零超时**。
const WM_NULL_TIMEOUT_MS: u32 = 250;

#[derive(Default)]
struct WmNullProbe {
    sent: u32,
    timeouts: u32,
    max_ms: f64,
    /// 每次超时相对**采样窗口起点**的毫秒偏移（负 = 首个输入之前，即窗口
    /// 启动阶段；`None` = 采样尚未开始）。判据只认窗口内的超时。
    timeout_offsets_ms: Vec<Option<f64>>,
    /// 每次超时瞬间的 UI 线程定位（偏移毫秒、是否在 `step()` 内、距上次建帧毫秒）。
    timeout_diagnostics: Vec<(Option<f64>, bool, bool, Option<f64>)>,
    /// 每次探测的往返毫秒（D-1134-01 判据辅助：看清是"偶发长尾"还是"普遍慢"）。
    latencies_ms: Vec<f64>,
}

#[cfg(windows)]
fn spawn_wm_null_probe() -> std::sync::Arc<std::sync::Mutex<WmNullProbe>> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, SendMessageTimeoutW, SMTO_BLOCK,
        WM_NULL,
    };
    static PROBE_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static FOUND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
    PROBE_PID.store(std::process::id(), Ordering::SeqCst);
    unsafe extern "system" fn find_own_window(hwnd: HWND, _: LPARAM) -> windows::Win32::Foundation::BOOL {
        let mut pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == PROBE_PID.load(Ordering::SeqCst) && IsWindowVisible(hwnd).as_bool() {
                FOUND.store(hwnd.0 as isize, Ordering::SeqCst);
                return windows::Win32::Foundation::BOOL(0);
            }
        }
        windows::Win32::Foundation::BOOL(1)
    }
    let stats = std::sync::Arc::new(std::sync::Mutex::new(WmNullProbe::default()));
    let sink = stats.clone();
    std::thread::spawn(move || {
        // 等窗口出现（最多 120 s）。
        let deadline = Instant::now() + Duration::from_secs(120);
        while FOUND.load(Ordering::SeqCst) == 0 {
            if Instant::now() >= deadline {
                return;
            }
            unsafe {
                let _ = EnumWindows(Some(find_own_window), LPARAM(0));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let hwnd = HWND(FOUND.load(Ordering::SeqCst) as *mut _);
        loop {
            let started = Instant::now();
            unsafe {
                let _ = SendMessageTimeoutW(
                    hwnd,
                    WM_NULL,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                    SMTO_BLOCK,
                    WM_NULL_TIMEOUT_MS,
                    None,
                );
            }
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            let mut guard = sink.lock().unwrap();
            guard.sent += 1;
            guard.latencies_ms.push(ms);
            if ms >= WM_NULL_TIMEOUT_MS as f64 {
                guard.timeouts += 1;
                let offset = auto_ui_runtime::ui::ace_node_desktop::sampling_started()
                    .map(|started| started.elapsed().as_secs_f64() * 1000.0);
                let in_step = auto_ui_runtime::ui::ace_node_desktop::ui_step_in_progress();
                let in_view = auto_ui_runtime::ui::ace_node_desktop::ui_view_in_progress();
                let since_draw = auto_ui_runtime::ui::ace_node_desktop::ms_since_last_draw();
                guard.timeout_offsets_ms.push(offset);
                guard.timeout_diagnostics.push((offset, in_step, in_view, since_draw));
            }
            if ms > guard.max_ms {
                guard.max_ms = ms;
            }
            drop(guard);
            std::thread::sleep(Duration::from_millis(25));
        }
    });
    stats
}

#[cfg(not(windows))]
fn spawn_wm_null_probe() -> std::sync::Arc<std::sync::Mutex<WmNullProbe>> {
    std::sync::Arc::new(std::sync::Mutex::new(WmNullProbe::default()))
}

/// PLAN-132：按产品入口 `run_node_desktop_window` 的同一顺序安装主题模式与
/// 强调色（线程局部），窗口退出后恢复。
struct Appearance {
    previous_dark: bool,
    previous_accent: String,
    dark: bool,
}

impl Appearance {
    fn install(theme: Option<&str>, accent: Option<&str>) -> Self {
        use auto_ui_compiler::style::theme::{
            accent_name, dark_mode, set_accent_name, set_dark_mode, theme_pref_from_env,
        };
        let previous_dark = dark_mode();
        let previous_accent = accent_name();
        let theme = theme.map(str::to_owned).unwrap_or_else(|| theme_pref_from_env().to_owned());
        let dark = match theme.as_str() {
            "light" => false,
            "system" => auto_ui_runtime::ui::system_theme::system_prefers_dark().unwrap_or(previous_dark),
            _ => true,
        };
        set_dark_mode(dark);
        if let Some(accent) = accent {
            set_accent_name(accent);
        }
        Self { previous_dark, previous_accent, dark }
    }

    fn restore(self) {
        use auto_ui_compiler::style::theme::{set_accent_name, set_dark_mode};
        set_dark_mode(self.previous_dark);
        set_accent_name(&self.previous_accent);
    }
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
            // PLAN-1134（AC-04）：按消息名点击——目标编号随帧重排时用它驱动多帧流程。
            "clickmsg" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let message = fields.collect::<Vec<_>>().join(":");
                if message.is_empty() {
                    eprintln!("ace_node_desktop_window: clickmsg needs a message name");
                    std::process::exit(2);
                }
                ScriptStep::ClickMessage { instance, message }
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
                    ScriptStep::TypePageText { instance, target, text }
                } else {
                    ScriptStep::TypeText { instance, target, text }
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
            // PLAN-116 T-03 / PLAN-144 / PLAN-120：typed 宿主事件——tick:send:实例:消息[:值]
            // （省略值位或空串按零参 SendValue::Unit；数值按 int/float，其余按 SendValue::Text）。
            "send" => {
                let instance = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let message = fields.next().unwrap_or("").to_owned();
                let rest = fields.collect::<Vec<_>>().join(":");
                let value = if rest.is_empty() {
                    SendValue::Unit
                } else {
                    match rest.parse::<f64>() {
                        Ok(value) if rest.contains('.') => SendValue::Float(value),
                        Ok(value) => SendValue::Int(value as i64),
                        Err(_) => SendValue::Text(rest),
                    }
                };
                ScriptStep::Send { instance, message, value }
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
