//! `auto-ui-tool` — the real tool entry (PLAN-815 T-12/T-05). Serves the
//! light I-TOOL protocol on framed stdio until EOF; logs to stderr only.
//!
//! T-05: before serving, the process stdout handle is routed onto stderr
//! and the control writer keeps the original handle — every `println!` in
//! the migrated run paths and every inherited-stdio child lands on the log
//! stream, so the control stream stays framed JSON by construction.
//!
//! T-05 R2（R2-01）：`--internal-vm-exec <entry>` 是**宿主内部**执行臂
//! （不出现在 --help，不是客户端面）：宿主把每个 VM 会话隔离到本二进制
//! 的一个子进程里跑（iced/winit 每进程单事件循环约束的进程级隔离），
//! 子进程在自己的 OS 主线程运行动态 UI，stdin 由宿主的 `Input` 通道
//! 供给——行 `q` 经 runtime 的 `request_host_exit` 干净收口会话。

use auto_tool_protocol::Budgets;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => {}
        [single] if single == "--version" => {
            println!("{} {}", auto_ui_tools::TOOL_NAME, env!("CARGO_PKG_VERSION"));
            return;
        }
        [single] if single == "--help" || single == "-h" => {
            println!(
                "{} {} — UI engineering tool host (M815-A: describe/validate_project; T-05: generate_ui/run_ui)\n\
                 Usage: auto-ui-tool            serve framed I-TOOL protocol on stdio\n\
                        auto-ui-tool --version  print tool version\n\
                        auto-ui-tool run-vm [entry]   run VM/Wayland/MCP app directly\n\
                        auto-ui-tool gen-vue [dir]    generate Vue frontend for project\n\
                        auto-ui-tool serve-back <api.at> [port]  serve HTTP backend proxy\n\
                        auto-ui-tool rqhost [--pipe <name>]  run standalone rqhost compositor daemon\n\
                        auto-ui-tool aace-desktop <check|build|run|shell-pack|install-toolchain> [options]",
                auto_ui_tools::TOOL_NAME,
                env!("CARGO_PKG_VERSION")
            );
            return;
        }
        // PLAN-815 T-05 R2（R2-01）：内部 VM 会话执行臂——仅由宿主自身
        // 经 `proc_host` spawn 消费，不进 --help/客户端文档。
        [flag, entry] if flag == "--internal-vm-exec" => {
            if cfg!(windows)
                && !matches!(
                    std::env::var("AUTO_UI_ENGINE").ok().as_deref(),
                    Some("ace" | "a2r" | "ac")
                )
            {
                eprintln!(
                    "ace.ui/vm-retired: --internal-vm-exec requires AUTO_UI_ENGINE=ace|a2r|ac on Windows (legacy VM is retired)"
                );
                std::process::exit(1);
            }
            std::process::exit(run_internal_vm_session(entry));
        }
        // PLAN-064 B-HOST-I：桌面 ACE 派发的子会话入口——同 `--internal-vm-exec`
        // 的会话体（stdin `q` 收口、退出码），入口一律交 ACE 分支（Node 源可达）。
        #[cfg(feature = "ace-vue")]
        [flag, entry, dir] if flag == "--prepare-rq-backend" => {
            if let Err(error) = auto_ui_tools::run_vm::package_rq_backend(entry.as_ref(), dir.as_ref()) {
                eprintln!("RQ backend preparation: {error}");
                std::process::exit(1);
            }
            return;
        }
        #[cfg(feature = "ace-vue")]
        [flag, entry, routes @ ..] if flag == "--prepare-av-routes" => {
            match auto_ui_runtime::ui::ace_node_desktop::prepare_av_routes(entry.as_ref(), routes) {
                Ok(hash) => println!("AUTO_UI_AV_ROUTES_SHA256={hash}"),
                Err(error) => {
                    eprintln!("AV route preparation: {error}");
                    std::process::exit(1);
                }
            }
            return;
        }
        #[cfg(feature = "ace-vue")]
        [flag] if flag == "--prepare-rq-provider" => {
            if let Err(error) = auto_ui_runtime::ui::ace_node_desktop::ensure_ui980_provider() {
                eprintln!("RQ provider preparation: {error}");
                std::process::exit(1);
            }
            return;
        }
        [flag, entry] if flag == "--internal-vm-exec-ace" => {
            std::process::exit(run_internal_vm_session_ace(entry));
        }
        // PLAN-278（DEBT-023）：桌面外壳 outproc 客户端——仅由桌面宿主 spawn 消费，
        // 不进 --help。参数形如 `--autodesk-broker=<pipe>`。
        [flag, broker] if flag == "--internal-desktop-shell" => {
            let pipe = broker
                .strip_prefix("--autodesk-broker=")
                .unwrap_or(broker);
            if let Err(err) = auto_ui_tools::run_vm::run_desktop_shell(pipe) {
                eprintln!("[desktop-shell] {err}");
                std::process::exit(1);
            }
            return;
        }
        // PLAN-133 T-01/T-02：受管 VM HTTP 后端臂——桌面启动器（`DesktopBackends`）
        // 为显式 `back_process: "managed"` 的 App 起的独立子进程。与 AutoMan
        // `auto service --server vm` 同一服务入口（service 模式，Ready 翻转带
        // 服务身份）；监听端口与宿主后端配置（地址/受管凭据）只经该子进程 env
        // 投递（AUTO_HTTP_PORT）。
        [flag, _entry] if flag == "--internal-vm-http-server" => {
            eprintln!(
                "ace.ui/vm-http-retired: --internal-vm-http-server is retired on Windows; use ACE AV or Rust service"
            );
            std::process::exit(1);
        }
        [cmd] if cmd == "run-vm" => {
            if std::env::var_os("AUTO_UI_ENGINE").is_none()
                && matches!(
                    auto_ui_tools::run_vm::resolve_desktop_ace_impl(),
                    Ok(auto_ui_tools::run_vm::DesktopAceImpl::Auto)
                )
            {
                std::env::set_var("AUTO_UI_ENGINE", "ac");
            }
            let dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            if let Err(err) = auto_ui_tools::run_vm::run_vm_ui(&dir, Vec::new()) {
                eprintln!("{err}");
                std::process::exit(1);
            }
            return;
        }
        [cmd, dir] if cmd == "run-vm" => {
            if std::env::var_os("AUTO_UI_ENGINE").is_none()
                && matches!(
                    auto_ui_tools::run_vm::resolve_desktop_ace_impl(),
                    Ok(auto_ui_tools::run_vm::DesktopAceImpl::Auto)
                )
            {
                std::env::set_var("AUTO_UI_ENGINE", "ac");
            }
            let path = std::path::Path::new(dir);
            let abs = if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::env::current_dir()
                    .unwrap_or_else(|_| std::path::PathBuf::from("."))
                    .join(path)
            };
            if let Err(err) = auto_ui_tools::run_vm::run_vm_ui(&abs, Vec::new()) {
                eprintln!("{err}");
                std::process::exit(1);
            }
            return;
        }
        [cmd] if cmd == "gen-vue" => {
            if let Err(err) = run_gen_vue(None) {
                eprintln!("{err}");
                std::process::exit(1);
            }
            return;
        }
        [cmd, dir] if cmd == "gen-vue" => {
            if let Err(err) = run_gen_vue(Some(dir)) {
                eprintln!("{err}");
                std::process::exit(1);
            }
            return;
        }
        [cmd, api] if cmd == "serve-back" => {
            if let Err(err) = run_serve_back(api, None) {
                eprintln!("{err}");
                std::process::exit(1);
            }
            return;
        }
        [cmd, api, port_str] if cmd == "serve-back" => {
            let port: u16 = match port_str.parse() {
                Ok(p) => p,
                Err(_) => {
                    eprintln!("invalid port: {port_str}");
                    std::process::exit(2);
                }
            };
            if let Err(err) = run_serve_back(api, Some(port)) {
                eprintln!("{err}");
                std::process::exit(1);
            }
            return;
        }
        [cmd, rest @ ..] if cmd == "rqhost" => {
            let pipe = match parse_rqhost_pipe_args(rest) {
                Ok(p) => p,
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(2);
                }
            };
            if let Err(err) = auto_ui_runtime::ui::desktop_protocol::rqhost::run_daemon(&pipe) {
                eprintln!("{err}");
                std::process::exit(1);
            }
            return;
        }
        [cmd, rest @ ..] if cmd == "ape" => {
            match auto_ui_runtime::ui::code_editor::core::ape::manage_catalog_cli(rest) {
                Ok(out) => {
                    println!("{out}");
                    return;
                }
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
            }
        }
        [cmd, rest @ ..] if cmd == "aace-desktop" => {
            std::process::exit(auto_ui_tools::aace_desktop::run_cli(rest));
        }
        _ => {
            eprintln!("unknown arguments: {args:?} (see --help)");
            std::process::exit(2);
        }
    }
    // Control/log handle split BEFORE the first stdout write (unsafe by
    // contract: exactly once, at bin start).
    let control = unsafe { auto_ui_tools::stdio_split::split_control_from_stdout() };
    let code = auto_ui_tools::run_tool(
        std::io::stdin(),
        std::io::BufWriter::new(control),
        std::io::stderr(),
        Budgets::contract().max_frame_bytes,
    );
    if code != 0 {
        eprintln!("auto-ui-tool exiting with code {code}");
    }
    std::process::exit(code);
}

fn parse_rqhost_pipe_args(rest: &[String]) -> Result<String, String> {
    match rest {
        [] => Ok(auto_ui_runtime::ui::desktop_protocol::rqhost::wellknown_pipe()),
        [flag, pipe] if flag == "--pipe" => {
            let trimmed = pipe.trim();
            if trimmed.is_empty() {
                return Err("rqhost: `--pipe` requires a non-empty endpoint name".to_string());
            }
            Ok(trimmed.to_string())
        }
        [arg] if arg.starts_with("--pipe=") => {
            let trimmed = arg.trim_start_matches("--pipe=").trim();
            if trimmed.is_empty() {
                return Err("rqhost: `--pipe=` requires a non-empty endpoint name".to_string());
            }
            Ok(trimmed.to_string())
        }
        other => Err(format!(
            "unknown rqhost arguments: {other:?} (usage: auto-ui-tool rqhost [--pipe <name>])"
        )),
    }
}

#[cfg(test)]
mod rqhost_cli_tests {
    use super::parse_rqhost_pipe_args;

    #[test]
    fn parses_default_and_explicit_pipe_forms() {
        let def = parse_rqhost_pipe_args(&[]).expect("default pipe");
        assert!(!def.trim().is_empty());

        let sep = parse_rqhost_pipe_args(&["--pipe".into(), "m35-272-test".into()])
            .expect("--pipe <name>");
        assert_eq!(sep, "m35-272-test");

        let eq = parse_rqhost_pipe_args(&["--pipe=m35-272-eq".into()]).expect("--pipe=<name>");
        assert_eq!(eq, "m35-272-eq");
    }

    #[test]
    fn rejects_empty_and_unknown_rqhost_args() {
        assert!(parse_rqhost_pipe_args(&["--pipe".into()]).is_err());
        assert!(parse_rqhost_pipe_args(&["--pipe".into(), "   ".into()]).is_err());
        assert!(parse_rqhost_pipe_args(&["--pipe=".into()]).is_err());
        assert!(parse_rqhost_pipe_args(&["--bogus".into()]).is_err());
    }
}

/// Generate the Vue frontend (`gen/front/vue`) directly from `pac.at`.
fn run_gen_vue(dir: Option<&str>) -> Result<(), String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let abs = match dir {
        Some(d) => {
            let p = std::path::Path::new(d);
            if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) }
        }
        None => cwd,
    };
    let descriptor =
        auto_project_model::parse_file(&abs.join("pac.at")).map_err(|e| format!("{e}"))?;
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let mut project = auto_ui_tools::vue::VueProject::from_workspace_with_request(&abs, &request)
        .map_err(|e| format!("{e}"))?;
    project.output_dir = abs.join("gen/front/vue");
    project.generate().map_err(|e| format!("{e}"))
}

/// Legacy `.at` backend HTTP proxy command — retired in PLAN-1316.
fn run_serve_back(api: &str, port: Option<u16>) -> Result<(), String> {
    // PLAN-041: serve-back now starts the a2r-generated Rust axum backend
    // (same start_api_server path as `auto run -r vue`), not the retired VM
    // back_proxy. `api` is `<project>/src/back/api.at`.
    let api_path = std::path::Path::new(api);
    let project = api_path
        .parent()
        .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some("back"))
        .and_then(|p| p.parent())
        .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some("src"))
        .and_then(|p| p.parent())
        .ok_or_else(|| format!("serve-back: expected <project>/src/back/api.at, got {api}"))?;
    if let Some(port) = port {
        std::env::set_var("AUTO_HTTP_PORT", port.to_string());
    }
    let mut child = auto_ui_tools::rust_ui::start_api_server(project)?
        .ok_or_else(|| "serve-back: backend was not started".to_string())?;
    let status = child
        .wait()
        .map_err(|e| format!("serve-back: wait failed: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("serve-back: backend exited with {status}"))
    }
}

/// 内部 VM 会话执行臂：stdin 上的行 `q` 请求会话退出（真实交互通道，
/// 与 dev-server 的 `q` 语义同族）；入口在本（主）线程运行动态 UI。
///
/// T-05 R3（R3-01）：执行进程自行装配会话上下文——父进程把**单源请求
/// 衍生**的外部后端根/主题名经 env 传入（本进程不重读主 pac，无第二真
/// 源）；`AUTO_SOURCE_DIRS`/cwd 等随进程继承。keepalive 持有到会话
/// 结束（cdylib 注册表的宿主桥身份）。
///
/// T-05 R4（F-815-T05-R4-02）：请求声明的外部后端是**会话的前置依赖**
/// ——装载失败（缺 cdylib/ABI 不匹配）不再是告警后照跑，而是写
/// `VM_SESSION_FATAL: <reason>` 到 stderr（宿主转发捕获）并以专用退出码
/// 3 终止；宿主把它映射为具名 failed，不启动依赖它的会话。
fn run_internal_vm_session(entry: &str) -> i32 {
    use std::io::BufRead;
    /// Dedicated exit code: required external backend failed to load
    /// (distinct from 1 = entry execution failure).
    const EXIT_VM_BACKEND_LOAD: i32 = 3;
    // R3-02：退出请求窗口在本进程的最早边界开启——此后任何时刻的 q
    //（含组件构建/初始化期间）都不会被快照吸收。
    auto_ui_runtime::ui::iced::renderer::host_exit_window_begin();
    // 标记内部子形态（X9 足迹桩只属 CLI 直跑）。
    // SAFETY: edition 2021; set before any reader.
    unsafe {
        std::env::set_var("AUTO_UI_TOOL_VM_CHILD", "1");
    }
    // 上下文装配（请求衍生 env）。
    let mut backend_keepalive: Option<auto_host_runtime::host_runtime::backend_abi::LoadedBackend> = None;
    if let Ok(back_root) = std::env::var("AUTO_UI_TOOL_VM_BACK_ROOT") {
        match auto_ui_tools::run_vm::prepare_external_backend_from_root(std::path::Path::new(
            &back_root,
        )) {
            Ok(loaded) => {
                eprintln!(
                    "  {} external backend loaded (vm child): {}",
                    "✓", back_root
                );
                backend_keepalive = Some(loaded);
            }
            Err(e) => {
                eprintln!(
                    "{}external backend load failed (vm child): {e}",
                    auto_ui_tools::proc_host::VM_SESSION_FATAL_PREFIX
                );
                return EXIT_VM_BACKEND_LOAD;
            }
        }
    }
    if let Ok(json) = std::env::var("AUTO_UI_TOOL_VM_THEME_DECL") {
        // 请求衍生的 theme{} lite 声明（单源数据）：与父进程同链
        // compose 激活（PacSource::apply_theme_decl 请求臂的同构拷贝）。
        match serde_json::from_str::<serde_json::Value>(&json)
            .map(|v| parse_theme_lite(&v))
            .unwrap_or(None)
        {
            Some(lite) => {
                let decl = auto_ui_compiler::design_tokens::decl::ThemeDecl {
                    name: lite.name,
                    extends: lite.extends,
                    mode: lite.mode,
                    colors: lite.colors,
                };
                match auto_ui_compiler::design_tokens::decl::compose(
                    &decl,
                    &std::collections::BTreeMap::new(),
                ) {
                    Ok(theme) => {
                        auto_ui_compiler::style::theme::set_theme_composed(std::sync::Arc::new(
                            theme,
                        ));
                    }
                    Err(e) => {
                        eprintln!("  ⚠ vm child theme compose failed: {e} — keeping default");
                    }
                }
            }
            None => eprintln!("  ⚠ vm child theme decl unparsable — keeping default"),
        }
    }
    std::thread::Builder::new()
        .name("vm-session-stdin".into())
        .spawn(move || {
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                let Ok(line) = line else { break };
                let trimmed = line.trim();
                if trimmed == "q" || trimmed == "quit" || trimmed == "exit" {
                    auto_ui_runtime::ui::iced::renderer::request_host_exit();
                }
            }
        })
        .expect("spawn vm stdin watcher");
    let result = auto_ui_tools::run_vm::run_entry_file(entry);
    drop(backend_keepalive);
    match result {
        Ok(_) => 0,
        Err(e) => {
            if matches!(
                std::env::var("AUTO_UI_ENGINE").ok().as_deref(),
                Some("ace" | "a2r" | "ac")
            ) {
                eprintln!("{}{e}", auto_ui_tools::proc_host::VM_SESSION_FATAL_PREFIX);
            } else {
                eprintln!("vm session failed: {e}");
            }
            // PLAN-081 T-04c-12: 现场存证——三层 stderr 转发链可能吞行
            // （grandchild stderr=pipe→parent log stream），错误对象直落
            // env 指定文件（probe 侧注入，随会话 env 传播）。
            if let Ok(dump) = std::env::var("AUTO_UI_TOOL_VM_ERR_DUMP") {
                let _ = std::fs::write(&dump, format!("vm session failed: {e:?}
"));
            }
            1
        }
    }
}

/// PLAN-064 B-HOST-I：`--internal-vm-exec-ace` 的会话体——与
/// [`run_internal_vm_session`] 同构，仅入口换成 `run_ace_entry_file`（通用
/// 入口会把 Node 源送进解释器；而放宽通用入口会波及经它启动的后端）。
fn run_internal_vm_session_ace(entry: &str) -> i32 {
    auto_ui_runtime::ui::iced::renderer::host_exit_window_begin();
    std::thread::Builder::new()
        .name("vm-session-stdin".into())
        .spawn(|| {
            use std::io::BufRead;
            #[cfg(feature = "ace-vue")]
            if auto_ui_runtime::ui::ace_node_desktop::verification_owns_stdin() {
                return;
            }
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                let Ok(line) = line else { break };
                #[cfg(feature = "ace-vue")]
                if line.starts_with('"') {
                    auto_ui_runtime::ui::ace_node_desktop::accept_surface_snapshot(&line);
                    continue;
                }
                #[cfg(feature = "ace-vue")]
                if line.starts_with("autoos.surface.caps\t") {
                    auto_ui_runtime::ui::ace_node_desktop::accept_surface_caps(&line);
                    continue;
                }
                // LAUNCHER-005 / PLAN-006: the desktop's answer to an `autoos.launch` intent.
                if line.starts_with("autoos.launch.result\t") {
                    auto_ui_runtime::ui::ace_node_desktop::accept_surface_receipt(&line);
                    continue;
                }
                let trimmed = line.trim();
                if trimmed == "q" || trimmed == "quit" || trimmed == "exit" {
                    auto_ui_runtime::ui::iced::renderer::request_host_exit();
                }
            }
            if auto_ui_runtime::ui::desktop_surface_client::enabled()
                && std::env::var_os("AUTO_UI_EVIDENCE_PATH").is_none()
            {
                auto_ui_runtime::ui::desktop_surface_client::mark_stdin_closed();
                auto_ui_runtime::ui::iced::renderer::request_host_exit();
            }
        })
        .expect("spawn vm stdin watcher");
    match auto_ui_tools::run_vm::run_ace_entry_file(entry) {
        Ok(_) => 0,
        Err(e) => {
            eprintln!("{}{e}", auto_ui_tools::proc_host::VM_SESSION_FATAL_PREFIX);
            1
        }
    }
}

/// PLAN-133：受管 VM HTTP 后端子进程——与 AutoMan `auto service --server vm`
/// （`serve_vm`）同一服务入口：`development` 档服务配置（监听
/// `AUTO_HTTP_PORT` 给出的 loopback 端口）经 `service_launch` 注入，入口在
/// 大栈线程上执行 `api.at`。service 模式下 bind 完成即翻 Ready 并带服务身份
/// （`/__auto/health/ready` 200）——宿主以此判定就绪。失败以非零码结束；宿主
/// 在就绪窗口内观察到退出即具名失败，不落入进程内后端。
#[allow(dead_code)]
fn run_internal_vm_http_server(entry: &str) -> i32 {
    let Some(port) = std::env::var("AUTO_HTTP_PORT")
        .ok()
        .and_then(|value| value.trim().parse::<u16>().ok())
    else {
        eprintln!("managed VM backend requires AUTO_HTTP_PORT");
        return 2;
    };
    let config = match auto_web::contract::resolve_service_config(
        &format!(r#"{{"profile":"development","listen":{{"port":{port}}}}}"#),
        None,
    ) {
        Ok(config) => std::sync::Arc::new(config),
        Err(err) => {
            eprintln!("managed VM backend service config: {err}");
            return 2;
        }
    };
    // 与 `serve_vm` 同款模块搜索目录注入：split 模式 api.at 的 `use types`
    // 从 `<工程>/src/front` 解析（评审 R-02）。工程根 = 入口所在 pac.at 目录。
    let front = std::path::Path::new(entry)
        .ancestors()
        .find(|dir| dir.join("pac.at").is_file())
        .map(|project| project.join("src").join("front"))
        .or_else(|| std::env::current_dir().ok().map(|cwd| cwd.join("src").join("front")));
    if let Some(front) = front.filter(|front| front.exists()) {
        let joined = front.to_string_lossy().to_string();
        let existing = std::env::var("AUTO_SOURCE_DIRS").unwrap_or_default();
        let combined = if existing.is_empty() {
            joined
        } else {
            format!("{existing};{joined}")
        };
        unsafe { std::env::set_var("AUTO_SOURCE_DIRS", combined) };
    }
    auto_web::http_server::reset_serve_state();
    auto_web::install_http_service_host_if_absent();
    let launch = auto_web::service_launch(config);
    let api = entry.to_string();
    let handle = std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .name("managed-vm-http-server".into())
        .spawn(move || {
            auto_host_runtime::host_runtime::http_service_launch::with_http_service_launch(
                Some(launch),
                || auto_ui_tools::run_vm::run_entry_file(&api),
            )
        })
        .expect("spawn managed VM HTTP server thread");
    match handle.join() {
        Ok(Ok(_)) => 0,
        Ok(Err(err)) => {
            eprintln!("managed VM backend failed: {err}");
            1
        }
        Err(_) => {
            eprintln!("managed VM backend thread panicked");
            1
        }
    }
}

/// 手写解析 theme{} lite 声明 JSON（父进程 serde_json::json! 组装的镜像；
/// project-model 无 serde 派生）。
fn parse_theme_lite(
    value: &serde_json::Value,
) -> Option<auto_project_model::generation_request::ThemeDeclLite> {
    let colors = value
        .get("colors")?
        .as_array()?
        .iter()
        .map(|pair| {
            let arr = pair.as_array()?;
            Some((
                arr.first()?.as_str()?.to_string(),
                arr.get(1)?.as_str()?.to_string(),
            ))
        })
        .collect::<Option<Vec<(String, String)>>>()?;
    Some(auto_project_model::generation_request::ThemeDeclLite {
        name: value.get("name").and_then(|v| v.as_str()).map(String::from),
        extends: value
            .get("extends")
            .and_then(|v| v.as_str())
            .map(String::from),
        mode: value.get("mode").and_then(|v| v.as_str()).map(String::from),
        colors,
    })
}
