//! PLAN-815 T-05: VM 臂运行面自 auto-man `rust_ui_vm_compat` 迁入（M814-B
//! 门解除后的 T-04 残留）。依赖全部经新公开包解析：解释器执行
//! `auto_lang_core::execute_autovm_with_path`、动态 UI `auto_ui_runtime::
//! run_file_dynamic_ui`、外部后端 ABI `auto_lang_core::vm::{backend_abi,
//! host_bridge}`、renderer 事件注入 `auto_ui_runtime::ui::iced::renderer`、
//! back-proxy/画廊注册面 `crate::run_vue`。零 legacy `auto_lang` 依赖。
//!
//! 托管模式（工具宿主安装 [`crate::proc_host::RunIo`]）：iced 执行经
//! `proc_host::vm_main_hook` 交回宿主的 OS 主线程（iced 约束）；步骤
//! 边界取消收口。未安装时行为与迁移前一致（CLI 主线程直接执行）。

use std::path::{Path, PathBuf};

use auto_lang_core::file_session::FileWritePermissions;
use colored::Colorize;

use auto_val::{AutoError, AutoResult};

use crate::proc_host::{self, FlowEnd};
use crate::rust_ui::{probe_service_ready, start_api_server, stop_api_server, PacSource};

/// 旧 `auto_lang::run_file` 的同语义复刻（读文件 → UI 关键字分流）：
/// UI 入口走动态 UI 管线（iced），否则走通用解释器执行（#[api] serve
/// 检测在执行器内）。32MB 栈线程承载（扁平化 api.at+db.at+types.at 超
/// 1MB 默认栈）。
/// T-05 R2（R2-01）：内部 VM 会话执行臂的入口（bin --internal-vm-exec
/// 消费）；legacy CLI 与宿主钩子同走本口。
pub fn run_entry_file(path: &str) -> auto_lang_core::AutoResult<String> {
    auto_web::install_http_service_host_if_absent();
    // PLAN-112: VM 合并模式的结束进程授权门——必须在解释器（=VM 构造期
    // 快照宿主能力）之前按宿主策略登记。非法策略具名中止，不静默退回无门；
    // 未设置/allow-all = 迁移前无门行为逐字不变。
    auto_ui_runtime::vm_sys_kill::install_vm_sys_kill_gate_from_env().map_err(|error| {
        auto_lang_core::error::AutoError::Msg(format!("sys kill policy: {error}"))
    })?;
    let launch = auto_lang_core::vm::host_capabilities::http_service::current_http_service_launch();
    let code = std::fs::read_to_string(path).map_err(|e| format!("Failed to read file: {}", e))?;
    if auto_ui_runtime::has_ui_keywords(&code) {
        return execute_vm_entry(&code, Some(path));
    }
    let path = path.to_string();
    let handle = std::thread::Builder::new()
        .stack_size(auto_lang_core::vm_thread_stack_size())
        .name("auto-vm-exec".into())
        .spawn(move || {
            let (result, stdout) =
                auto_lang_core::vm::host_capabilities::http_service::with_http_service_launch(
                    launch,
                    || auto_lang_core::run_with_capture_and_path(&code, &path),
                )?;
            if !stdout.is_empty() {
                println!("{stdout}");
            }
            Ok(result)
        })
        .expect("spawn VM exec thread");
    match handle.join() {
        Ok(r) => r,
        Err(_) => Err("execution thread panicked".into()),
    }
}

/// PLAN-064 B-HOST-I：桌面 ACE 派发的子会话入口（`--internal-vm-exec-ace`）。
///
/// 与 [`run_entry_file`] 的差异清单（以此为准，增删须同步）：
/// - **入口一律交 ACE 分支**，不先按 `has_ui_keywords`（仅 `widget`/`app` 行）
///   筛选——Node 源（`node X {…}`）在通用入口下会被当成普通程序送进解释器
///   并以语法错退出；
/// - 未显式选中 ACE 车道（`AUTO_UI_ENGINE=ace|a2r|ac`）即具名拒——本入口
///   不落旧 VM 的动态 UI 车道；非 UI 源由 ACE 面具名拒（`VM_SESSION_FATAL`）；
/// - **不省略**通用入口的结束进程授权门（`install_vm_sys_kill_gate_from_env`）：
///   ACE 子进程内的后端 VM 同样受 `sys.kill` 策略约束，非法策略同样在启动
///   时封闭失败（PLAN-112 不变量）；
/// - 不装旧 VM `#[api]` 监听宿主（`install_http_service_host_if_absent`：ACE
///   App 的后端走 `back_proxy`），不捕获通用解释线程才消费的服务启动句柄。
///
/// 不并入 [`run_entry_file`]：那条通用入口还被后端启动路径
/// （`start_vm_server`、受管 VM HTTP 后端）用来跑非 UI 的 `api.at`，它们继承
/// 进程环境；在那里放宽会把后端错误地送进 ACE UI 车道。
pub fn run_ace_entry_file(path: &str) -> auto_lang_core::AutoResult<String> {
    auto_ui_runtime::vm_sys_kill::install_vm_sys_kill_gate_from_env().map_err(|error| {
        auto_lang_core::error::AutoError::Msg(format!("sys kill policy: {error}"))
    })?;
    let code = std::fs::read_to_string(path).map_err(|e| format!("Failed to read file: {}", e))?;
    if !ace_desktop_selected() {
        return Err(format!(
            "ace entry {path} requires AUTO_UI_ENGINE=ace|a2r|ac (no legacy VM fallback)"
        )
        .into());
    }
    execute_vm_entry(&code, Some(path))
}

/// 执行动态 UI 入口：托管时交宿主主线程，未托管在当前线程（= CLI 的
/// OS 主线程，迁移前行为）。
fn execute_vm_entry(code: &str, path: Option<&str>) -> auto_lang_core::AutoResult<String> {
    // The hosted worker dispatches both engines to the session child's main
    // thread. The child inherits AUTO_UI_ENGINE and selects its engine there.
    if let Some(hook) = proc_host::vm_main_hook() {
        return hook(code, path);
    }
    // PLAN-980 NATIVE r13：`AUTO_UI_ENGINE=ace` → MIN-A-UI 通用 Node 桌面通道
    // （真实源经组件面编译 + AV→ui980 受检 FFI 实际 UI 更新 + typed 事件回
    // AV + run_app 真窗）；出面外源由 ACE 面**具名拒绝**（不静默回退旧 VM）。
    // 旧 vm 通道（含托管 hook）与 r11 快照面（`run_ace_native_entry`，保留给
    // 自己的测试/exe）不受影响。
    if ace_desktop_selected() {
        let path = path.unwrap_or("ui.at");
        let entry = Path::new(path);
        let access = desktop_file_manager_access(entry)?;
        let access = access
            .as_ref()
            .map(|(root, writes)| (root.as_path(), *writes));
        // PLAN-1134（T-03，G-01）：带兄弟单元的工程走产品多单元路径
        //（`load_app`：入口 + 兄弟单元 + store 预处理 + 后端契约）。单文件
        // 源保持原单源入口；两条路都按具名拒绝出面源，不静默回退旧 VM。
        if has_sibling_units(entry) {
            // PLAN-1134（T-03）：拓扑由启动器显式选择并打印（merged=进程内
            // 零 TCP；split=受检 back proxy 上的真实回环 HTTP）。
            prepare_checked_back_topology(entry)
                .map_err(|error| format!("ace node desktop topology: {error}"))?;
            return auto_ui_runtime::run_ace_node_desktop_app_entry_with_access(entry, access)
                .map_err(|error| format!("ace node desktop app lane: {error}").into());
        }
        return auto_ui_runtime::run_ace_node_desktop_entry_with_access(
            code,
            path,
            access,
        )
        .map_err(|error| format!("ace node desktop lane: {error}").into());
    }
    auto_ui_runtime::run_file_dynamic_ui(code, path)
}

/// PLAN-1134（T-03）：`AUTO_UI_BACK_TOPOLOGY=merged|split`。split 在启动器里
/// 起受检 back proxy（同一 `checked-desktop` 会话），把回环基址写进
/// `AUTO_UI_CHECKED_BACK_SPLIT`；merged 清掉该基址，桌面桥挂进程内会话。
#[cfg(feature = "ace-vue")]
fn prepare_checked_back_topology(entry: &Path) -> Result<(), String> {
    let topology = std::env::var("AUTO_UI_BACK_TOPOLOGY")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match topology.as_str() {
        "" | "merged" => {
            std::env::remove_var(auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV);
            // PLAN-1135：相册的有序窗口读按受检会话的应用身份登记在进程内共享态上。
            // 根沿 `resolve_root(None)`（`AUTO_PHOTO_ROOT`）；照片字节仍由前端相对地址
            // 所解析到的那个服务供，所以 URL 前缀取同一个解析。
            let base = auto_lang_core::vm::ffi::stdlib::resolve_http_base_url("");
            auto_ui_runtime::back_proxy::register_checked_photos("checked-desktop", None, &base);
            println!("  [ace-desktop] topology: merged (in-process backend, zero TCP)");
            Ok(())
        }
        "split" => {
            let project = entry
                .parent()
                .and_then(|front| front.parent())
                .ok_or_else(|| "split topology needs a project directory above the entry".to_string())?;
            let api = auto_lang_core::config::resolve_back_api(project)
                .ok_or_else(|| "split topology requires src/back/api.at".to_string())?;
            let policy = auto_ui_runtime::vm_sys_kill::parse_policy(
                std::env::var(auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV)
                    .ok()
                    .as_deref(),
            )
            .map_err(|error| format!("sys kill policy: {error}"))?;
            let proxy = auto_ui_runtime::back_proxy::start(
                auto_ui_runtime::back_proxy::BackProxyConfig {
                    sessions: vec![auto_ui_runtime::back_proxy::SessionSpec {
                        app_id: "checked-desktop".into(),
                        back_entry: api,
                    }],
                    // PLAN-1135：相册窗口读与照片字节走同一个代理、同一个应用身份。
                    native_photos: vec![auto_ui_runtime::back_proxy::NativePhotoApp {
                        app_id: "checked-desktop".into(),
                        photo_root: None,
                    }],
                    ..Default::default()
                },
            )
            .map_err(|error| format!("checked back proxy: {error}"))?;
            // 与 split 服务端同一 route_request 决策边：结束进程授权在这里。
            proxy.set_sys_kill_policy("checked-desktop", policy);
            let base = format!(
                "http://127.0.0.1:{}/apps/checked-desktop",
                proxy.port
            );
            std::env::set_var(
                auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV,
                &base,
            );
            println!("  [ace-desktop] topology: split (loopback {base})");
            // RunningProxy drop 不停机（宿主进程生命周期即 proxy 生命周期）。
            Ok(())
        }
        other => Err(format!(
            "unknown AUTO_UI_BACK_TOPOLOGY `{other}` (merged|split)"
        )),
    }
}

#[cfg(not(feature = "ace-vue"))]
fn prepare_checked_back_topology(_entry: &Path) -> Result<(), String> {
    Err("checked backend topology requires the ace-vue tool feature".into())
}

/// 入口同目录是否还有别的 `.at` 单元（产品多单元工程的判据）。
fn has_sibling_units(entry: &Path) -> bool {
    let Some(directory) = entry.parent() else {
        return false;
    };
    let own = entry.file_name();
    let Ok(entries) = std::fs::read_dir(directory) else {
        return false;
    };
    entries.flatten().any(|item| {
        let candidate = item.path();
        candidate.file_name() != own
            && candidate.extension().is_some_and(|extension| extension == "at")
    })
}

fn ace_desktop_selected() -> bool {
    matches!(
        std::env::var("AUTO_UI_ENGINE").ok().as_deref(),
        Some("ace" | "a2r" | "ac")
    )
}

fn desktop_file_manager_access(
    entry: &Path,
) -> auto_lang_core::AutoResult<Option<(PathBuf, FileWritePermissions)>> {
    let Some(root) = std::env::var_os("AUTO_FILE_MANAGER_ROOT") else {
        return Ok(None);
    };
    let entry = entry.canonicalize().map_err(|error| {
        format!("resolve desktop entry {}: {error}", entry.display())
    })?;
    let Some(project) = entry.ancestors().skip(1).find(|dir| dir.join("pac.at").is_file()) else {
        return Ok(None);
    };
    if PacSource::legacy().name(&project.join("pac.at")) != "file-manager" {
        return Ok(None);
    }
    if root.is_empty() {
        return Err("AUTO_FILE_MANAGER_ROOT must name a directory".into());
    }
    Ok(Some((project.join(root), crate::util::file_manager_write_permissions()?)))
}

/// Plan 340 fix: Start the AutoVM HTTP server (not the a2r Rust backend) for
/// VM+VM split mode. Spawns a background thread running the api.at entry
/// (serve detection inside), polls the port until ready (or timeout). The
/// thread runs for the process lifetime (cleaned up when the process exits).
///
/// Returns true if the server became ready, false on timeout / missing api.at.
pub fn start_vm_server(project_dir: &Path, front_dir: Option<&Path>) -> bool {
    let api_path = project_dir.join("src").join("back").join("api.at");
    if !api_path.exists() {
        eprintln!(
            "  {} VM split mode requires src/back/api.at (not found)",
            "⚠".bright_yellow()
        );
        return false;
    }

    let port = crate::util::http_port();
    println!();
    println!(
        "  {} Starting AutoVM HTTP server (VM backend, port {})...",
        "▶".bright_cyan(),
        port
    );
    println!("    api.at: {}", api_path.display());

    let api_str = api_path.to_string_lossy().to_string();
    // Seed extra module search dirs for the standalone api.at run. A split-mode
    // api.at imports `types` from <front>/types.at, but the entry only seeds
    // the source file's own directory (src/back) — without this, `use types`
    // fails with "Module not found". Inject the (request-declared) front dir
    // via AUTO_SOURCE_DIRS (PLAN-815 T-06 R1: front_decl is honored).
    let extra_dirs: Vec<std::path::PathBuf> = match front_dir {
        Some(dir) if dir.exists() => vec![dir.to_path_buf()],
        _ => Vec::new(),
    };
    if !extra_dirs.is_empty() {
        let joined = extra_dirs
            .iter()
            .map(|d| d.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join(";");
        let existing = std::env::var("AUTO_SOURCE_DIRS").unwrap_or_default();
        let combined = if existing.is_empty() {
            joined
        } else {
            format!("{};{}", existing, joined)
        };
        std::env::set_var("AUTO_SOURCE_DIRS", &combined);
        println!("    module search dirs: {}", combined);
    }
    // Spawn the VM server on a large-stack background thread (the flattened
    // api.at + db.at + types.at exceeds the 1MB default during parse/codegen).
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .name("auto-vm-http-server".into())
        .spawn(move || {
            if let Err(e) = run_entry_file(&api_str) {
                eprintln!("[AutoVM server] error: {}", e);
            }
        })
        .expect("spawn VM server thread");

    // Wait for the server to become ready by polling the port.
    // PLAN-026 T-05: 同 start_api_server 有界重试门(60s→120s)。
    println!("    Waiting for AutoVM server to be ready...");
    let max_wait = std::time::Duration::from_secs(120);
    let start = std::time::Instant::now();
    let probe_addr: std::net::SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
    while start.elapsed() < max_wait {
        if proc_host::cancelled() {
            eprintln!("ERROR: cancelled while waiting for the AutoVM server");
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        // PLAN-736 T-05：health 优先（VM serve 面有控制面；legacy auto run
        // 的 VM 轨无 /__auto 路由 → 404 视为可继续），TCP connect 兜底。
        // PLAN-781 R1 勘定：legacy VM 轨的 __auto 控制面实际已注册（共享
        // transport），run 模式下 /ready 恒 503 "starting"（ready 态翻转只在
        // service 面发生）→ Some(false) 不能再跳过 TCP 兜底，否则 -r vm
        // --no-merge 原生窗口 split 形态 120s 必死。TCP 语义恢复为最终裁决。
        if probe_service_ready(port) == Some(true) {
            println!(
                "  {} AutoVM server ready on http://127.0.0.1:{}",
                "✓".bright_green(),
                port
            );
            return true;
        }
        if std::net::TcpStream::connect_timeout(&probe_addr, std::time::Duration::from_secs(1))
            .is_ok()
        {
            println!(
                "  {} AutoVM server ready on http://127.0.0.1:{}",
                "✓".bright_green(),
                port
            );
            return true;
        }
    }
    // PLAN-026 T-05: 超限显式错误(vm+vm split 独立卡死症状另档
    // §10.2;本门语义 = 不再吞错续跑)。
    eprintln!(
        "ERROR: AutoVM server not ready within {}s (port {}); aborting before UI init",
        max_wait.as_secs(),
        port
    );
    false
}

/// merged 模式宿主注册表:后端 cdylib 经它把端点实现注册进既有宿主桥,
/// 事件回流复用 renderer 的 SSE 注入通道(与 ash-runner 手写宿主同构)。
struct VmHostRegistry;

impl auto_lang_core::vm::backend_abi::BackendRegistry for VmHostRegistry {
    fn host_call(&self, name: &str, f: auto_lang_core::vm::backend_abi::BackendHostCallFn) {
        auto_lang_core::vm::host_bridge::register_host_call(name, f);
    }
    fn inject_event(&self, tag: &str, json: &str) -> bool {
        auto_ui_runtime::ui::iced::renderer::inject_shell_event(tag, json)
    }
    fn log(&self, msg: &str) {
        eprintln!("[backend] {msg}");
    }
}

/// T-05 R3（R3-01）：执行进程的外部后端装配——链接 `back.*` 模块解析根
/// 并装载 cdylib（宿主桥注册）。参数为**请求衍生**的绝对后端根（父进程
/// 从单源请求求值后经 env 传递；子进程不重读主 pac，不制造第二真源）。
/// 返回 keepalive——调用方必须持有到会话结束。
pub fn prepare_external_backend_from_root(
    backend_dir: &Path,
) -> Result<auto_lang_core::vm::backend_abi::LoadedBackend, String> {
    if backend_dir.join("api.at").is_file() {
        auto_lang_core::set_external_back_root(backend_dir.to_path_buf());
        println!(
            "  {} external backend linked: back.* -> {}",
            "✓".bright_green(),
            backend_dir.display()
        );
    } else {
        eprintln!(
            "  {} external backend: no api.at in {}",
            "⚠".bright_yellow(),
            backend_dir.display()
        );
    }
    load_external_backend(backend_dir)
}

/// 在后端项目的 target/{debug,release} 下定位其 cdylib 并装载注册。
/// 库名 = 后端 pac.at `name` 规整('-'→'_',Windows `x.dll` / macOS
/// `libx.dylib` / Linux `libx.so`);缺失时给出"先构建后端"的明确指引。
fn load_external_backend(
    backend_dir: &Path,
) -> Result<auto_lang_core::vm::backend_abi::LoadedBackend, String> {
    use auto_val::{AutoStr, Obj, Value};
    let pac_path = backend_dir.join("pac.at");
    let lib_stem = if pac_path.is_file() {
        let mut probe = Obj::new();
        probe.set("port", Value::Str(AutoStr::from("win32")));
        auto_lang_core::config::AutoConfig::from_file(&pac_path, &probe)
            .ok()
            .map(|c| c.name().to_string())
            .filter(|n| !n.is_empty())
            .map(|n| n.replace('-', "_"))
            .unwrap_or_else(|| "backend".to_string())
    } else {
        "backend".to_string()
    };
    let lib_file = if cfg!(windows) {
        format!("{lib_stem}.dll")
    } else if cfg!(target_os = "macos") {
        format!("lib{lib_stem}.dylib")
    } else {
        format!("lib{lib_stem}.so")
    };
    let candidates = [
        backend_dir.join("target").join("debug").join(&lib_file),
        backend_dir.join("target").join("release").join(&lib_file),
    ];
    let found = candidates.iter().find(|p| p.is_file());
    let Some(lib_path) = found else {
        return Err(format!(
            "backend cdylib `{}` not found under {}/target/{{debug,release}} — build the backend project first (`cargo build` in {})",
            lib_file,
            backend_dir.display(),
            backend_dir.display()
        ));
    };
    auto_lang_core::vm::backend_abi::load_backend_cdylib(
        lib_path,
        std::sync::Arc::new(VmHostRegistry),
    )
}

/// Run the UI via the AutoLang interpreter (--render=vm mode).
/// Legacy signature (behavior frozen; hosted hooks engage only when the
/// tool host installed a RunIo).
pub fn run_vm_ui(project_dir: &Path, args: Vec<String>) -> AutoResult<()> {
    let source = PacSource::legacy();
    run_vm_ui_flow(project_dir, args, &source).map(|_| ())
}

/// 请求路径（PLAN-809 T-06c 生产入口）。
pub fn run_vm_ui_with_request(
    project_dir: &Path,
    args: Vec<String>,
    req: &auto_project_model::generation_request::GenerationRequest,
) -> AutoResult<()> {
    let source = PacSource::from_request(req);
    run_vm_ui_flow(project_dir, args, &source).map(|_| ())
}

pub fn run_vm_ui_flow(
    project_dir: &Path,
    _args: Vec<String>,
    source: &PacSource,
) -> Result<FlowEnd, AutoError> {
    let total_steps = 4u64;
    let step = |n: u64, what: &str| proc_host::progress(n, Some(total_steps), what);

    // Plan 334: vm+vm 同进程合并。前端 widget VM（经 Plan 333）直接链接后端
    // 函数访问数据（list_notes → db.all_notes → notes 全局），不需要独立的 Axum
    // HTTP 后端进程。跳过 start_api_server 可消除冗余 cargo 编译、端口占用、
    // 启动等待。
    //
    // Plan 340: --no-merge（AUTO_VM_MERGE=0）切换到分离模式：启动独立后端 HTTP
    // 进程，前端 VM 通过 HTTP 调用后端 API（codegen 把 #[api] 调用改写成 HTTP）。
    // AUTO_VM_WITH_HTTP=1 是旧开关，等价于分离模式（向后兼容）。
    //
    // Plan 340 fix: 分离模式启动独立后端 HTTP 进程。后端可以是 AutoVM server
    // （VM+VM split）或 a2r 转译的 Rust axum server（VM+Rust）。
    // AUTO_BACKEND_IMPL=rust → Rust 后端（start_api_server）
    step(1, "resolve backend");
    let pac_path = project_dir.join("pac.at");
    // PLAN-036 T-04（AC-01/V-01）：VM 源码运行轨与 Vue/Rust 轨同律准入——
    // 编译将经模块解析真实读取所声明的官方包；声明了官方包就必须先校验
    // 通过（错版/缺件/篡改具名中止），未声明零变化（旧行为）。源码 VM 不
    // 强造产物 receipt，但由此证明本次运行所读包即校验过的包。
    if pac_path.is_file() {
        let descriptor = auto_project_model::parse_file(&pac_path)
            .map_err(|error| format!("Unable to read project manifest {}: {error}", pac_path.display()))?;
        for dependency in &descriptor.deps {
            if let Some(path) = dependency.path.as_deref() {
                let resolved = project_dir.join(path);
                if !resolved.exists() {
                    return Err(format!(
                        "Declared local dependency '{}' does not exist: {}",
                        dependency.name, resolved.display()
                    ).into());
                }
            }
        }
        crate::theme_package::admit_generation_theme_inputs(project_dir)?;
    }
    // PLAN-815 T-06 R1：split 模式 api.at 的模块搜索种子同样消费请求
    // 声明的前端目录（在 split 分支前求值一次）。
    let front_seed = source.declared_front_dir(project_dir);
    let has_rust_api = source.api_is_rust(&pac_path);
    let backend_impl = std::env::var("AUTO_BACKEND_IMPL").unwrap_or_else(|_| {
        if has_rust_api {
            "rust".to_string()
        } else {
            "vm".to_string()
        }
    });
    let scoped_file_manager = ace_desktop_selected() && source.name(&pac_path) == "file-manager";
    let split_mode = !scoped_file_manager
        && (std::env::var("AUTO_VM_MERGE").as_deref() == Ok("0")
            || std::env::var("AUTO_VM_WITH_HTTP").as_deref() == Ok("1")
            || backend_impl == "rust");
    let mut _api_child = if split_mode {
        if backend_impl == "rust" {
            // VM+Rust split: ensure the Rust axum server is generated, then
            // start it. generate_api("rust") writes Cargo.toml + main.rs +
            // api.rs + types.rs from #[api] annotations (idempotent).
            // PLAN-734 T-06：Err 传播（split 生成失败不再 warn 后仍启动——
            // start_api_server 内的二次生成同错误也会硬传，此处提前终结）。
            if std::env::var("AUTO_REUSE_BACKEND").as_deref() != Ok("require") {
                auto_web::generate_api(project_dir, "rust")
                    .map_err(|e| format!("Failed to generate Rust backend: {}", e))?;
            }
            let child = match start_api_server(project_dir) {
                Ok(child) => child,
                // PLAN-026 T-05: ready 失败显式中止(不进组件构建/Init)。
                Err(e) => return Err(e.into()),
            };
            if child.is_some() && std::env::var_os("AUTO_HTTP_BASE").is_none() {
                std::env::set_var(
                    "AUTO_HTTP_BASE",
                    format!("http://127.0.0.1:{}", crate::util::http_port()),
                );
            }
            child
        } else {
            // VM+VM split: AutoVM HTTP server as backend.
            // PLAN-026 T-05: ready 失败显式中止(不进组件构建/Init)。
            if !start_vm_server(project_dir, front_seed.as_deref()) {
                if proc_host::cancelled() {
                    return Ok(FlowEnd::Cancelled);
                }
                return Err("AutoVM backend not ready; aborting before UI init".into());
            }
            if std::env::var_os("AUTO_HTTP_BASE").is_none() {
                std::env::set_var(
                    "AUTO_HTTP_BASE",
                    format!("http://127.0.0.1:{}", crate::util::http_port()),
                );
            }
            None
        }
    } else {
        if !scoped_file_manager {
            println!();
            // PLAN-1134（T-03）：受检 ACE 桌面在 split 拓扑下也有受检 back
            // proxy 在跑——这一行只在**旧 VM merged** 面成立，ACE 面别用
            // 它冒充拓扑结论（拓扑由启动器的 `[ace-desktop] topology:` 行
            // 给出）。ace 选择时整行省略，避免日志自相矛盾。
            if !ace_desktop_selected() {
                println!(
                    "  {} vm+vm merged mode: backend runs in-process (no HTTP server)",
                    "✓".bright_green()
                );
            }
        }
        None
    };
    if proc_host::cancelled() {
        stop_api_server(&mut _api_child);
        return Ok(FlowEnd::Cancelled);
    }

    // Plan 061:外部后端(pac.at `back: { project: "..." }`)——merged 模式下
    // 由宿主链接并装载后端项目:① 链接式契约引用(`back.*` 解析映射到
    // 后端根,前端无需本地 back/,零复制);② libloading 装载 cdylib +
    // ABI 校验 + 注册进宿主桥(vm::host_bridge,与 ash-runner 同表)。
    // 无 back.project 配置时零行为变化(本地 back/ 现状)。
    let mut _backend_keepalive: Option<auto_lang_core::vm::backend_abi::LoadedBackend> = None;
    // T-05 R4（F-815-T05-R4-01）：托管形态下后端/主题上下文不再写宿主
    // 进程全局 env（None/无效根不清理 → 串行下一请求沿用上一后端的
    // 根因），改为**每请求精确条目**经 RunIo 传给会话子进程 spawn：
    // 请求未衍生该键时它被从继承环境移除——第二个请求只获得自己的
    // 上下文；装载本身仍在执行进程（internal-vm-exec 子进程）进行。
    if proc_host::current().is_some() {
        let mut session_env: Vec<(String, String)> = Vec::new();
        if !split_mode && !scoped_file_manager {
            match source.external_backend(project_dir) {
                Ok(Some(backend_rel)) => {
                    let backend_dir = project_dir
                        .join(backend_rel.as_str())
                        .canonicalize()
                        .unwrap_or_else(|_| project_dir.join(backend_rel.as_str()));
                    session_env.push((
                        "AUTO_UI_TOOL_VM_BACK_ROOT".to_string(),
                        backend_dir.to_string_lossy().to_string(),
                    ));
                }
                Ok(None) => {}
                Err(e) => eprintln!("  {} pac.at parse failed: {}", "⚠".bright_yellow(), e),
            }
        }
        if let Some(lite) = source.theme_decl_lite() {
            // 字段皆简单标量/字符串对偶——手写 JSON 组装（project-model 无
            // serde 依赖，wire 为手写编解码，同族做法）。
            let json = serde_json::json!({
                "name": lite.name,
                "extends": lite.extends,
                "mode": lite.mode,
                "colors": lite.colors,
            })
            .to_string();
            session_env.push(("AUTO_UI_TOOL_VM_THEME_DECL".to_string(), json));
        }
        // PLAN-098 T-04（DEBT-008 模式①，后端决策候选 A）：vm-session 子
        // 进程默认走 dx12——停摆态栈实锤楔死发生在 Vulkan 路径（ash
        // wait_for_fences ← wgpu acquire_texture，栈转储 44964）；dx12 是
        // 最小改动预防面（仅本子进程 env，不污染全局/其它工作负载）。
        // 用户显式设置时尊重之（不覆盖）。
        if std::env::var_os("WGPU_BACKEND").is_none() {
            session_env.push(("WGPU_BACKEND".to_string(), "dx12".to_string()));
        }
        proc_host::set_vm_session_env(session_env);
    } else if !split_mode && !scoped_file_manager {
        match source.external_backend(project_dir) {
            Ok(Some(backend_rel)) => {
                let backend_dir = project_dir
                    .join(backend_rel.as_str())
                    .canonicalize()
                    .unwrap_or_else(|_| project_dir.join(backend_rel.as_str()));
                // ① 链接式契约引用:`back.*` 模块解析映射到后端项目根
                // (lib.rs resolve_module_path 的 EXTERNAL_BACK_ROOT 钩子),
                // 前端无需本地 back/ 目录,零复制。
                if backend_dir.join("api.at").is_file() {
                    auto_lang_core::set_external_back_root(backend_dir.clone());
                    println!(
                        "  {} external backend linked: back.* -> {}",
                        "✓".bright_green(),
                        backend_dir.display()
                    );
                } else {
                    eprintln!(
                        "  {} external backend: no api.at in {}",
                        "⚠".bright_yellow(),
                        backend_dir.display()
                    );
                }
                // ② cdylib 装载(名字取自后端 pac.at 的 name;debug 优先)
                match load_external_backend(&backend_dir) {
                    Ok(lib) => {
                        println!(
                            "  {} external backend loaded: {}",
                            "✓".bright_green(),
                            backend_dir.display()
                        );
                        _backend_keepalive = Some(lib);
                    }
                    Err(e) => {
                        stop_api_server(&mut _api_child);
                        return Err(format!("external backend load failed: {e}").into());
                    }
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!("  {} pac.at parse failed: {}", "⚠".bright_yellow(), e),
        }
    }

    // PLAN-625: ui-gallery VM 臂 registry 刷新——app.at 的 `use registry:`
    // 消费 src/front/registry.at(生成产物),须在编译前落盘。vue 臂每次
    // run/build 都刷 generate_gallery_host(run_vue_project 先例),VM 臂
    // 此前不产任何 registry。非 gallery 项目零行为变化。
    if project_dir.file_name().and_then(|n| n.to_str()) == Some("ui-gallery")
        || crate::vue::gallery_mode()
    {
        // PLAN-658 T-03: 多后端 proxy 先于发射启动（发射器 /api/ 字面量
        // 前缀化消费线程局部根，T-02）；失败降级不阻断画廊。
        crate::run_vue::start_gallery_back_proxy(project_dir);
        let n = crate::vue::refresh_gallery_registry(project_dir)?;
        println!(
            "  {} Gallery registry: src/front/registry.at ({} demos)",
            "✓".bright_green(),
            n
        );
    }

    // PLAN-815 T-06 R1（F-815-T06-R1-01）：前端源目录消费请求声明
    // （app("front") 节点形式优先、front: prop 次之——镜像
    // parse_workspace_path；无声明=默认 src/front 正控保持）。
    let front_dir = source
        .declared_front_dir(project_dir)
        .unwrap_or_else(|| project_dir.join("src").join("front"));
    let entry = front_dir.join("app.at");
    if !entry.exists() {
        stop_api_server(&mut _api_child);
        return Err(format!("Frontend entry not found: {}", entry.display()).into());
    }
    if proc_host::cancelled() {
        stop_api_server(&mut _api_child);
        return Ok(FlowEnd::Cancelled);
    }

    println!(
        "{}",
        if scoped_file_manager {
            "Running AV/Iced File Manager with host-scoped file access".bright_cyan()
        } else if split_mode {
            format!(
                "Running VM interpreter UI (backend: {}, split over HTTP)",
                backend_impl
            )
            .bright_cyan()
        } else {
            "Running VM interpreter UI (backend: vm, merged)".bright_cyan()
        }
    );

    // Change CWD to the (request-declared) front dir so `use` imports
    // resolve correctly.
    let original_dir = std::env::current_dir().ok();
    let _ = std::env::set_current_dir(&front_dir);

    // Plan 458: apply the `auto run`-injected theme + accent presets
    // (AUTO_UI_THEME / AUTO_UI_ACCENT, set by the run handler from
    // --theme/--accent > pac.at) to the backend-neutral theme thread-locals
    // BEFORE the first frame. Values are re-validated here because this fn
    // is also reachable without the run handler (split-mode hosts). Apps
    // that declare `dark_mode`/`accent_color` state vars override these
    // per-frame via the renderer sync (renderer.rs read_state).
    if let Ok(t) = std::env::var("AUTO_UI_THEME") {
        if auto_ui_compiler::style::theme::THEME_PREFS.contains(&t.as_str()) {
            auto_ui_compiler::style::theme::set_dark_mode(t == "dark");
        }
    }
    if let Ok(a) = std::env::var("AUTO_UI_ACCENT") {
        if auto_ui_compiler::style::theme::ACCENT_PRESETS.contains(&a.as_str()) {
            auto_ui_compiler::style::theme::set_accent_name(&a);
        }
    }

    // PLAN-609 T-A1: pac.at `theme: {}` 声明色板激活（VM 腿 boot,与 vue 腿
    // T-06 双端同源）。在 env 种子**之后**执行：声明只换 ACTIVE_THEME 色板
    // 槽,不清写 DARK_MODE/ACCENT_NAME——优先级链
    // CLI env > os-config/宿主 > pac.at 声明 > 内置缺省 语义成文。
    // PLAN-609 T-A1: pac.at `theme: {}` 声明色板激活（VM 腿 boot,与 vue 腿
    // T-06 双端同源）。在 env 种子**之后**执行：声明只换 ACTIVE_THEME 色板
    // 槽,不清写 DARK_MODE/ACCENT_NAME——优先级链
    // CLI env > os-config/宿主 > pac.at 声明 > 内置缺省 语义成文。
    // T-05 R4（F-815-T05-R4-01）：托管形态的主题经会话子进程 env 激活
    // （见上方 session_env 装配）——父进程不再全局应用，避免跨请求残留。
    if proc_host::current().is_none() {
        if let Some(name) = source.apply_theme_decl(project_dir) {
            println!(
                "  {} theme declaration activated: {}",
                "✓".bright_green(),
                name
            );
        }
    }

    // PLAN-080 §10-9 足迹桩（CLI 调试遗留）：仅在未托管（CLI 直跑）形态
    // 安装——工具宿主进程不应被全局 panic 钩子/心跳线程改变生命周期语义。
    if proc_host::current().is_none() && std::env::var_os("AUTO_UI_TOOL_VM_CHILD").is_none() {
        std::panic::set_hook(Box::new(|info| {
            eprintln!(
                "[X9-PANIC] {info}
backtrace:
{}",
                std::backtrace::Backtrace::force_capture()
            );
        }));
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            eprintln!(
                "[X9-ALIVE] {}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            );
        });
    }
    step(2, "vm interpreter");
    eprintln!("[X9] entering vm interpreter");
    let result = run_entry_file(entry.to_str().unwrap_or("src/front/app.at"));
    eprintln!("[X9] vm interpreter returned ok={}", result.is_ok());

    // Restore original CWD
    if let Some(dir) = original_dir {
        let _ = std::env::set_current_dir(dir);
    }

    stop_api_server(&mut _api_child);

    if proc_host::cancelled() {
        return Ok(FlowEnd::Cancelled);
    }
    match result {
        Ok(_) => Ok(FlowEnd::Completed),
        Err(e) => Err(format!("VM UI error: {}", e).into()),
    }
}

/// PLAN-064：`run_vm` 的测试会改进程级 env（`AUTO_UI_ENGINE`、
/// `AUTO_UI_VM_SYS_KILL_POLICY`、`AUTO_UI_BACK_TOPOLOGY`、`AUTO_PHOTO_ROOT`）。
/// 同一测试二进制里多个模块都读这些键——锁必须**文件级共享**（模块私有锁只
/// 能串行本模块，挡不住别的模块的读者）。键按名逐个保存/还原，Drop 时在锁内
/// 完成，panic 路径同样还原。
#[cfg(test)]
mod process_env {
    use std::ffi::OsString;

    pub static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub struct EnvGuard(Vec<(&'static str, Option<OsString>)>);

    impl EnvGuard {
        /// 取共享锁并保存给定键；返回的锁守卫须与 `EnvGuard` 同寿命。
        pub fn lock_and_capture(
            keys: &[&'static str],
        ) -> (std::sync::MutexGuard<'static, ()>, Self) {
            let guard = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let saved = keys
                .iter()
                .map(|key| (*key, std::env::var_os(key)))
                .collect();
            (guard, Self(saved))
        }

        pub fn set(key: &str, value: &str) {
            std::env::set_var(key, value);
        }

        pub fn clear(key: &str) {
            std::env::remove_var(key);
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for (key, value) in &self.0 {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}

#[cfg(test)]
mod plan1134_launcher_tests {
    use super::has_sibling_units;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("plan1134-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    #[test]
    fn single_file_entry_keeps_the_single_source_lane() {
        let dir = scratch("single");
        let entry = dir.join("app.at");
        std::fs::write(&entry, "widget App { view { text \"x\" {} } }\n").unwrap();
        assert!(!has_sibling_units(&entry));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// PLAN-1134（T-03）：启动器的拓扑选择——显式 split 起回环代理并把基址
    /// 交给 provider，显式 merged 清掉该基址；未知名具名失败（不静默）。
    #[test]
    #[cfg(feature = "ace-vue")]
    fn topology_selection_is_explicit_and_named() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_BACK_TOPOLOGY",
            auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV,
        ]);
        // 显式钉住策略：相邻用例可能改写它，共享锁只保证互斥、不保证取值。
        super::process_env::EnvGuard::clear(auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV);
        let dir = scratch("topology");
        let front = dir.join("src/front");
        std::fs::create_dir_all(&front).unwrap();
        std::fs::create_dir_all(dir.join("src/back")).unwrap();
        std::fs::write(
            dir.join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/ping\")]
pub fn ping() int { return 7 }
",
        )
        .unwrap();
        let entry = front.join("app.at");
        std::fs::write(&entry, "widget App { view { text \"x\" {} } }
").unwrap();
        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "split");
        super::prepare_checked_back_topology(&entry).expect("split topology must start");
        let base = auto_ui_runtime::ui::ace_state_bridge::checked_back_split_base()
            .expect("split base is published");
        assert!(base.starts_with("http://127.0.0.1:") && base.ends_with("/apps/checked-desktop"), "{base}");

        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "merged");
        super::prepare_checked_back_topology(&entry).expect("merged topology must be accepted");
        assert!(
            auto_ui_runtime::ui::ace_state_bridge::checked_back_split_base().is_none(),
            "merged must clear the split base"
        );

        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "carrier-pigeon");
        assert!(
            super::prepare_checked_back_topology(&entry).is_err(),
            "an unknown topology must be named-rejected"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    /// PLAN-1135（T-02）：启动器登记的照片根在两种拓扑下都能应答窗口读。
    #[test]
    #[cfg(feature = "ace-vue")]
    fn photo_window_reads_are_registered_in_both_topologies() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_PHOTO_ROOT",
            "AUTO_UI_BACK_TOPOLOGY",
            auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV,
        ]);
        super::process_env::EnvGuard::clear(auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV);
        let dir = scratch("photos");
        std::fs::create_dir_all(dir.join("src/front")).unwrap();
        std::fs::create_dir_all(dir.join("src/back")).unwrap();
        let png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        std::fs::write(dir.join("only.png"), png).unwrap();
        std::fs::write(
            dir.join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/ping\")]
pub fn ping() int { return 7 }
",
        )
        .unwrap();
        let entry = dir.join("src/front/app.at");
        std::fs::write(&entry, "widget App { view { text \"x\" {} } }
").unwrap();
        std::env::set_var("AUTO_PHOTO_ROOT", &dir);
        let body = r#"{"req":{"query":{"dir":"","search":"","sort":"mtime_desc"},"start":0,"limit":12,"snapshot":""}}"#;

        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "split");
        super::prepare_checked_back_topology(&entry).expect("split topology must start");
        let base = auto_ui_runtime::ui::ace_state_bridge::checked_back_split_base()
            .expect("split base is published");
        let mut stream = std::net::TcpStream::connect((("127.0.0.1"), base.split(':').nth(2).unwrap().split('/').next().unwrap().parse().unwrap())).expect("connect the loopback proxy");
        write!(stream, "POST /apps/checked-desktop/api/photos/window HTTP/1.1
Host: 127.0.0.1
Content-Type: application/json
Content-Length: {}
Connection: close

{body}", body.len()).unwrap();
        use std::io::{Read, Write};
        let mut raw = String::new();
        stream.read_to_string(&mut raw).unwrap();
        assert!(raw.contains("\"status\":\"ok\"") && raw.contains("\"total\":1") && raw.contains("only"), "split answers the window: {raw}");

        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "merged");
        super::prepare_checked_back_topology(&entry).expect("merged topology must start");
        let session = auto_ui_runtime::back_proxy::open_checked_file_session(auto_ui_runtime::back_proxy::SessionSpec {
            app_id: "checked-desktop".into(),
            back_entry: dir.join("src/back/api.at"),
        })
        .expect("the in-process session opens");
        let merged = auto_ui_runtime::back_proxy::native_json_for_tests(&session, "auto.http.post-json.v1", "/api/photos/window", Some(body)).expect("merged answers the window");
        assert!(merged.contains("\"status\":\"ok\"") && merged.contains("\"total\":1"), "{merged}");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sibling_units_route_to_the_product_multi_unit_lane() {
        let dir = scratch("multi");
        let entry = dir.join("app.at");
        std::fs::write(&entry, "widget App { view { text \"x\" {} } }\n").unwrap();
        std::fs::write(dir.join("store.at"), "store S { model { var n int = 0 } }\n").unwrap();
        assert!(has_sibling_units(&entry));
        std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
        assert!(has_sibling_units(&entry), "non-.at siblings must not matter");
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod plan064_ace_entry_tests {
    /// 进程级 env 是共享状态：两条用例串行，并经 Drop 守卫在 panic 时也还原。
    struct EnvGuard {
        engine: Option<std::ffi::OsString>,
        policy: Option<std::ffi::OsString>,
    }

    impl EnvGuard {
        fn install(engine: Option<&str>, policy: Option<&str>) -> Self {
            let guard = Self {
                engine: std::env::var_os("AUTO_UI_ENGINE"),
                policy: std::env::var_os(auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV),
            };
            Self::apply("AUTO_UI_ENGINE", engine);
            Self::apply(auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV, policy);
            guard
        }

        fn apply(key: &str, value: Option<&str>) {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            let restore = |key: &str, value: &Option<std::ffi::OsString>| match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            };
            restore("AUTO_UI_ENGINE", &self.engine);
            restore(
                auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV,
                &self.policy,
            );
        }
    }

    /// PLAN-064 B-HOST-I：专用入口在未选中 ACE 车道时具名拒——不落旧 VM 的
    /// 动态 UI 车道（复审 P1 的回归面：通用入口 `run_entry_file` 的判据不放宽）。
    #[test]
    fn ace_entry_without_ace_lane_is_named_refusal() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_ENGINE",
            auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV,
        ]);
        let _guard = EnvGuard::install(None, None);
        let dir = std::env::temp_dir().join(format!("p064-ace-entry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let entry = dir.join("app.at");
        std::fs::write(&entry, "node Hello { view { text \"Hello\" {} } }").unwrap();
        let err = super::run_ace_entry_file(entry.to_str().unwrap()).unwrap_err();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            err.to_string()
                .contains("requires AUTO_UI_ENGINE=ace|a2r|ac"),
            "{err}"
        );
        // 通用入口的 UI 判据不认 Node 源（放宽它才会波及经它启动的后端）。
        assert!(!auto_ui_runtime::has_ui_keywords(
            "node Hello { view { text \"Hello\" {} } }"
        ));
    }

    /// 复审 P1：专用入口同样装结束进程授权门——非法策略与通用入口一样在
    /// 启动时封闭失败（PLAN-112 不变量对 ACE 子进程同样成立）。
    #[test]
    fn ace_entry_fails_closed_on_invalid_sys_kill_policy_like_generic_entry() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_ENGINE",
            auto_ui_runtime::vm_sys_kill::VM_SYS_KILL_POLICY_ENV,
        ]);
        let _guard = EnvGuard::install(None, Some("bogus"));
        let ace = super::run_ace_entry_file("does-not-matter.at")
            .unwrap_err()
            .to_string();
        let generic = super::run_entry_file("does-not-matter.at")
            .unwrap_err()
            .to_string();
        assert!(ace.contains("sys kill policy"), "{ace}");
        assert!(generic.contains("sys kill policy"), "{generic}");
    }
}
