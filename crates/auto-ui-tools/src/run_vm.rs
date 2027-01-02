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

use auto_host_runtime::file_session::FileWritePermissions;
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
pub fn run_entry_file(path: &str) -> auto_diagnostics::error::AutoResult<String> {
    auto_web::install_http_service_host_if_absent();
    // PLAN-112: VM 合并模式的结束进程授权门——必须在解释器（=VM 构造期
    // 快照宿主能力）之前按宿主策略登记。非法策略具名中止，不静默退回无门；
    // 未设置/allow-all = 迁移前无门行为逐字不变。
    auto_ui_runtime::native_proxy::install_vm_sys_kill_gate_from_env().map_err(|error| {
        auto_diagnostics::error::AutoError::Msg(format!("sys kill policy: {error}"))
    })?;
    let launch = auto_host_runtime::host_runtime::http_service_launch::current_http_service_launch();
    let code = std::fs::read_to_string(path).map_err(|e| format!("Failed to read file: {}", e))?;
    if auto_ui_runtime::has_ui_keywords(&code) {
        return execute_vm_entry(&code, Some(path), false);
    }
    let _ = (launch, path);
    Err(auto_diagnostics::error::AutoError::Msg(
        "ace.ui/vm-retired: legacy AutoVM non-UI script execution retired by PLAN-1317".into(),
    ))
}

/// PLAN-278（DEBT-023）：桌面外壳的 outproc 客户端入口（`--internal-desktop-shell
/// --autodesk-broker=<pipe>`）。装配编译壳包的五个面并接入 broker 管道；
/// 几何取自 `AUTO_SHELL_GEOM`（由桌面宿主在 spawn 时设置）。
///
/// 入口原在 AutoMan `auto run --autodesk-shell`（`cmd_autodesk.rs`），随 AutoMan
/// 80527ac 移除对 auto-ui 的依赖而消失；外壳客户端与编译壳包都在 auto-ui
/// 工作区，故入口落到本工具，AutoMan 不再介入。
pub fn run_desktop_shell(broker_pipe: &str) -> Result<(), String> {
    use auto_ui_runtime::ui::desktop_protocol::message::shell_face;
    let interpreted = std::env::var_os("AUTO_SHELL_PACK")
        .map(|p| std::path::Path::new(&p).is_dir())
        .unwrap_or(false);
    if interpreted {
        return Err(
            "ace.ui/vm-retired: interpreted `AUTO_SHELL_PACK` shell entry is retired; use compiled shell-pack"
                .to_string(),
        );
    }
    auto_ui_runtime::ui::desktop_protocol::shell_client::run_shell_outproc_with(
        broker_pipe,
        |g| {
            let mut faces = Vec::new();
            for (id, face_id, w, h) in [
                // The bar face is the full viewport: the bar sits at its bottom and
                // its popovers open upwards inside it (the host resizes it too).
                ("shell", shell_face::SHELL, g.viewport_w, g.viewport_h),
                (
                    "desktop",
                    shell_face::DESKTOP_SURFACE,
                    g.viewport_w,
                    g.viewport_h,
                ),
                ("switcher", shell_face::SWITCHER, g.viewport_w, g.viewport_h),
                (
                    "notification_center",
                    shell_face::NOTIFICATION_CENTER,
                    g.viewport_w,
                    g.viewport_h,
                ),
                ("dashboard", shell_face::DASHBOARD, g.viewport_w, g.viewport_h),
            ] {
                let face = shell_pack::mount_face(id, w, h)
                    .ok_or_else(|| format!("编译壳面（{id}）装载失败（覆盖门拒收）"))?;
                faces.push((face_id, face));
            }
            Ok(
                auto_ui_runtime::ui::desktop_protocol::shell_client::ShellFaces::from_faces(
                    g, faces,
                ),
            )
        },
    )
}

/// PLAN-064 B-HOST-I：桌面 ACE 派发的子会话入口（`--internal-vm-exec-ace`）。
///
/// 与 [`run_entry_file`] 的差异清单（以此为准，增删须同步）：
/// - **入口一律交 ACE 分支**。通用入口先按 `has_ui_keywords` 筛选
///   `widget`、`node` 和 `app`，专用入口跳过这一步。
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
pub fn run_ace_entry_file(path: &str) -> auto_diagnostics::error::AutoResult<String> {
    // LAUNCHER-005: `storage.get/set` of this app persist under the user state dir.
    #[cfg(feature = "ace-vue")]
    auto_ui_runtime::ui::ace_app_storage::bind(std::path::Path::new(path));
    auto_ui_runtime::native_proxy::install_vm_sys_kill_gate_from_env().map_err(|error| {
        auto_diagnostics::error::AutoError::Msg(format!("sys kill policy: {error}"))
    })?;
    let code = std::fs::read_to_string(path).map_err(|e| format!("Failed to read file: {}", e))?;
    if !ace_desktop_selected() {
        return Err(format!(
            "ace entry {path} requires AUTO_UI_ENGINE=ace|a2r|ac (no legacy VM fallback)"
        )
        .into());
    }
    execute_vm_entry(&code, Some(path), true)
}

/// 执行动态 UI 入口：托管时交宿主主线程，未托管在当前线程（= CLI 的
/// OS 主线程，迁移前行为）。
fn execute_vm_entry(
    code: &str,
    path: Option<&str>,
    load_desktop_backend: bool,
) -> auto_diagnostics::error::AutoResult<String> {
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
        // PLAN-157 (T-03 / D-01): Orthogonal `AUTO_UI_IMPL=rust|auto` dispatch.
        // Default (`rust` or unset) continues straight into the RACE lane with zero SDK probing.
        let ace_impl = match resolve_desktop_ace_impl() {
            Ok(v) => v,
            Err(error) => {
                record_ace_entry_trace_with_impl(
                    entry,
                    None,
                    "refused",
                    &[],
                    None,
                    None,
                    false,
                    false,
                    "impl_invalid",
                    Some(&error),
                    "invalid",
                    None,
                    None,
                    0,
                );
                return Err(error.into());
            }
        };
        if ace_impl == DesktopAceImpl::Auto {
            return execute_aace_desktop_entry(entry);
        }
        let plan = match resolve_ace_desktop_package_plan(entry) {
            Ok(plan) => plan,
            Err(error) => {
                record_ace_entry_trace(
                    entry,
                    None,
                    "refused",
                    &[],
                    None,
                    None,
                    false,
                    false,
                    "plan_failed",
                    Some(&error),
                );
                return Err(format!("ace node desktop package: {error}").into());
            }
        };
        let resolved_entry = plan.entry.as_path();
        let access = match desktop_file_manager_access(resolved_entry) {
            Ok(access) => access,
            Err(error) => {
                let message = error.to_string();
                record_ace_entry_trace(
                    resolved_entry,
                    plan.project_root.as_deref(),
                    if plan.is_package() { "package" } else { "single_file" },
                    &plan.reasons(),
                    None,
                    plan.back_api.as_deref(),
                    false,
                    false,
                    "access_failed",
                    Some(&message),
                );
                return Err(error);
            }
        };
        let file_access_granted = access.is_some();
        let access = access
            .as_ref()
            .map(|(root, writes)| (root.as_path(), *writes));
        // PLAN-1134 / PLAN-146：按实际产品根、已解析配置（含 `photo_root`）、
        // 受检后端（`resolve_back_api`）与多顶层前端单元识别包意图，进入统一包车道
        // （`prepare_checked_back_topology` → `load_app`）。独立单文件仍走单源入口；
        // 两条路都不静默回退旧 VM。
        if plan.is_package() {
            let reasons = plan.reasons();
            record_ace_entry_trace(
                resolved_entry,
                plan.project_root.as_deref(),
                "package",
                &reasons,
                None,
                plan.back_api.as_deref(),
                false,
                file_access_granted,
                "route_decided",
                None,
            );
            // The desktop starts the entry directly, so there is no AutoMan
            // request to supply the declared backend root to the child. Keep
            // the module loaded until the checked session has closed.
            let _external_backend = match plan.external_backend.as_deref()
                .filter(|_| load_desktop_backend && !file_access_granted)
            {
                Some(root) => match prepare_external_backend_from_root(root) {
                    Ok(loaded) => Some(loaded),
                    Err(error) => {
                        record_ace_entry_trace(
                            resolved_entry,
                            plan.project_root.as_deref(),
                            "package",
                            &reasons,
                            None,
                            plan.back_api.as_deref(),
                            false,
                            file_access_granted,
                            "backend_load_failed",
                            Some(&error),
                        );
                        return Err(format!("ace node desktop external backend: {error}").into());
                    }
                },
                None => None,
            };
            // PLAN-1134 / PLAN-146：拓扑由启动器显式选择并由 RAII 守卫管理生命周期
            // （merged=进程内零 TCP；split=受检 back proxy 真实回环 HTTP）。
            let topology_guard = match prepare_checked_back_topology_for_plan(&plan) {
                Ok(guard) => guard,
                Err(error) => {
                    record_ace_entry_trace(
                        resolved_entry,
                        plan.project_root.as_deref(),
                        "package",
                        &reasons,
                        None,
                        plan.back_api.as_deref(),
                        false,
                        file_access_granted,
                        "topology_failed",
                        Some(&error),
                    );
                    return Err(format!("ace node desktop topology: {error}").into());
                }
            };
            record_ace_entry_trace(
                resolved_entry,
                plan.project_root.as_deref(),
                "package",
                &reasons,
                Some(topology_guard.topology_name()),
                plan.back_api.as_deref(),
                topology_guard.photo_registered(),
                file_access_granted,
                "loader_entered",
                None,
            );
            let result: auto_diagnostics::error::AutoResult<String> =
                auto_ui_runtime::run_ace_node_desktop_app_entry_with_access(resolved_entry, access)
                    .map_err(|error| format!("ace node desktop app lane: {error}").into());
            match &result {
                Ok(_) => record_ace_entry_trace(
                    resolved_entry,
                    plan.project_root.as_deref(),
                    "package",
                    &reasons,
                    Some(topology_guard.topology_name()),
                    plan.back_api.as_deref(),
                    topology_guard.photo_registered(),
                    file_access_granted,
                    "completed",
                    None,
                ),
                Err(error) => {
                    let message = error.to_string();
                    record_ace_entry_trace(
                        resolved_entry,
                        plan.project_root.as_deref(),
                        "package",
                        &reasons,
                        Some(topology_guard.topology_name()),
                        plan.back_api.as_deref(),
                        topology_guard.photo_registered(),
                        file_access_granted,
                        "failed",
                        Some(&message),
                    );
                }
            }
            drop(topology_guard);
            return result;
        }
        record_ace_entry_trace(
            resolved_entry,
            plan.project_root.as_deref(),
            "single_file",
            &[],
            None,
            None,
            false,
            file_access_granted,
            "loader_entered",
            None,
        );
        let resolved_path_str = resolved_entry.to_string_lossy();
        let result: auto_diagnostics::error::AutoResult<String> =
            auto_ui_runtime::run_ace_node_desktop_entry_with_access(
                code,
                resolved_path_str.as_ref(),
                access,
            )
            .map_err(|error| format!("ace node desktop lane: {error}").into());
        match &result {
            Ok(_) => record_ace_entry_trace(
                resolved_entry,
                plan.project_root.as_deref(),
                "single_file",
                &[],
                None,
                None,
                false,
                file_access_granted,
                "completed",
                None,
            ),
            Err(error) => {
                let message = error.to_string();
                record_ace_entry_trace(
                    resolved_entry,
                    plan.project_root.as_deref(),
                    "single_file",
                    &[],
                    None,
                    None,
                    false,
                    file_access_granted,
                    "failed",
                    Some(&message),
                );
            }
        }
        return result;
    }
    let _ = (code, path);
    Err(
        "ace.ui/vm-retired: legacy VM dynamic UI is retired; use AUTO_UI_ENGINE=ace|a2r|ac"
            .into(),
    )
}

const CHECKED_DESKTOP_APP_ID: &str = "checked-desktop";
const ACE_ENTRY_TRACE_ENV: &str = "AUTO_UI_ACE_ENTRY_TRACE";
/// PLAN-157 (SD-157-01): Orthogonal implementation selector (`rust|auto`, default `rust`).
pub const ACE_IMPL_ENV: &str = "AUTO_UI_IMPL";
/// PLAN-157: Offline `m8.aace-sdk/1` root passed by `ui-desktop --ace-impl=auto`.
pub const AACE_SDK_ROOT_ENV: &str = "AUTO_AACE_SDK_ROOT";
/// PLAN-157: Optional override for isolated AACE cache base root.
pub const AACE_CACHE_ROOT_ENV: &str = "AUTO_AACE_CACHE_ROOT";

/// PLAN-157 (D-01): Orthogonal implementation track for `auto-ui-tool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopAceImpl {
    Rust,
    Auto,
}

impl DesktopAceImpl {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Auto => "auto",
        }
    }
}

/// Resolve `AUTO_UI_IMPL` (unset -> `Auto` [AACE default], `"auto"` -> `Auto`, `"rust"` -> `Rust` [RACE escape hatch], else fail-closed).
pub fn resolve_desktop_ace_impl() -> Result<DesktopAceImpl, String> {
    let raw = match std::env::var(ACE_IMPL_ENV) {
        Ok(v) => v,
        Err(_) => return Ok(DesktopAceImpl::Auto),
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "rust" => Ok(DesktopAceImpl::Rust),
        "auto" => Ok(DesktopAceImpl::Auto),
        _ => Err(format!(
            "aace.cli/invalid-impl: {ACE_IMPL_ENV}=`{raw}` unsupported (expected `auto|rust`); no RACE fallback"
        )),
    }
}

fn desktop_cache_target_triple() -> &'static str {
    let host = auto_host_runtime::aace_cli::AACE_HOST_TARGET;
    if !host.is_empty() {
        host
    } else if cfg!(target_os = "linux") {
        "linux-unknown"
    } else if cfg!(windows) {
        "windows-unknown"
    } else {
        "host-unknown"
    }
}

/// PLAN-157 (D-04 / NC-05): Derive AACE-only cache namespace disjoint from RACE cache.
pub fn derive_aace_desktop_cache_dir(
    base_root: &Path,
    sdk_digest: &str,
    engine: &str,
) -> Result<PathBuf, String> {
    let short = sdk_digest.trim();
    if short.len() < 12 || !short.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "aace.cache/invalid-digest: expected hex sdk_digest (>=12 chars), got `{sdk_digest}`"
        ));
    }
    let eng = engine.trim().to_ascii_lowercase();
    if !matches!(eng.as_str(), "ace" | "a2r" | "ac") {
        return Err(format!("aace.cache/invalid-engine: `{engine}`"));
    }
    Ok(base_root
        .join("cache")
        .join("aace")
        .join(desktop_cache_target_triple())
        .join(&short[..16.min(short.len())])
        .join(eng))
}

/// PLAN-157 (NC-05): Reference RACE cache namespace for disjointness checks.
pub fn derive_race_desktop_cache_dir(base_root: &Path, engine: &str) -> PathBuf {
    base_root
        .join("cache")
        .join("race")
        .join(desktop_cache_target_triple())
        .join("race-default")
        .join(engine.trim().to_ascii_lowercase())
}

/// PLAN-299 (AACE-U1 / Root Cause E): Resolve official `packages/themes/themes.at`
/// when an entry file imports `use themes.themes:` (searches entry ancestors first,
/// then the `auto-ui` workspace root).
pub fn discover_aace_theme_package(entry: &Path) -> Option<PathBuf> {
    let src = std::fs::read_to_string(entry).ok()?;
    let needs_themes = src.lines().any(|line| {
        let trimmed = line.trim();
        trimmed.starts_with("use themes.themes") || trimmed.starts_with("use themes:")
    });
    if !needs_themes {
        return None;
    }
    let start_dir = auto_ui_runtime::ui::aace_aav_engine::non_empty_parent(entry);
    for anc in start_dir.ancestors() {
        let cand = anc.join("packages").join("themes").join("themes.at");
        if cand.is_file() {
            return Some(cand);
        }
        let sibling = anc
            .join("auto-ui")
            .join("packages")
            .join("themes")
            .join("themes.at");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    let repo_cand = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packages")
        .join("themes")
        .join("themes.at");
    repo_cand.is_file().then_some(repo_cand)
}

/// PLAN-157 (T-03) + PLAN-299 (AACE-U1): Fail-closed AACE desktop execution arm
/// (`AUTO_UI_IMPL=auto`). Validates the offline `m8.aace-sdk/1` manifest, allocates
/// a RACE-disjoint cache directory, invokes the SDK compiler and pure-Auto
/// `bin/aav age-dispatch` (zero RACE calls), and records an entry trace asserting
/// `ace_impl = "auto"` & `race_invocations = 0`.
fn execute_aace_desktop_entry(entry: &Path) -> auto_diagnostics::error::AutoResult<String> {
    let engine = std::env::var("AUTO_UI_ENGINE")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let sdk_root_raw = match crate::aace_desktop::discover_sdk_root(None, None) {
        Some(v) => v,
        None => {
            let err = format!(
                "aace.sdk/missing-root: {ACE_IMPL_ENV}=auto requires {AACE_SDK_ROOT_ENV}, AUTO_AACE_SDK, AUTO_AACE_HOME, or ~/.auto/aace/sdk; no RACE fallback"
            );
            record_ace_entry_trace_with_impl(
                entry,
                None,
                "aace_refused",
                &[],
                None,
                None,
                false,
                false,
                "sdk_missing",
                Some(&err),
                "auto",
                None,
                None,
                0,
            );
            return Err(err.into());
        }
    };
    let validated = match auto_host_runtime::aace_cli::validate_sdk_manifest(&sdk_root_raw) {
        Ok(v) => v,
        Err(e) => {
            let err = format!("aace.sdk/validation-failed: {e}; no RACE fallback");
            record_ace_entry_trace_with_impl(
                entry,
                None,
                "aace_refused",
                &[],
                None,
                None,
                false,
                false,
                "sdk_invalid",
                Some(&err),
                "auto",
                None,
                None,
                0,
            );
            return Err(err.into());
        }
    };
    // PLAN-157 (TOCTOU guard): if host pinned `AUTO_AACE_SDK_DIGEST`, require exact match.
    if let Ok(expected_digest) = std::env::var("AUTO_AACE_SDK_DIGEST") {
        let expected_digest = expected_digest.trim();
        if !expected_digest.is_empty() && expected_digest != validated.manifest.sdk_digest {
            let err = format!(
                "aace.sdk/digest-mismatch: host expected `{:.16}` but SDK validated `{:.16}`; no RACE fallback",
                expected_digest, validated.manifest.sdk_digest
            );
            record_ace_entry_trace_with_impl(
                entry,
                None,
                "aace_refused",
                &[],
                None,
                None,
                false,
                false,
                "sdk_digest_mismatch",
                Some(&err),
                "auto",
                Some(&validated.manifest.sdk_digest),
                None,
                0,
            );
            return Err(err.into());
        }
    }

    let cache_base = std::env::var_os(AACE_CACHE_ROOT_ENV)
        .filter(|v| !v.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("auto-ui-aace"));
    let cache_dir = derive_aace_desktop_cache_dir(
        &cache_base,
        &validated.manifest.sdk_digest,
        &engine,
    )
    .map_err(|e| auto_diagnostics::error::AutoError::Msg(e))?;
    let race_dir = derive_race_desktop_cache_dir(&cache_base, &engine);
    if cache_dir == race_dir || cache_dir.starts_with(&race_dir) || race_dir.starts_with(&cache_dir)
    {
        return Err("aace.cache/overlap: AACE cache namespace overlaps RACE cache".into());
    }
    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("aace.cache/mkdir {}: {e}", cache_dir.display()))?;
    let cache_ns = cache_dir.to_string_lossy().into_owned();
    let sdk_digest = validated.manifest.sdk_digest.as_str();

    // Native Rust AACE desktop pipeline path (default for `AUTO_UI_IMPL=auto`; zero Python, zero RACE):
    // Maps `ace` -> AAV, `ac` -> AAC Release, `a2r` -> AA2R Release.
    // Set `AUTO_UI_AACE_PIPELINE=aav-dispatch` (or `legacy`) to explicitly exercise the direct
    // `bin/aav age-dispatch` path.
    let use_legacy_dispatch = std::env::var("AUTO_UI_AACE_PIPELINE")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "aav-dispatch" | "legacy"))
        .unwrap_or(false);
    if !use_legacy_dispatch {
        let backend = match engine.as_str() {
            "ace" => crate::aace_desktop::AaceDesktopBackend::Aav,
            "ac" => crate::aace_desktop::AaceDesktopBackend::Aac,
            "a2r" => crate::aace_desktop::AaceDesktopBackend::Aa2r,
            other => {
                let err = format!(
                    "aace.desktop/unsupported: unknown engine `{other}` for native AACE pipeline; no RACE fallback"
                );
                record_ace_entry_trace_with_impl(
                    entry,
                    None,
                    "aace_refused",
                    &["unknown_engine"],
                    None,
                    None,
                    false,
                    false,
                    "lane_unsupported",
                    Some(&err),
                    "auto",
                    Some(sdk_digest),
                    Some(&cache_ns),
                    0,
                );
                return Err(err.into());
            }
        };
        let self_check = std::env::var("AUTO_UI_AACE_HEADLESS_VERIFY").as_deref() == Ok("1");
        match crate::aace_desktop::execute_native_cached_entry(
            entry,
            backend,
            &validated,
            &cache_dir,
            self_check,
        ) {
            Ok((summary, stdout)) => {
                let tag = format!("aace_native_{}", backend.as_str());
                record_ace_entry_trace_with_impl(
                    entry,
                    None,
                    &tag,
                    &["pure_rust_aace_pipeline"],
                    None,
                    None,
                    false,
                    false,
                    "aace_native_executed",
                    None,
                    "auto",
                    Some(sdk_digest),
                    Some(&cache_ns),
                    0,
                );
                return Ok(format!(
                    "aace.native/{}/ok: exe={} sha256={} reused={} race_invocations=0 stdout={}",
                    backend.as_str(),
                    summary.executable,
                    &summary.sha256[..summary.sha256.len().min(12)],
                    summary.reused,
                    stdout
                ));
            }
            Err(err) => {
                let msg = format!("{err}; no RACE fallback");
                record_ace_entry_trace_with_impl(
                    entry,
                    None,
                    "aace_refused",
                    &["aace_native_pipeline_failed"],
                    None,
                    None,
                    false,
                    false,
                    "aace_native_failed",
                    Some(&msg),
                    "auto",
                    Some(sdk_digest),
                    Some(&cache_ns),
                    0,
                );
                return Err(msg.into());
            }
        }
    }

    // NC-04: AAC desktop lane is scheduled for Wave 3; fail closed with zero RACE calls.
    if engine == "ac" {
        let err = format!(
            "aace.desktop/unsupported: AAC desktop lane (`{engine}`) is scheduled for Wave 3 (sdk={:.12}); no RACE fallback",
            sdk_digest
        );
        record_ace_entry_trace_with_impl(
            entry,
            None,
            "aace_refused",
            &["wave3_aac_pending"],
            None,
            None,
            false,
            false,
            "lane_unsupported",
            Some(&err),
            "auto",
            Some(sdk_digest),
            Some(&cache_ns),
            0,
        );
        return Err(err.into());
    }

    // PLAN-299 / PLAN-300 (AACE-U1 / AACE-U2): For `ace` (AAV) lane, compile and execute
    // directly on pure-Auto `bin/aav age-dispatch` (zero RACE calls, zero leaks).
    let theme_pkg = discover_aace_theme_package(entry);
    if engine == "ace" {
        let wrap_aace_err = |compile_err: String| -> String {
            if let Some(tp) = &theme_pkg {
                if compile_err.contains("source.module-missing") {
                    return format!(
                        "aace.ui/theme-dsl-unsupported: resolved theme package `{}` for `{}` but frozen SDK ({:.12}) does not yet parse `pub theme` declarations ({compile_err}); no RACE fallback",
                        tp.display(),
                        entry.display(),
                        sdk_digest
                    );
                }
            }
            compile_err
        };

        if std::env::var("AUTO_UI_AACE_HEADLESS_VERIFY").as_deref() == Ok("1") {
            match auto_ui_runtime::ui::aace_aav_engine::AaceAavEngine::compile_with_validated_sdk(
                validated.clone(),
                entry,
                &cache_dir,
            ) {
                Ok(mut aav_engine) => match aav_engine.mount("i0") {
                    Ok(_gen_id) => {
                        let receipt = aav_engine.receipt();
                        let summary = format!(
                            "aace.aav/mounted: sdk={:.12} abc={}B steps={} live_allocs={} race_invocations={}",
                            receipt.sdk_digest,
                            receipt.abc_bytes,
                            receipt.steps,
                            receipt.live_allocs,
                            receipt.race_invocations
                        );
                        record_ace_entry_trace_with_impl(
                            entry,
                            None,
                            "aace_aav",
                            &["pure_auto_aav_mounted"],
                            None,
                            None,
                            false,
                            false,
                            "aace_aav_mounted",
                            None,
                            "auto",
                            Some(sdk_digest),
                            Some(&cache_ns),
                            0,
                        );
                        return Ok(summary);
                    }
                    Err(mount_err) => {
                        record_ace_entry_trace_with_impl(
                            entry,
                            None,
                            "aace_refused",
                            &["aace_aav_mount_failed"],
                            None,
                            None,
                            false,
                            false,
                            "aace_aav_failed",
                            Some(&mount_err),
                            "auto",
                            Some(sdk_digest),
                            Some(&cache_ns),
                            0,
                        );
                        return Err(mount_err.into());
                    }
                },
                Err(compile_err) => {
                    let err = wrap_aace_err(compile_err);
                    record_ace_entry_trace_with_impl(
                        entry,
                        None,
                        "aace_refused",
                        &["aace_checked_fail_closed"],
                        None,
                        None,
                        false,
                        false,
                        "aace_unsupported",
                        Some(&err),
                        "auto",
                        Some(sdk_digest),
                        Some(&cache_ns),
                        0,
                    );
                    return Err(err.into());
                }
            }
        }

        // PLAN-300 (AACE-U2): Launch the live zero-RACE AACE AAV desktop window directly.
        match auto_ui_runtime::run_ace_node_desktop_aace_aav_entry(
            validated.clone(),
            entry,
            &cache_dir,
        ) {
            Ok(summary) => {
                record_ace_entry_trace_with_impl(
                    entry,
                    None,
                    "aace_aav",
                    &["pure_auto_aav_window"],
                    None,
                    None,
                    false,
                    false,
                    "aace_aav_window_closed",
                    None,
                    "auto",
                    Some(sdk_digest),
                    Some(&cache_ns),
                    0,
                );
                return Ok(summary);
            }
            Err(window_err) => {
                let err = wrap_aace_err(window_err);
                record_ace_entry_trace_with_impl(
                    entry,
                    None,
                    "aace_refused",
                    &["aace_checked_fail_closed"],
                    None,
                    None,
                    false,
                    false,
                    "aace_unsupported",
                    Some(&err),
                    "auto",
                    Some(sdk_digest),
                    Some(&cache_ns),
                    0,
                );
                return Err(err.into());
            }
        }
    }

    // Invoke frozen AACE SDK frontend check for `a2r` in a stripped environment (zero RACE calls).
    // PLAN-299 (Phase 1 review Note #1): normalize bare relative filename empty parent "" -> ".".
    let project_dir = auto_ui_runtime::ui::aace_aav_engine::non_empty_parent(entry);
    let stem = entry
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("app");
    let report_path = cache_dir.join(format!("check-{stem}-{}.txt", std::process::id()));
    let mut cmd = std::process::Command::new(&validated.aac_path);
    cmd.env_clear()
        .current_dir(project_dir)
        .env("A2X_RT_BUDGET", "2199023255552")
        .env("AAC1047_STEPS", "200000000")
        .env("AAC1047_PROJECT", project_dir)
        .env("AAC1047_PACKAGE", stem)
        .env(
            "AAC1047_SYS_TARGET",
            if cfg!(windows) { "Windows" } else { "Linux" },
        )
        .env("AAC1047_INVENTORY", stem)
        .env("AAC1047_OUTPUT", &report_path)
        .env("AAC1047_TYPED", "1")
        .env("AAC1047_HIR", "verify");
    let out = cmd
        .output()
        .map_err(|e| format!("aace.aac/spawn {}: {e}", validated.aac_path.display()))?;
    let report = std::fs::read_to_string(&report_path).unwrap_or_default();
    let _ = std::fs::remove_file(&report_path);
    let first_line = report.lines().next().unwrap_or("").trim();

    let err = if !out.status.success() || first_line.starts_with("ERROR ") || first_line.is_empty() {
        if let Some(tp) = &theme_pkg {
            if first_line.contains("source.module-missing") {
                format!(
                    "aace.ui/theme-dsl-unsupported: resolved theme package `{}` for `{}` but frozen SDK ({:.12}) rejected check ({first_line}); no RACE fallback",
                    tp.display(),
                    entry.display(),
                    sdk_digest
                )
            } else {
                format!(
                    "aace.desktop/unsupported: AACE SDK ({:.12}) rejected `{}` at check stage ({first_line}); no RACE fallback",
                    sdk_digest,
                    entry.display()
                )
            }
        } else {
            format!(
                "aace.desktop/unsupported: AACE SDK ({:.12}) rejected `{}` at check stage ({first_line}); no RACE fallback",
                sdk_digest,
                entry.display()
            )
        }
    } else {
        format!(
            "aace.desktop/unsupported: AACE SDK ({:.12}) verified `{}` ({first_line}), but AA2R widget ui980 lowering for `{engine}` is pending upstream AACE-L1; no RACE fallback",
            sdk_digest,
            entry.display()
        )
    };
    record_ace_entry_trace_with_impl(
        entry,
        None,
        "aace_refused",
        &["aace_checked_fail_closed"],
        None,
        None,
        false,
        false,
        "aace_unsupported",
        Some(&err),
        "auto",
        Some(sdk_digest),
        Some(&cache_ns),
        0,
    );
    Err(err.into())
}

/// `pac.at` 中顶层 `photo_root` 声明的解析状态。
#[derive(Debug, Clone, PartialEq, Eq)]
enum PhotoRootDecl {
    /// 未声明 `photo_root`。
    Absent,
    /// 已声明 `photo_root`：`None` 表示显式空串（由 `AUTO_PHOTO_ROOT` 提供或诚实空图库），
    /// `Some(dir)` 表示已按受检约定解析并校验后的照片根目录。
    Declared(Option<String>),
}

/// PLAN-146：ACE 桌面入口的包意图分流结果。
#[derive(Debug, Clone, PartialEq, Eq)]
struct AceDesktopPackagePlan {
    entry: PathBuf,
    project_root: Option<PathBuf>,
    has_manifest: bool,
    has_sibling_units: bool,
    back_api: Option<PathBuf>,
    rust_backend: bool,
    external_backend: Option<PathBuf>,
    photo_root: PhotoRootDecl,
}

impl AceDesktopPackagePlan {
    fn is_package(&self) -> bool {
        self.has_sibling_units
            || self.back_api.is_some()
            || matches!(self.photo_root, PhotoRootDecl::Declared(_))
    }

    fn reasons(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.has_sibling_units {
            out.push("sibling_units");
        }
        if self.back_api.is_some() {
            out.push("back_api");
        }
        if matches!(self.photo_root, PhotoRootDecl::Declared(_)) {
            out.push("photo_root");
        }
        out
    }
}

fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(s) = path.to_str() {
            if let Some(rest) = s.strip_prefix(r"\\?\") {
                if !rest.starts_with(r"UNC\") {
                    return PathBuf::from(rest);
                }
            }
        }
    }
    path
}

fn resolve_entry_path(entry: &Path) -> Result<PathBuf, String> {
    let raw = entry.to_string_lossy();
    if raw.trim().is_empty() {
        return Err("entry path is empty".into());
    }
    if raw.contains('\0') {
        return Err("entry path contains NUL byte".into());
    }
    let abs = if entry.is_absolute() {
        entry.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(entry))
            .map_err(|error| format!("resolve desktop entry {}: {error}", entry.display()))?
    };
    let resolved = strip_windows_verbatim_prefix(abs.canonicalize().unwrap_or(abs));
    if resolved.is_dir() {
        return Err(format!(
            "entry path `{}` is a directory, expected a source file",
            entry.display()
        ));
    }
    Ok(resolved)
}

fn normalize_rel_dir(raw: &str) -> Option<PathBuf> {
    let trimmed = raw
        .trim()
        .trim_start_matches("./")
        .trim_start_matches(".\\")
        .trim_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    let rel = PathBuf::from(trimmed);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    Some(rel)
}

fn descriptor_declared_front_dir(
    descriptor: &auto_project_model::descriptor::ProjectDescriptor,
) -> Option<PathBuf> {
    for node in &descriptor.raw_nodes {
        if node.head == "app" && node.name.as_deref() == Some("front") {
            if let Some(prop) = node.props.iter().find(|p| p.key == "path" || p.key == "dir") {
                if let Some(rel) = normalize_rel_dir(&prop.value.to_astr()) {
                    return Some(rel);
                }
            }
        }
    }
    for prop in &descriptor.raw_props {
        if prop.key == "front" {
            if let Some(val) = prop.value.as_ref() {
                if let Some(rel) = normalize_rel_dir(&val.to_astr()) {
                    return Some(rel);
                }
            }
        }
    }
    None
}

/// 入口文件是否位于工程根的受检前端位置（`<root>/<file>`、`<root>/front/<file>`、
/// `<root>/src/front/<file>` 或 `pac.at` 显式声明的前端目录）。避免把落在父级仓库
/// 任意子目录（如 `tests/`、`scratch/`）的独立单文件误认成该父工程的前端入口。
fn entry_matches_project_front(
    abs_entry: &Path,
    project_root: &Path,
    declared_front: Option<&Path>,
) -> bool {
    let Ok(rel) = abs_entry.strip_prefix(project_root) else {
        return false;
    };
    let Some(parent) = rel.parent() else {
        return false;
    };
    if parent.as_os_str().is_empty()
        || parent == Path::new("front")
        || parent == Path::new("src/front")
    {
        return true;
    }
    if let Some(custom) = declared_front {
        if parent == custom {
            return true;
        }
    }
    false
}

/// 按受检约定校验并规范化照片根目录：拒绝 NUL、父目录越界（`..`）、Windows 根相对/
/// 驱动器相对逃逸（`/foo`、`\foo`、`C:rel`）、沿最深已存在祖先越出工程根的符号链接
/// 以及指向普通文件或位于普通文件之下的路径；空目录与当前不存在的合法子目录保留既有
/// `photo_service` 诚实空图库语义。
fn validate_photo_root_path(raw: &str, project_root: Option<&Path>) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.contains('\0') {
        return Err("photo_root contains NUL byte".into());
    }
    let path = Path::new(trimmed);
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(format!(
            "photo_root `{trimmed}` must not contain parent-dir traversal (`..`)"
        ));
    }
    if !path.is_absolute()
        && path.components().any(|component| {
            matches!(
                component,
                std::path::Component::RootDir | std::path::Component::Prefix(_)
            )
        })
    {
        return Err(format!(
            "photo_root `{trimmed}` must be a clean relative or full absolute directory path"
        ));
    }
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else if let Some(root) = project_root {
        let joined = root.join(path);
        let canon_root = root
            .canonicalize()
            .map_err(|error| format!("resolve project root {}: {error}", root.display()))?;
        let existing_ancestor = joined.ancestors().find(|candidate| candidate.exists()).ok_or_else(
            || {
                format!(
                    "relative photo_root `{trimmed}` has no resolvable ancestor under {}",
                    root.display()
                )
            },
        )?;
        if !existing_ancestor.is_dir() {
            return Err(format!(
                "photo_root `{}` must name a directory, not a file",
                joined.display()
            ));
        }
        let canon_ancestor = existing_ancestor
            .canonicalize()
            .map_err(|error| format!("resolve photo_root `{trimmed}`: {error}"))?;
        if !canon_ancestor.starts_with(&canon_root) {
            return Err(format!(
                "relative photo_root `{trimmed}` escapes project root {}",
                root.display()
            ));
        }
        if existing_ancestor == joined {
            strip_windows_verbatim_prefix(canon_ancestor)
        } else {
            let tail = joined
                .strip_prefix(existing_ancestor)
                .map_err(|_| format!("resolve relative photo_root `{trimmed}`"))?;
            strip_windows_verbatim_prefix(canon_ancestor.join(tail))
        }
    } else {
        let abs = std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .map_err(|error| format!("resolve photo_root `{trimmed}`: {error}"))?;
        strip_windows_verbatim_prefix(abs)
    };
    if let Some(existing_ancestor) = resolved.ancestors().find(|candidate| candidate.exists()) {
        if !existing_ancestor.is_dir() {
            return Err(format!(
                "photo_root `{}` must name a directory, not a file",
                resolved.display()
            ));
        }
    }
    Ok(resolved.to_string_lossy().into_owned())
}

fn parse_photo_root_from_manifest(
    pac_path: &Path,
    project_root: &Path,
    descriptor: &auto_project_model::descriptor::ProjectDescriptor,
) -> Result<PhotoRootDecl, String> {
    if let Some(unsupported) = descriptor
        .unsupported
        .iter()
        .find(|u| u.key.as_deref() == Some("photo_root"))
    {
        return Err(format!(
            "invalid photo_root declaration in {} (line {}): {}",
            pac_path.display(),
            unsupported.line,
            unsupported.raw
        ));
    }
    let statically_declared = descriptor
        .provenance
        .iter()
        .any(|(key, _)| *key == "photo_root");
    if !statically_declared && descriptor.unsupported.is_empty() {
        return Ok(PhotoRootDecl::Absent);
    }
    let mut probe = auto_val::Obj::new();
    probe.set("port", auto_val::Value::Str(auto_val::AutoStr::from("win32")));
    let config = auto_ace_config::config::AutoConfig::from_file(pac_path, &probe).map_err(|err| {
        format!(
            "invalid package manifest {}: {err}",
            pac_path.display()
        )
    })?;
    if !config.root.has_prop("photo_root") {
        return Ok(PhotoRootDecl::Absent);
    }
    match config.root.get_prop_of("photo_root") {
        auto_val::Value::Str(s) => {
            if s.as_str().trim().is_empty() {
                Ok(PhotoRootDecl::Declared(None))
            } else {
                Ok(PhotoRootDecl::Declared(Some(validate_photo_root_path(
                    s.as_str(),
                    Some(project_root),
                )?)))
            }
        }
        auto_val::Value::String(s) => {
            if s.as_str().trim().is_empty() {
                Ok(PhotoRootDecl::Declared(None))
            } else {
                Ok(PhotoRootDecl::Declared(Some(validate_photo_root_path(
                    s.as_str(),
                    Some(project_root),
                )?)))
            }
        }
        other => Err(format!(
            "invalid photo_root in {}: expected string value, found {}",
            pac_path.display(),
            other.repr()
        )),
    }
}

/// PLAN-146：从真实产品根、已有 `pac.at` 解析、`resolve_back_api` 与多顶层单元判据计算
/// ACE 桌面入口的包意图；无效包描述、非法 `photo_root` 或缺 `api.at` 的外置后端具名拒绝。
fn resolve_ace_desktop_package_plan(entry: &Path) -> Result<AceDesktopPackagePlan, String> {
    let abs_entry = resolve_entry_path(entry)?;
    let siblings = has_sibling_units(&abs_entry);
    let candidates: Vec<PathBuf> = abs_entry
        .ancestors()
        .skip(1)
        .take(3)
        .map(Path::to_path_buf)
        .collect();

    // 1. 优先识别带 `pac.at` 的实际产品根（且入口落在该工程的前端布局内）。
    for dir in &candidates {
        let pac_path = dir.join("pac.at");
        if !pac_path.exists() {
            continue;
        }
        if !pac_path.is_file() {
            if entry_matches_project_front(&abs_entry, dir, None) {
                return Err(format!(
                    "invalid package manifest {}: expected a regular file",
                    pac_path.display()
                ));
            }
            continue;
        }
        let parsed = auto_project_model::parse_file(&pac_path);
        match parsed {
            Ok(descriptor) => {
                let declared_front = descriptor_declared_front_dir(&descriptor);
                if !entry_matches_project_front(&abs_entry, dir, declared_front.as_deref()) {
                    continue;
                }
                if let Some(unsupported) = descriptor
                    .unsupported
                    .iter()
                    .find(|u| u.key.as_deref() == Some("back"))
                {
                    return Err(format!(
                        "invalid back declaration in {} (line {}): {}",
                        pac_path.display(),
                        unsupported.line,
                        unsupported.raw
                    ));
                }
                let photo_root = parse_photo_root_from_manifest(&pac_path, dir, &descriptor)?;
                let back_api = auto_ace_config::config::resolve_back_api(dir);
                let use_rust_backend = match descriptor
                    .raw_props
                    .iter()
                    .rfind(|property| property.key == "desktop_api")
                {
                    Some(property) => match property.value.as_ref() {
                        Some(auto_val::Value::Str(value)) if value.as_str() == "av" => false,
                        _ => {
                            return Err(format!(
                                "desktop_api must be \"av\" in {} (line {})",
                                pac_path.display(),
                                property.line
                            ));
                        }
                    },
                    None => descriptor.runtime.api.as_deref() == Some("rust"),
                };
                if let Some(unsupported) = descriptor
                    .unsupported
                    .iter()
                    .find(|item| item.key.as_deref() == Some("desktop_api"))
                {
                    return Err(format!(
                        "invalid desktop_api declaration in {} (line {}): {}",
                        pac_path.display(),
                        unsupported.line,
                        unsupported.raw
                    ));
                }
                if back_api.is_none() {
                    if let Some(ext) = descriptor.external_backend.as_deref() {
                        return Err(format!(
                            "declared external backend `{ext}` in {} has no api.at",
                            pac_path.display()
                        ));
                    }
                }
                let external_backend = descriptor.external_backend.as_deref().map(|path| dir.join(path));
                return Ok(AceDesktopPackagePlan {
                    entry: abs_entry,
                    project_root: Some(dir.clone()),
                    has_manifest: true,
                    has_sibling_units: siblings,
                    rust_backend: use_rust_backend
                        && descriptor.external_backend.is_none()
                        && back_api.is_some(),
                    back_api,
                    external_backend,
                    photo_root,
                });
            }
            Err(error) => {
                if entry_matches_project_front(&abs_entry, dir, None) {
                    return Err(format!(
                        "invalid package manifest {}: {error}",
                        pac_path.display()
                    ));
                }
            }
        }
    }

    // 2. 无 `pac.at` 时仍兼容 `<root>/src/front/app.at` + `<root>/src/back/api.at`
    //    （及 `<root>/front/app.at` + `<root>/back/api.at`、`<root>/app.at` + `<root>/back/api.at`）
    //    受检布局，由外向内优先选实际工程根（而非 `<root>/src`）。
    for dir in candidates.iter().rev() {
        if !entry_matches_project_front(&abs_entry, dir, None) {
            continue;
        }
        if let Some(api) = auto_ace_config::config::resolve_back_api(dir) {
            return Ok(AceDesktopPackagePlan {
                entry: abs_entry,
                project_root: Some(dir.clone()),
                has_manifest: false,
                has_sibling_units: siblings,
                back_api: Some(api),
                rust_backend: false,
                external_backend: None,
                photo_root: PhotoRootDecl::Absent,
            });
        }
    }

    let fallback_root = if siblings {
        candidates
            .iter()
            .rev()
            .find(|dir| entry_matches_project_front(&abs_entry, dir, None))
            .cloned()
    } else {
        None
    };

    Ok(AceDesktopPackagePlan {
        entry: abs_entry,
        project_root: fallback_root,
        has_manifest: false,
        has_sibling_units: siblings,
        back_api: None,
        rust_backend: false,
        external_backend: None,
        photo_root: PhotoRootDecl::Absent,
    })
}

#[allow(clippy::too_many_arguments)]
fn record_ace_entry_trace(
    entry: &Path,
    project_root: Option<&Path>,
    lane: &str,
    reasons: &[&str],
    topology: Option<&str>,
    back_api: Option<&Path>,
    photo_registered: bool,
    file_access_granted: bool,
    stage: &str,
    error: Option<&str>,
) {
    let race_invocations = u64::from(matches!(stage, "loader_entered" | "completed" | "failed"));
    record_ace_entry_trace_with_impl(
        entry,
        project_root,
        lane,
        reasons,
        topology,
        back_api,
        photo_registered,
        file_access_granted,
        stage,
        error,
        "rust",
        None,
        None,
        race_invocations,
    );
}

#[allow(clippy::too_many_arguments)]
fn record_ace_entry_trace_with_impl(
    entry: &Path,
    project_root: Option<&Path>,
    lane: &str,
    reasons: &[&str],
    topology: Option<&str>,
    back_api: Option<&Path>,
    photo_registered: bool,
    file_access_granted: bool,
    stage: &str,
    error: Option<&str>,
    ace_impl: &str,
    sdk_digest: Option<&str>,
    cache_namespace: Option<&str>,
    race_invocations: u64,
) {
    let Some(trace_path) = std::env::var_os(ACE_ENTRY_TRACE_ENV)
        .filter(|v| !v.to_string_lossy().trim().is_empty())
    else {
        return;
    };
    let path = PathBuf::from(trace_path);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned());
    let record = serde_json::json!({
        "pid": std::process::id(),
        "exe": exe,
        "ace_impl": ace_impl,
        "sdk_digest": sdk_digest,
        "cache_namespace": cache_namespace,
        "race_invocations": race_invocations,
        "entry": entry.to_string_lossy(),
        "project_root": project_root.map(|p| p.to_string_lossy().into_owned()),
        "lane": lane,
        "reasons": reasons,
        "topology": topology,
        "back_api": back_api.map(|p| p.to_string_lossy().into_owned()),
        "photo_registered": photo_registered,
        "photo_app_id": photo_registered.then_some(CHECKED_DESKTOP_APP_ID),
        "file_access_granted": file_access_granted,
        "stage": stage,
        "error": error,
    });
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{record}");
    }
}

/// PLAN-146：受检后端拓扑守卫——Drop 时按实际会话生命周期回收 split 回环代理
/// （摘除 app 路由并等待会话线程退出）、移除进程内照片登记并还原 `CHECKED_BACK_SPLIT_ENV`。
#[cfg(feature = "ace-vue")]
struct CheckedBackTopologyGuard {
    topology: &'static str,
    app_id: String,
    proxy: Option<auto_ui_runtime::native_proxy::RunningProxy>,
    _rust_backend: Option<auto_ui_runtime::native_proxy::CheckedRustBackend>,
    registered_merged_photos: bool,
    photo_registered: bool,
    prev_split_env: Option<std::ffi::OsString>,
}

#[cfg(feature = "ace-vue")]
impl CheckedBackTopologyGuard {
    fn topology_name(&self) -> &'static str {
        self.topology
    }

    fn photo_registered(&self) -> bool {
        self.photo_registered
    }
}

#[cfg(feature = "ace-vue")]
impl Drop for CheckedBackTopologyGuard {
    fn drop(&mut self) {
        if let Some(proxy) = self.proxy.take() {
            if let Some(handle) = proxy.remove_app(&self.app_id) {
                let _ = handle.join();
            }
        }
        if self.registered_merged_photos {
            auto_ui_runtime::native_proxy::unregister_checked_photos(&self.app_id);
        }
        match &self.prev_split_env {
            Some(value) => std::env::set_var(
                auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV,
                value,
            ),
            None => std::env::remove_var(
                auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV,
            ),
        }
    }
}

#[cfg(feature = "ace-vue")]
fn resolve_effective_photo_registration(
    plan: &AceDesktopPackagePlan,
) -> Result<(bool, Option<String>), String> {
    let env_root = std::env::var("AUTO_PHOTO_ROOT").ok();
    let env_non_empty = env_root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match &plan.photo_root {
        PhotoRootDecl::Declared(Some(explicit)) => Ok((true, Some(explicit.clone()))),
        PhotoRootDecl::Declared(None) => {
            if let Some(raw) = env_non_empty {
                let validated = validate_photo_root_path(raw, None)?;
                Ok((true, Some(validated)))
            } else {
                Ok((true, None))
            }
        }
        PhotoRootDecl::Absent => {
            if !plan.has_manifest {
                if let Some(raw) = env_non_empty {
                    let validated = validate_photo_root_path(raw, None)?;
                    return Ok((true, Some(validated)));
                }
            }
            Ok((false, None))
        }
    }
}

/// PLAN-1134 / PLAN-146：`AUTO_UI_BACK_TOPOLOGY=merged|split|service`。split 在启动器里
/// 起受检 back proxy（同一 `checked-desktop` 会话），把回环基址写进
/// `AUTO_UI_CHECKED_BACK_SPLIT`；merged 清掉该基址，桌面桥挂进程内会话。
#[cfg(feature = "ace-vue")]
fn prepare_checked_back_topology(entry: &Path) -> Result<CheckedBackTopologyGuard, String> {
    let plan = resolve_ace_desktop_package_plan(entry)?;
    prepare_checked_back_topology_for_plan(&plan)
}

/// Package through the same entry resolver used by desktop children.
#[cfg(feature = "ace-vue")]
pub fn package_rq_backend(entry: &Path, dir: &Path) -> Result<(), String> {
    let plan = resolve_ace_desktop_package_plan(entry).map_err(|e| e.to_string())?;
    if plan.rust_backend {
        let root = plan.project_root.as_deref().ok_or("Rust backend project missing")?;
        auto_web::api_gen::package_desktop_backend(root, dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(feature = "ace-vue")]
fn prepare_checked_rust_backend(
    plan: &AceDesktopPackagePlan,
) -> Result<Option<auto_ui_runtime::native_proxy::CheckedRustBackend>, String> {
    if !plan.rust_backend {
        return Ok(None);
    }
    let project = plan.project_root.as_deref().ok_or("Rust backend project missing")?;
    let api = plan.back_api.as_deref().ok_or("Rust backend API missing")?;
    let started = std::time::Instant::now();
    let bundle = std::env::var_os("AUTO_OS_PREPARED_BACKEND");
    let artifact = match &bundle {
        Some(dir) => auto_web::api_gen::open_desktop_backend(project, Path::new(dir)),
        None => auto_web::api_gen::prepare_merged_backend(project),
    }.map_err(|error| format!("checked Rust backend {}: {error}", project.display()))?;
    if std::env::var_os("AUTO_OS_RQ_TRACE").is_some() {
        eprintln!("[rq-backend] pid={} ready packaged={} elapsed_ms={}",
            std::process::id(), bundle.is_some(), started.elapsed().as_millis());
    }
    auto_ui_runtime::native_proxy::register_checked_rust_backend(api, artifact).map(Some)
}

#[cfg(feature = "ace-vue")]
fn prepare_checked_back_topology_for_plan(
    plan: &AceDesktopPackagePlan,
) -> Result<CheckedBackTopologyGuard, String> {
    let topology = std::env::var("AUTO_UI_BACK_TOPOLOGY")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match topology.as_str() {
        "" | "merged" => {
            let (should_register_photos, effective_photo_root) =
                resolve_effective_photo_registration(plan)?;
            let rust_backend = prepare_checked_rust_backend(plan)?;
            let prev_split_env =
                std::env::var_os(auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV);
            std::env::remove_var(auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV);
            // 清掉前一次同进程会话的残留照片登记，再按本次包意图登记。
            auto_ui_runtime::native_proxy::unregister_checked_photos(CHECKED_DESKTOP_APP_ID);
            if should_register_photos {
                let resolved_base = auto_host_runtime::host_runtime::http_shims::resolve_http_base_url("/");
                let base = resolved_base.trim_end_matches('/');
                auto_ui_runtime::native_proxy::register_checked_photos(
                    CHECKED_DESKTOP_APP_ID,
                    effective_photo_root,
                    base,
                );
            }
            println!("  [ace-desktop] topology: merged (in-process backend, zero TCP)");
            Ok(CheckedBackTopologyGuard {
                topology: "merged",
                app_id: CHECKED_DESKTOP_APP_ID.into(),
                proxy: None,
                _rust_backend: rust_backend,
                registered_merged_photos: should_register_photos,
                photo_registered: should_register_photos,
                prev_split_env,
            })
        }
        "split" => {
            let api = plan.back_api.clone().ok_or_else(|| {
                "split topology requires a backend api.at (none resolved for project)".to_string()
            })?;
            let (should_register_photos, effective_photo_root) =
                resolve_effective_photo_registration(plan)?;
            let policy = auto_ui_runtime::native_proxy::parse_policy(
                std::env::var(auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV)
                    .ok()
                    .as_deref(),
            )
            .map_err(|error| format!("sys kill policy: {error}"))?;
            let rust_backend = prepare_checked_rust_backend(plan)?;
            let ephemeral_port = std::net::TcpListener::bind("127.0.0.1:0")
                .and_then(|listener| listener.local_addr())
                .map(|addr| addr.port())
                .unwrap_or(0);
            let native_photos = if should_register_photos {
                vec![auto_ui_runtime::native_proxy::NativePhotoApp {
                    app_id: CHECKED_DESKTOP_APP_ID.into(),
                    photo_root: effective_photo_root,
                }]
            } else {
                Vec::new()
            };
            let proxy = auto_ui_runtime::native_proxy::start(
                auto_ui_runtime::native_proxy::BackProxyConfig {
                    port: ephemeral_port,
                    sessions: vec![auto_ui_runtime::native_proxy::SessionSpec {
                        app_id: CHECKED_DESKTOP_APP_ID.into(),
                        back_entry: api,
                    }],
                    // PLAN-1135 / PLAN-146：相册窗口读与照片字节走同一个代理、同一个应用身份。
                    native_photos,
                    ..Default::default()
                },
            )
            .map_err(|error| format!("checked back proxy: {error}"))?;
            // 与 split 服务端同一 route_request 决策边：结束进程授权在这里。
            proxy.set_sys_kill_policy(CHECKED_DESKTOP_APP_ID, policy);
            let base = format!(
                "http://127.0.0.1:{}/apps/{CHECKED_DESKTOP_APP_ID}",
                proxy.port
            );
            let prev_split_env =
                std::env::var_os(auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV);
            std::env::set_var(
                auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV,
                &base,
            );
            println!("  [ace-desktop] topology: split (loopback {base})");
            Ok(CheckedBackTopologyGuard {
                topology: "split",
                app_id: CHECKED_DESKTOP_APP_ID.into(),
                proxy: Some(proxy),
                _rust_backend: rust_backend,
                registered_merged_photos: false,
                photo_registered: should_register_photos,
                prev_split_env,
            })
        }
        // READER-012 (8497600f0): connect to an already running service.
        // This arm neither starts a backend nor grants access to an arbitrary URL.
        "service" => {
            if plan.back_api.is_none() {
                return Err("service topology requires a backend api.at contract".into());
            }
            let base = std::env::var("AUTO_HTTP_BASE")
                .map_err(|_| "service topology requires AUTO_HTTP_BASE for the running local service")?;
            let address = base.strip_prefix("http://")
                .and_then(|address| address.trim_end_matches('/').parse::<std::net::SocketAddr>().ok())
                .filter(|address| address.ip().is_loopback() && address.port() != 0)
                .ok_or("service topology requires an HTTP loopback address and port")?;
            std::net::TcpStream::connect_timeout(&address, std::time::Duration::from_secs(2))
                .map_err(|error| format!("checked backend service at {address}: {error}"))?;
            let split_env = auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV;
            let prev_split_env = std::env::var_os(split_env);
            std::env::set_var(split_env, format!("http://{address}"));
            println!("  [ace-desktop] topology: service (loopback {address})");
            Ok(CheckedBackTopologyGuard {
                topology: "service",
                app_id: CHECKED_DESKTOP_APP_ID.into(),
                proxy: None,
                _rust_backend: None,
                registered_merged_photos: false,
                photo_registered: false,
                prev_split_env,
            })
        }
        other => Err(format!(
            "unknown AUTO_UI_BACK_TOPOLOGY `{other}` (merged|split|service)"
        )),
    }
}

#[cfg(not(feature = "ace-vue"))]
struct CheckedBackTopologyGuard;

#[cfg(not(feature = "ace-vue"))]
impl CheckedBackTopologyGuard {
    fn topology_name(&self) -> &'static str {
        "unsupported"
    }

    fn photo_registered(&self) -> bool {
        false
    }
}

#[cfg(not(feature = "ace-vue"))]
fn prepare_checked_back_topology_for_plan(
    _plan: &AceDesktopPackagePlan,
) -> Result<CheckedBackTopologyGuard, String> {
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
) -> auto_diagnostics::error::AutoResult<Option<(PathBuf, FileWritePermissions)>> {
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
    if root.is_empty() || root.to_string_lossy().trim().is_empty() {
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

impl auto_host_runtime::host_runtime::backend_abi::BackendRegistry for VmHostRegistry {
    fn host_call(&self, name: &str, f: auto_host_runtime::host_runtime::backend_abi::BackendHostCallFn) {
        auto_host_runtime::host_runtime::host_bridge::register_host_call(name, f);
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
) -> Result<auto_host_runtime::host_runtime::backend_abi::LoadedBackend, String> {
    if backend_dir.join("api.at").is_file() {
        auto_host_runtime::set_external_back_root(backend_dir.to_path_buf());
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
) -> Result<auto_host_runtime::host_runtime::backend_abi::LoadedBackend, String> {
    use auto_val::{AutoStr, Obj, Value};
    let pac_path = backend_dir.join("pac.at");
    let lib_stem = if pac_path.is_file() {
        let mut probe = Obj::new();
        probe.set("port", Value::Str(AutoStr::from("win32")));
        auto_ace_config::config::AutoConfig::from_file(&pac_path, &probe)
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
    let preferred_profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let fallback_profile = if cfg!(debug_assertions) {
        "release"
    } else {
        "debug"
    };
    let preferred_path = backend_dir.join("target").join(preferred_profile).join(&lib_file);
    let fallback_path = backend_dir.join("target").join(fallback_profile).join(&lib_file);
    let auto_build_enabled = std::env::var("AUTO_UI_AUTO_BUILD_BACK").as_deref() != Ok("0");
    let lib_path = if preferred_path.is_file() {
        preferred_path
    } else if auto_build_enabled && backend_dir.join("Cargo.toml").is_file() {
        ensure_external_backend_built(backend_dir, &lib_file, !cfg!(debug_assertions))?
    } else if fallback_path.is_file() {
        fallback_path
    } else {
        return Err(format!(
            "backend cdylib `{}` not found under {}/target/{{debug,release}} — build the backend project first (`cargo build` in {})",
            lib_file,
            backend_dir.display(),
            backend_dir.display()
        ));
    };
    auto_host_runtime::host_runtime::backend_abi::load_backend_cdylib(
        &lib_path,
        std::sync::Arc::new(VmHostRegistry),
    )
}

fn strip_verbatim(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

fn forward_slash_string(path: &Path) -> String {
    strip_verbatim(path).to_string_lossy().replace('\\', "/")
}

fn resolve_auto_lang_root(backend_dir: &Path) -> Option<PathBuf> {
    if let Ok(env_root) = std::env::var("AUTO_LANG_ROOT") {
        let candidate = strip_verbatim(Path::new(&env_root));
        if candidate.join("crates/auto-lang/Cargo.toml").is_file() {
            return Some(candidate);
        }
    }
    let clean_dir = strip_verbatim(backend_dir);
    for ancestor in clean_dir.ancestors() {
        if ancestor.join("crates/auto-lang/Cargo.toml").is_file() {
            return Some(ancestor.to_path_buf());
        }
        let sibling = ancestor.join("auto-lang");
        if sibling.join("crates/auto-lang/Cargo.toml").is_file() {
            return Some(sibling);
        }
    }
    None
}

fn extract_quoted_toml_path(line: &str) -> Option<(usize, usize, String)> {
    let code = line.split('#').next().unwrap_or("");
    let bytes = code.as_bytes();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let is_ident_start = i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_';
        if is_ident_start && &bytes[i..i + 4] == b"path" {
            let mut j = i + 4;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    let start = j + 1;
                    if let Some(rel_end) = code[start..].find(quote as char) {
                        let end = start + rel_end;
                        return Some((start, end, code[start..end].to_string()));
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn auto_lang_subpath(raw_rel: &str) -> Option<String> {
    let norm = raw_rel.replace('\\', "/");
    if let Some(idx) = norm.find("auto-lang/") {
        let after = &norm[idx + "auto-lang/".len()..];
        Some(after.trim_start_matches('/').to_string())
    } else if norm.ends_with("/auto-lang") || norm == "auto-lang" {
        Some(String::new())
    } else {
        None
    }
}

fn has_enclosing_workspace(backend_dir: &Path) -> bool {
    let clean_dir = strip_verbatim(backend_dir);
    for ancestor in clean_dir.ancestors().skip(1) {
        let candidate = ancestor.join("Cargo.toml");
        if candidate.is_file() {
            let text = std::fs::read_to_string(&candidate).unwrap_or_default();
            if text.lines().any(|l| l.trim() == "[workspace]") {
                let rel = clean_dir
                    .strip_prefix(ancestor)
                    .ok()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                return !rel.is_empty() && !text.contains(&rel);
            }
            return false;
        }
    }
    false
}

fn rewrite_staged_backend_manifest(
    manifest: &str,
    backend_dir: &Path,
    auto_lang_root: &Path,
) -> Option<String> {
    let clean_dir = strip_verbatim(backend_dir);
    let has_broken_auto_lang = manifest.lines().any(|line| {
        extract_quoted_toml_path(line)
            .map(|(_, _, raw_rel)| {
                auto_lang_subpath(&raw_rel).is_some()
                    && !Path::new(&raw_rel).is_absolute()
                    && !clean_dir.join(&raw_rel).exists()
            })
            .unwrap_or(false)
    });
    let has_workspace_table = manifest.lines().any(|l| l.trim() == "[workspace]");
    let needs_staging =
        has_broken_auto_lang || (!has_workspace_table && has_enclosing_workspace(&clean_dir));
    if !needs_staging {
        return None;
    }

    let auto_lang_fwd = forward_slash_string(auto_lang_root);
    let mut out_lines = Vec::new();
    for line in manifest.lines() {
        if let Some((start, end, raw_rel)) = extract_quoted_toml_path(line) {
            if !Path::new(&raw_rel).is_absolute() {
                let replacement = if let Some(sub) = auto_lang_subpath(&raw_rel) {
                    if sub.is_empty() {
                        auto_lang_fwd.clone()
                    } else {
                        format!("{auto_lang_fwd}/{sub}")
                    }
                } else {
                    forward_slash_string(&clean_dir.join(&raw_rel))
                };
                let mut rebuilt = String::with_capacity(line.len() + replacement.len());
                rebuilt.push_str(&line[..start]);
                rebuilt.push_str(&replacement);
                rebuilt.push_str(&line[end..]);
                out_lines.push(rebuilt);
                continue;
            }
        }
        out_lines.push(line.to_string());
    }
    if !has_workspace_table {
        out_lines.push(String::new());
        out_lines.push("[workspace]".to_string());
    }
    let mut result = out_lines.join("\n");
    result.push('\n');
    Some(result)
}

fn ensure_external_backend_built(
    backend_dir: &Path,
    lib_file: &str,
    release: bool,
) -> Result<PathBuf, String> {
    let clean_dir = strip_verbatim(backend_dir);
    let profile = if release { "release" } else { "debug" };
    let manifest_path = clean_dir.join("Cargo.toml");
    let manifest = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
    let resolved_lang = resolve_auto_lang_root(&clean_dir);
    let auto_lang_fallback = clean_dir.clone();
    let auto_lang_ref = resolved_lang.as_deref().unwrap_or(&auto_lang_fallback);
    let staged = rewrite_staged_backend_manifest(&manifest, &clean_dir, auto_lang_ref);

    if staged.is_some()
        && manifest.lines().any(|line| {
            extract_quoted_toml_path(line)
                .map(|(_, _, rel)| auto_lang_subpath(&rel).is_some() && !clean_dir.join(&rel).exists())
                .unwrap_or(false)
        })
        && resolved_lang.is_none()
    {
        return Err(format!(
            "unable to locate auto-lang root to build external backend `{}` (set AUTO_LANG_ROOT)",
            clean_dir.display()
        ));
    }

    let target_dir = clean_dir.join("target");
    eprintln!(
        "  ⚙ auto-building external backend ({profile}): {}",
        clean_dir.display()
    );
    let staged_manifest_path = if let Some(rewritten) = staged {
        let stage_dir = target_dir.join("auto-ui-back-build");
        std::fs::create_dir_all(&stage_dir)
            .map_err(|e| format!("failed to create {}: {e}", stage_dir.display()))?;
        let staged_manifest = stage_dir.join("Cargo.toml");
        std::fs::write(&staged_manifest, rewritten)
            .map_err(|e| format!("failed to write {}: {e}", staged_manifest.display()))?;
        let src_lock = clean_dir.join("Cargo.lock");
        let dst_lock = stage_dir.join("Cargo.lock");
        if src_lock.is_file() && !dst_lock.is_file() {
            let _ = std::fs::copy(&src_lock, &dst_lock);
        }
        Some(staged_manifest)
    } else {
        None
    };

    let mut output = run_cargo_build(
        &clean_dir,
        &target_dir,
        staged_manifest_path.as_deref(),
        release,
        false,
    )?;
    if !output.status.success()
        && String::from_utf8_lossy(&output.stderr).contains("sccache")
    {
        eprintln!(
            "  ⚠ sccache failed; retrying external backend build with RUSTC_WRAPPER=\"\""
        );
        output = run_cargo_build(
            &clean_dir,
            &target_dir,
            staged_manifest_path.as_deref(),
            release,
            true,
        )?;
    }
    if !output.status.success() {
        let stderr_str = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr_str.lines().rev().take(20).collect();
        let tail_joined: Vec<&str> = tail.into_iter().rev().collect();
        return Err(format!(
            "external backend cargo build failed ({}) in {}:\n{}",
            output.status,
            clean_dir.display(),
            tail_joined.join("\n")
        ));
    }

    let out_path = target_dir.join(profile).join(lib_file);
    if !out_path.is_file() {
        return Err(format!(
            "cargo build succeeded in {} but cdylib was not found at {}",
            clean_dir.display(),
            out_path.display()
        ));
    }
    Ok(out_path)
}

fn run_cargo_build(
    clean_dir: &Path,
    target_dir: &Path,
    staged_manifest: Option<&Path>,
    release: bool,
    disable_rustc_wrapper: bool,
) -> Result<std::process::Output, String> {
    let mut cmd = std::process::Command::new("cargo");
    cmd.current_dir(clean_dir)
        .arg("build")
        .arg("--lib")
        .arg("--target-dir")
        .arg(target_dir);
    if release {
        cmd.arg("--release");
    }
    if let Some(manifest) = staged_manifest {
        cmd.arg("--manifest-path").arg(manifest);
    }
    if disable_rustc_wrapper {
        cmd.env("RUSTC_WRAPPER", "");
        cmd.env_remove("CARGO_BUILD_RUSTC_WRAPPER");
    }
    cmd.output()
        .map_err(|e| format!("failed to invoke `cargo build` for external backend: {e}"))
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
    // Step 1/2 AACE default cutover: when running standalone CLI (`proc_host::current().is_none()`)
    // with AACE selected (`AUTO_UI_IMPL=auto` or unset) and an ACE engine (`ace|ac|a2r`),
    // execute directly via the pure-Rust AACE desktop pipeline without launching a redundant
    // split-mode axum backend (AACE compiles local `src/back/` services directly in-process).
    if proc_host::current().is_none()
        && ace_desktop_selected()
        && matches!(resolve_desktop_ace_impl(), Ok(DesktopAceImpl::Auto))
    {
        let front_dir = source
            .declared_front_dir(project_dir)
            .unwrap_or_else(|| project_dir.join("src").join("front"));
        let entry = front_dir.join("app.at");
        if !entry.exists() {
            return Err(format!("Frontend entry not found: {}", entry.display()).into());
        }
        let summary = execute_aace_desktop_entry(&entry)?;
        if !summary.is_empty() {
            println!("{summary}");
        }
        return Ok(FlowEnd::Completed);
    }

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
            return Err(
                "ace.backend/vm-retired: split-mode VM HTTP backend is retired on Windows; use `rust` or merged AV"
                    .into(),
            );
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
    let mut _backend_keepalive: Option<auto_host_runtime::host_runtime::backend_abi::LoadedBackend> = None;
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
        #[cfg(windows)]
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
                    auto_host_runtime::set_external_back_root(backend_dir.clone());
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
        } else if std::env::var("AUTO_UI_ENGINE").as_deref() == Ok("a2r") {
            "Running checked A2R desktop (AUTO_UI_ENGINE=a2r)".bright_cyan()
        } else if ace_desktop_selected() {
            // PLAN-005：受检 AV 会话（`auto run -r av` / 显式 AUTO_UI_ENGINE=ace）
            // 不冒充旧 VM 横幅——拓扑结论由启动器的 `[ace-desktop] topology:` 行给出。
            "Running checked AV desktop (AUTO_UI_ENGINE=ace, backend in-process)".bright_cyan()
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
        use std::io::{Read, Write};
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_BACK_TOPOLOGY",
            "AUTO_VM_MERGE",
            "AUTO_BACKEND_IMPL",
            auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV,
        ]);
        super::process_env::EnvGuard::clear(auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV);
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
        // The legacy VM listener is retired. PLAN-172 now runs this API
        // in the checked AV proxy, which is a separate entry point.
        super::process_env::EnvGuard::set("AUTO_VM_MERGE", "0");
        super::process_env::EnvGuard::set("AUTO_BACKEND_IMPL", "vm");
        let split_err = super::run_vm_ui_flow(&dir, Vec::new(), &crate::rust_ui::PacSource::legacy())
            .err()
            .expect("split AutoVM HTTP server must be retired").to_string();
        assert!(split_err.contains("vm-retired"), "{split_err}");

        let split = super::prepare_checked_back_topology(&entry).expect("checked AV split");
        let port = split.proxy.as_ref().unwrap().port;
        assert_eq!(auto_ui_runtime::ui::ace_state_bridge::checked_back_split_base(),
            Some(format!("http://127.0.0.1:{port}/apps/checked-desktop")));
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        stream.write_all(b"GET /apps/checked-desktop/api/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let (headers, body) = reply.split_once("\r\n\r\n").expect("split HTTP response");
        assert!(headers.starts_with("HTTP/1.1 200"), "{reply}");
        assert_eq!(body.trim(), "7");
        drop(split);

        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "merged");
        let _merged_guard =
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

    #[test]
    #[cfg(feature = "ace-vue")]
    fn service_topology_admits_only_a_live_loopback_with_a_contract() {
        use super::process_env::EnvGuard;
        use auto_ui_runtime::ui::ace_state_bridge::{checked_back_split_base, CHECKED_BACK_SPLIT_ENV};
        let (_serial, _env) = EnvGuard::lock_and_capture(&[
            "AUTO_UI_BACK_TOPOLOGY", "AUTO_HTTP_BASE", CHECKED_BACK_SPLIT_ENV,
        ]);
        EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "service");
        EnvGuard::set(CHECKED_BACK_SPLIT_ENV, "prior");
        let dir = tempfile::tempdir().unwrap();
        let entry = dir.path().join("src/front/app.at");
        std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
        std::fs::write(&entry, "widget App { view { text \"x\" {} } }\n").unwrap();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.local_addr().unwrap());
        EnvGuard::set("AUTO_HTTP_BASE", &base);
        let prepare = || super::prepare_checked_back_topology(&entry);
        assert!(prepare().err().unwrap().contains("api.at"));
        std::fs::create_dir_all(dir.path().join("src/back")).unwrap();
        std::fs::write(dir.path().join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 7 }\n",
        ).unwrap();
        for invalid in ["http://192.0.2.1:1234", "http://localhost:1234", "http://127.0.0.1:0",
                        "https://127.0.0.1:1234", "http://127.0.0.1:1234/path"] {
            EnvGuard::set("AUTO_HTTP_BASE", invalid);
            assert!(prepare().err().unwrap().contains("loopback"), "{invalid}");
            assert_eq!(checked_back_split_base().as_deref(), Some("prior"));
        }
        EnvGuard::set("AUTO_HTTP_BASE", &base);
        let guard = prepare().unwrap();
        assert_eq!(checked_back_split_base().as_deref(), Some(base.as_str()));
        assert!(guard.proxy.is_none() && guard._rust_backend.is_none());
        drop(guard);
        assert_eq!(checked_back_split_base().as_deref(), Some("prior"));
    }

    #[test]
    #[cfg(feature = "ace-vue")]
    fn photo_window_reads_are_registered_in_both_topologies() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_PHOTO_ROOT",
            "AUTO_UI_BACK_TOPOLOGY",
            auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV,
        ]);
        super::process_env::EnvGuard::clear(auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV);
        let dir = scratch("photos");
        std::fs::create_dir_all(dir.join("src/front")).unwrap();
        let png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        std::fs::write(dir.join("only.png"), png).unwrap();
        std::fs::write(
            dir.join("pac.at"),
            "name: \"photos\"\nscene: \"ui\"\nphoto_root: \"\"\n",
        )
        .unwrap();
        let entry = dir.join("src/front/app.at");
        std::fs::write(&entry, "widget App { view { text \"x\" {} } }\n").unwrap();
        std::env::set_var("AUTO_PHOTO_ROOT", &dir);
        let body = r#"{"req":{"query":{"dir":"","search":"","sort":"mtime_desc"},"start":0,"limit":12,"snapshot":""}}"#;

        let ephemeral = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map(|a| a.port())
            .unwrap_or(0);
        let split_proxy = auto_ui_runtime::native_proxy::start(
            auto_ui_runtime::native_proxy::BackProxyConfig {
                port: ephemeral,
                native_photos: vec![auto_ui_runtime::native_proxy::NativePhotoApp {
                    app_id: "checked-desktop".into(),
                    photo_root: Some(dir.to_string_lossy().into_owned()),
                }],
                ..Default::default()
            },
        )
        .expect("native photo proxy starts");
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", split_proxy.port))
            .expect("connect the loopback proxy");
        use std::io::{Read, Write};
        write!(
            stream,
            "POST /apps/checked-desktop/api/photos/window HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).unwrap();
        assert!(
            raw.contains("\"status\":\"ok\"") && raw.contains("\"total\":1") && raw.contains("only"),
            "native proxy answers the window: {raw}"
        );
        split_proxy.remove_app("checked-desktop");

        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "merged");
        let _merged_guard =
            super::prepare_checked_back_topology(&entry).expect("merged topology must start");
        let session = auto_ui_runtime::native_proxy::open_checked_photo_session("checked-desktop")
            .expect("the in-process photo session opens");
        let merged = auto_ui_runtime::native_proxy::native_json_for_tests(
            &session,
            "auto.http.post-json.v1",
            "/api/photos/window",
            Some(body),
        )
        .expect("merged answers the window");
        assert!(merged.contains("\"status\":\"ok\"") && merged.contains("\"total\":1"), "{merged}");
        drop(session);
        drop(_merged_guard);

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
                policy: std::env::var_os(auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV),
            };
            Self::apply("AUTO_UI_ENGINE", engine);
            Self::apply(auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV, policy);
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
                auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV,
                &self.policy,
            );
        }
    }

    /// PLAN-064 B-HOST-I：未选择 ACE 时两个入口都须具名拒绝 Node 源。
    #[test]
    fn ace_entry_without_ace_lane_is_named_refusal() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_ENGINE",
            auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV,
        ]);
        let _guard = EnvGuard::install(None, None);
        let dir = std::env::temp_dir().join(format!("p064-ace-entry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let entry = dir.join("app.at");
        let source = "node Hello { view { text \"Hello\" {} } }";
        std::fs::write(&entry, source).unwrap();
        let err = super::run_ace_entry_file(entry.to_str().unwrap()).unwrap_err();
        let generic = super::run_entry_file(entry.to_str().unwrap()).unwrap_err();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            err.to_string()
                .contains("requires AUTO_UI_ENGINE=ace|a2r|ac"),
            "{err}"
        );
        // PLAN-156 接入 Node，PLAN-1317 退役旧 VM。通用入口仍须区分 UI 和后端。
        assert!(auto_ui_runtime::has_ui_keywords(source));
        assert!(!auto_ui_runtime::has_ui_keywords("fn main() {}"));
        assert!(
            generic.to_string().contains(
                "ace.ui/vm-retired: legacy VM dynamic UI is retired; use AUTO_UI_ENGINE=ace|a2r|ac"
            ),
            "{generic}"
        );
    }

    /// 复审 P1：专用入口同样装结束进程授权门——非法策略与通用入口一样在
    /// 启动时封闭失败（PLAN-112 不变量对 ACE 子进程同样成立）。
    #[test]
    fn ace_entry_fails_closed_on_invalid_sys_kill_policy_like_generic_entry() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_ENGINE",
            auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV,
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

#[cfg(test)]
mod plan146_package_entry_tests {
    use super::{
        desktop_file_manager_access, has_sibling_units, resolve_ace_desktop_package_plan,
        PhotoRootDecl,
    };
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NONCE: AtomicU64 = AtomicU64::new(1);

    const PNG_1PX: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    struct ScratchDir(PathBuf);

    impl ScratchDir {
        fn new(tag: &str) -> Self {
            let seq = NONCE.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "plan146-{tag}-{}-{seq}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create scratch dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_file(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent dirs");
        }
        std::fs::write(path, content).expect("write fixture file");
    }

    /// V-01：只有一个顶层前端单元但存在受检后端（`src/back/api.at`、子目录包根 `app/`、
    /// 外部后端 `back: { project }`）时进入包车道；仅靠嵌套前端子目录而不具后端或
    /// `photo_root` 不按递归文件数误判。
    #[test]
    fn plan146_single_front_with_backend_routes_to_package_lane() {
        // 1. 标准单前端 + src/back/api.at（A22/A23/A26/A27 布局）
        let dir = ScratchDir::new("back-std");
        write_file(
            &dir.path().join("pac.at"),
            "name: \"single-back\"\nversion: \"0.1.0\"\nscene: \"ui\"\n",
        );
        let entry = dir.path().join("src/front/app.at");
        write_file(&entry, "widget App { view { text \"x\" {} } }\n");
        let api = dir.path().join("src/back/api.at");
        write_file(
            &api,
            "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 42 }\n",
        );
        assert!(!has_sibling_units(&entry));
        let plan = resolve_ace_desktop_package_plan(&entry).expect("standard back plan");
        assert!(plan.is_package(), "{plan:?}");
        assert_eq!(plan.reasons(), vec!["back_api"]);
        assert_eq!(
            plan.back_api.as_deref().and_then(|p| p.canonicalize().ok()),
            api.canonicalize().ok()
        );

        // 2. 子目录包根（A04 auto-term/app 布局）
        let term = ScratchDir::new("back-subroot");
        let app_root = term.path().join("app");
        write_file(
            &app_root.join("pac.at"),
            "name: \"auto-term\"\nversion: \"0.1.0\"\nscene: \"ui\"\n",
        );
        let term_entry = app_root.join("src/front/app.at");
        write_file(&term_entry, "widget App { view { text \"term\" {} } }\n");
        write_file(
            &app_root.join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 1 }\n",
        );
        let term_plan = resolve_ace_desktop_package_plan(&term_entry).expect("subroot plan");
        assert!(term_plan.is_package(), "{term_plan:?}");
        assert_eq!(
            term_plan.project_root.as_deref().and_then(|p| p.canonicalize().ok()),
            app_root.canonicalize().ok()
        );
        assert_eq!(term_plan.reasons(), vec!["back_api"]);

        // 3. 嵌套前端子目录（src/front/components/*.at）无后端且无 photo_root → 绝不靠递归计数误判
        let nested_only = ScratchDir::new("nested-no-back");
        write_file(
            &nested_only.path().join("pac.at"),
            "name: \"nested-only\"\nversion: \"0.1.0\"\nscene: \"ui\"\n",
        );
        let nested_entry = nested_only.path().join("src/front/app.at");
        write_file(&nested_entry, "widget App { view { text \"x\" {} } }\n");
        write_file(
            &nested_only.path().join("src/front/components/helper.at"),
            "pub fn helper() int { return 1 }\n",
        );
        let nested_plan =
            resolve_ace_desktop_package_plan(&nested_entry).expect("nested without back");
        assert!(!nested_plan.is_package(), "must not count nested files as package intent");

        // 4. 外置后端声明（pac.at `back: { project: "../ext-back" }`）
        let ext = ScratchDir::new("ext-back");
        let front_proj = ext.path().join("front-app");
        let back_proj = ext.path().join("ext-back");
        write_file(
            &front_proj.join("pac.at"),
            "name: \"ext-consumer\"\nback: { project: \"../ext-back\" }\n",
        );
        let ext_entry = front_proj.join("src/front/app.at");
        write_file(&ext_entry, "widget App { view { text \"ext\" {} } }\n");
        let ext_api = back_proj.join("api.at");
        write_file(
            &ext_api,
            "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 9 }\n",
        );
        let ext_plan = resolve_ace_desktop_package_plan(&ext_entry).expect("external back plan");
        assert!(ext_plan.is_package(), "{ext_plan:?}");
        assert_eq!(ext_plan.reasons(), vec!["back_api"]);
        assert_eq!(
            ext_plan.back_api.as_deref().and_then(|p| p.canonicalize().ok()),
            ext_api.canonicalize().ok()
        );
    }

    /// V-01：仅声明 `photo_root`（含空串 `""` 与相对/绝对目录）时进入包车道；
    /// 独立单文件、既有多顶层单元、以及位于包目录外任意子目录的单文件保持各自对照结果。
    #[test]
    fn plan146_single_front_with_photo_root_routes_to_package_lane() {
        // 1. photo_root: ""（受控环境提供根目录的空值声明）
        let empty_decl = ScratchDir::new("photo-empty");
        write_file(
            &empty_decl.path().join("pac.at"),
            "name: \"photo-empty\"\nscene: \"ui\"\nphoto_root: \"\"\n",
        );
        let entry_empty = empty_decl.path().join("src/front/app.at");
        write_file(&entry_empty, "widget App { view { text \"p\" {} } }\n");
        let plan_empty = resolve_ace_desktop_package_plan(&entry_empty).expect("empty photo_root");
        assert!(plan_empty.is_package(), "{plan_empty:?}");
        assert_eq!(plan_empty.reasons(), vec!["photo_root"]);
        assert_eq!(plan_empty.photo_root, PhotoRootDecl::Declared(None));
        assert!(plan_empty.back_api.is_none());

        // 2. photo_root: "photos"（相对产品根解析）
        let rel_decl = ScratchDir::new("photo-rel");
        std::fs::create_dir_all(rel_decl.path().join("photos")).unwrap();
        write_file(
            &rel_decl.path().join("pac.at"),
            "name: \"photo-rel\"\nscene: \"ui\"\nphoto_root: \"photos\"\n",
        );
        let entry_rel = rel_decl.path().join("src/front/app.at");
        write_file(&entry_rel, "widget App { view { text \"p\" {} } }\n");
        let plan_rel = resolve_ace_desktop_package_plan(&entry_rel).expect("relative photo_root");
        assert!(plan_rel.is_package());
        assert_eq!(plan_rel.reasons(), vec!["photo_root"]);
        match &plan_rel.photo_root {
            PhotoRootDecl::Declared(Some(resolved)) => {
                assert_eq!(
                    Path::new(resolved).canonicalize().ok(),
                    rel_decl.path().join("photos").canonicalize().ok()
                );
            }
            other => panic!("expected resolved relative photo_root, got {other:?}"),
        }

        // 3. 独立单文件对照（带无后端无 photo_root 的 pac.at；以及无 pac.at 裸文件）
        let single = ScratchDir::new("single-ctrl");
        write_file(
            &single.path().join("pac.at"),
            "name: \"hello\"\nversion: \"1.0.0\"\nscene: \"ui\"\n",
        );
        let single_entry = single.path().join("src/front/app.at");
        write_file(&single_entry, "node Hello { view { text \"hi\" {} } }\n");
        let single_plan = resolve_ace_desktop_package_plan(&single_entry).expect("single control");
        assert!(!single_plan.is_package(), "standalone single file must keep single-source lane");

        let bare = ScratchDir::new("bare-ctrl");
        let bare_entry = bare.path().join("app.at");
        write_file(&bare_entry, "node Bare { view { text \"hi\" {} } }\n");
        let bare_plan = resolve_ace_desktop_package_plan(&bare_entry).expect("bare control");
        assert!(!bare_plan.is_package());

        // 4. 既有多顶层单元对照
        let multi = ScratchDir::new("multi-ctrl");
        let multi_entry = multi.path().join("src/front/app.at");
        write_file(&multi_entry, "widget App { view { text \"m\" {} } }\n");
        write_file(
            &multi.path().join("src/front/store.at"),
            "store S { model { var n int = 0 } }\n",
        );
        let multi_plan = resolve_ace_desktop_package_plan(&multi_entry).expect("multi control");
        assert!(multi_plan.is_package());
        assert_eq!(multi_plan.reasons(), vec!["sibling_units"]);

        // 5. 落在工程非前端子目录（如 scratch/standalone.at）的单文件不被误收编进父工程
        let bystander = ScratchDir::new("bystander");
        write_file(
            &bystander.path().join("pac.at"),
            "name: \"parent-pkg\"\nphoto_root: \"\"\n",
        );
        write_file(
            &bystander.path().join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 1 }\n",
        );
        let stray = bystander.path().join("scratch/standalone.at");
        write_file(&stray, "node Stray { view { text \"ok\" {} } }\n");
        let stray_plan = resolve_ace_desktop_package_plan(&stray).expect("stray single file");
        assert!(!stray_plan.is_package(), "non-front child must stay single-file");
    }

    /// V-01 负控：无效包描述、非字符串 `photo_root`、路径越界 `..`、指向普通文件的根、
    /// 缺失 `api.at` 的外置后端、非法 `AUTO_PHOTO_ROOT` 均具名拒绝。
    #[test]
    fn plan146_invalid_manifest_and_photo_paths_are_named_refusals() {
        // 1. 语法损坏的 pac.at
        let bad_syntax = ScratchDir::new("bad-pac");
        write_file(&bad_syntax.path().join("pac.at"), "name: \"unterminated\n");
        let entry = bad_syntax.path().join("src/front/app.at");
        write_file(&entry, "widget App { view { text \"x\" {} } }\n");
        let err = resolve_ace_desktop_package_plan(&entry).unwrap_err();
        assert!(err.contains("invalid package manifest"), "{err}");

        // 2. 非字符串 photo_root（int / bool / array）
        for bad_val in ["123", "true", "[\"a\"]"] {
            let bad_type = ScratchDir::new("bad-photo-type");
            write_file(
                &bad_type.path().join("pac.at"),
                &format!("name: \"bad\"\nphoto_root: {bad_val}\n"),
            );
            let e = bad_type.path().join("src/front/app.at");
            write_file(&e, "widget App { view { text \"x\" {} } }\n");
            let err = resolve_ace_desktop_package_plan(&e).unwrap_err();
            assert!(
                err.contains("invalid photo_root"),
                "photo_root: {bad_val} must be named-rejected, got: {err}"
            );
        }

        // 3. 含 `..` 越界的 photo_root
        let escape = ScratchDir::new("photo-escape");
        write_file(
            &escape.path().join("pac.at"),
            "name: \"esc\"\nphoto_root: \"../outside\"\n",
        );
        let e = escape.path().join("src/front/app.at");
        write_file(&e, "widget App { view { text \"x\" {} } }\n");
        let err = resolve_ace_desktop_package_plan(&e).unwrap_err();
        assert!(err.contains(".."), "{err}");

        // 4. 指向普通文件或位于普通文件之下的 photo_root
        let file_root = ScratchDir::new("photo-file");
        let not_a_dir = file_root.path().join("not_a_dir.txt");
        write_file(&not_a_dir, "plain file");
        for bad_path in ["not_a_dir.txt", "not_a_dir.txt/nested"] {
            write_file(
                &file_root.path().join("pac.at"),
                &format!("name: \"file-root\"\nphoto_root: \"{bad_path}\"\n"),
            );
            let e = file_root.path().join("src/front/app.at");
            write_file(&e, "widget App { view { text \"x\" {} } }\n");
            let err = resolve_ace_desktop_package_plan(&e).unwrap_err();
            assert!(err.contains("must name a directory"), "{bad_path}: {err}");
        }

        // 5. F-02 回归：Windows 根相对 / 驱动器相对越界路径（即便目标不存在）须具名拒绝，
        //    合法的不存在工程内子目录仍保留 photo_service 诚实空图库语义。
        #[cfg(windows)]
        {
            for escape_path in ["/nonexistent_escape_plan146", "\\\\outside_root", "C:drive_rel"] {
                let win_esc = ScratchDir::new("photo-win-esc");
                write_file(
                    &win_esc.path().join("pac.at"),
                    &format!("name: \"win-esc\"\nphoto_root: \"{escape_path}\"\n"),
                );
                let e = win_esc.path().join("src/front/app.at");
                write_file(&e, "widget App { view { text \"x\" {} } }\n");
                let err = resolve_ace_desktop_package_plan(&e).unwrap_err();
                assert!(
                    err.contains("clean relative or full absolute"),
                    "{escape_path} must be refused: {err}"
                );
            }
        }
        let missing_sub = ScratchDir::new("photo-missing-sub");
        write_file(
            &missing_sub.path().join("pac.at"),
            "name: \"missing-sub\"\nphoto_root: \"photos/not_created_yet\"\n",
        );
        let e = missing_sub.path().join("src/front/app.at");
        write_file(&e, "widget App { view { text \"x\" {} } }\n");
        let plan_sub = resolve_ace_desktop_package_plan(&e)
            .expect("nonexistent in-project photo_root subdir stays allowed for honest empty gallery");
        assert!(plan_sub.is_package());
        assert_eq!(plan_sub.reasons(), vec!["photo_root"]);

        // 6. 声明外置后端但缺失 api.at
        let missing_ext = ScratchDir::new("missing-ext");
        write_file(
            &missing_ext.path().join("pac.at"),
            "name: \"miss\"\nback: { project: \"../no-such-back\" }\n",
        );
        let e = missing_ext.path().join("src/front/app.at");
        write_file(&e, "widget App { view { text \"x\" {} } }\n");
        let err = resolve_ace_desktop_package_plan(&e).unwrap_err();
        assert!(err.contains("declared external backend"), "{err}");
    }

    #[test]
    fn plan146_desktop_keeps_declared_backend_with_local_api_contract() {
        let project = ScratchDir::new("desktop-external-backend");
        let entry = project.path().join("src/front/app.at");
        let local = project.path().join("src/back/api.at");
        let external = project.path().join("external");
        write_file(&project.path().join("pac.at"), "name: \"config\"\nback: { project: \"external\" }\n");
        write_file(&entry, "widget App { view { text \"p\" {} } }\n");
        write_file(&local, "#[api]\npub fn status() int { return 1 }\n");
        write_file(&external.join("api.at"), "#[api]\npub fn status() int { return 1 }\n");
        let plan = resolve_ace_desktop_package_plan(&entry).expect("declared desktop backend");
        assert!(plan.is_package());
        assert_eq!(plan.back_api.as_deref(), Some(local.as_path()));
        assert_eq!(plan.external_backend.as_deref(), Some(external.as_path()));
    }

    /// V-02：同一单前端带后端+照片根包下核 merged 零 TCP（空图库 + 实图 + URL 基址一致性
    /// + Drop 卸载）、split 真实回环（业务 API + 照片窗口读 + 同身份缩略图/原图字节）与
    /// Drop 回收后再启恢复。
    #[test]
    #[cfg(feature = "ace-vue")]
    fn plan146_topology_merged_zero_tcp_split_loopback_photo_and_cleanup() {
        use std::io::{Read, Write};

        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_BACK_TOPOLOGY",
            "AUTO_PHOTO_ROOT",
            "AUTO_HTTP_BASE",
            "AUTO_HTTP_PORT",
            auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV,
            auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV,
        ]);
        super::process_env::EnvGuard::clear(auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV);
        super::process_env::EnvGuard::clear("AUTO_HTTP_BASE");
        super::process_env::EnvGuard::clear("AUTO_HTTP_PORT");

        let dir = ScratchDir::new("topo-full");
        write_file(
            &dir.path().join("pac.at"),
            "name: \"photo-gallery\"\nversion: \"0.2.0\"\nscene: \"ui\"\nphoto_root: \"\"\n",
        );
        let entry = dir.path().join("src/front/app.at");
        write_file(&entry, "widget App { view { text \"g\" {} } }\n");
        let empty_photos = dir.path().join("empty_photos");
        std::fs::create_dir_all(&empty_photos).unwrap();
        let real_photos = dir.path().join("real_photos");
        std::fs::create_dir_all(&real_photos).unwrap();
        std::fs::write(real_photos.join("alpha.png"), PNG_1PX).unwrap();
        let win_body = r#"{"req":{"query":{"dir":"","search":"","sort":"mtime_desc"},"start":0,"limit":12,"snapshot":""}}"#;

        // 1. merged + 空目录 → 零 TCP、诚实空图库
        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "merged");
        super::process_env::EnvGuard::set("AUTO_PHOTO_ROOT", empty_photos.to_str().unwrap());
        let merged_empty =
            super::prepare_checked_back_topology(&entry).expect("merged empty photo dir");
        assert!(auto_ui_runtime::ui::ace_state_bridge::checked_back_split_base().is_none());
        assert!(auto_ui_runtime::native_proxy::has_checked_photos("checked-desktop"));
        let sess = auto_ui_runtime::native_proxy::open_checked_photo_session("checked-desktop")
            .expect("open merged photo session");
        let scan = auto_ui_runtime::native_proxy::native_json_for_tests(
            &sess,
            "auto.http.get-json.v1",
            "/api/photos/scan?dir=",
            None,
        )
        .expect("merged scan empty");
        assert!(
            scan.contains("\"entries\":[]") && !scan.contains("\"root_missing\":true"),
            "{scan}"
        );
        drop(sess);
        drop(merged_empty);
        assert!(
            !auto_ui_runtime::native_proxy::has_checked_photos("checked-desktop"),
            "Drop must unregister checked photos"
        );

        // 2. merged + 实图 + AUTO_HTTP_BASE → URL 前缀与前端同源解析一致
        super::process_env::EnvGuard::set("AUTO_PHOTO_ROOT", real_photos.to_str().unwrap());
        super::process_env::EnvGuard::set("AUTO_HTTP_BASE", "http://127.0.0.1:17833/");
        let merged_real =
            super::prepare_checked_back_topology(&entry).expect("merged real photo dir");
        let sess = auto_ui_runtime::native_proxy::open_checked_photo_session("checked-desktop")
            .expect("open merged photo session 2");
        let win = auto_ui_runtime::native_proxy::native_json_for_tests(
            &sess,
            "auto.http.post-json.v1",
            "/api/photos/window",
            Some(win_body),
        )
        .expect("merged window");
        assert!(
            win.contains("\"status\":\"ok\"")
                && win.contains("\"total\":1")
                && win.contains("http://127.0.0.1:17833/apps/checked-desktop/api/photos/thumb/"),
            "{win}"
        );
        drop(sess);
        drop(merged_real);
        super::process_env::EnvGuard::clear("AUTO_HTTP_BASE");

        // 3. native_proxy loopback photo service + remove_app cleanup
        let ephemeral = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map(|a| a.port())
            .unwrap_or(0);
        let split_proxy = auto_ui_runtime::native_proxy::start(
            auto_ui_runtime::native_proxy::BackProxyConfig {
                port: ephemeral,
                native_photos: vec![auto_ui_runtime::native_proxy::NativePhotoApp {
                    app_id: "checked-desktop".into(),
                    photo_root: Some(real_photos.to_string_lossy().into_owned()),
                }],
                ..Default::default()
            },
        )
        .expect("native photo proxy starts");
        let port = split_proxy.port;

        let http_raw = |req: &str| -> Vec<u8> {
            let mut stream =
                std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect split proxy");
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            stream.write_all(req.as_bytes()).unwrap();
            let mut buf = Vec::new();
            let _ = stream.read_to_end(&mut buf);
            buf
        };

        let win_req = format!(
            "POST /apps/checked-desktop/api/photos/window HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{win_body}",
            win_body.len()
        );
        let win_raw = String::from_utf8_lossy(&http_raw(&win_req)).into_owned();
        let (_, win_json_str) = win_raw.split_once("\r\n\r\n").expect("HTTP body");
        let win_json: serde_json::Value =
            serde_json::from_str(win_json_str).expect("valid window JSON");
        assert_eq!(win_json["status"], "ok", "{win_json}");
        assert_eq!(win_json["total"], 1, "{win_json}");
        let item = &win_json["items"][0];
        let full_url = item["full_url"].as_str().expect("full_url");
        let thumb_url = item["thumb_url"].as_str().expect("thumb_url");
        let expected_prefix = format!("http://127.0.0.1:{port}/apps/checked-desktop/api/photos/");
        assert!(full_url.starts_with(&expected_prefix), "{full_url}");
        assert!(thumb_url.starts_with(&expected_prefix), "{thumb_url}");
        let full_path = full_url
            .strip_prefix(&format!("http://127.0.0.1:{port}"))
            .unwrap();
        let full_bytes = http_raw(&format!(
            "GET {full_path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
        ));
        let full_head = String::from_utf8_lossy(&full_bytes[..full_bytes.len().min(128)]);
        assert!(full_head.starts_with("HTTP/1.1 200"), "{full_head}");
        assert!(
            full_bytes.windows(8).any(|w| w == &PNG_1PX[..8]),
            "split full image must serve real PNG bytes under same checked-desktop identity"
        );

        // 4. remove_app cleanup -> 404
        split_proxy.remove_app("checked-desktop");
        let after_drop = String::from_utf8_lossy(&http_raw(
            "GET /apps/checked-desktop/api/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        ))
        .into_owned();
        assert!(
            after_drop.contains("404"),
            "removed app must not remain routed after remove_app: {after_drop}"
        );
    }

    /// V-01/V-02：仅声明 `photo_root`（无 `src/back/api.at`）的包在 merged 下可打开进程内
    /// 照片会话并保持越界拒绝，在 split 下因缺后端具名拒绝且不污染状态，随后可在 merged 恢复。
    #[test]
    #[cfg(feature = "ace-vue")]
    fn plan146_photo_only_package_merged_works_and_split_refuses_cleanly() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_BACK_TOPOLOGY",
            "AUTO_PHOTO_ROOT",
            "AUTO_HTTP_BASE",
            "AUTO_HTTP_PORT",
            auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV,
            auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV,
        ]);
        super::process_env::EnvGuard::clear("AUTO_PHOTO_ROOT");
        super::process_env::EnvGuard::clear("AUTO_HTTP_BASE");
        super::process_env::EnvGuard::clear("AUTO_HTTP_PORT");
        super::process_env::EnvGuard::clear(auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV);

        let dir = ScratchDir::new("photo-only-topo");
        let photos = dir.path().join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        std::fs::write(photos.join("sample.png"), PNG_1PX).unwrap();
        write_file(
            &dir.path().join("pac.at"),
            "name: \"photo-only\"\nscene: \"ui\"\nphoto_root: \"photos\"\n",
        );
        let entry = dir.path().join("src/front/app.at");
        write_file(&entry, "widget App { view { text \"po\" {} } }\n");

        // split 缺后端 → 具名拒绝，不写 split env、不留照片登记
        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "split");
        let err = super::prepare_checked_back_topology(&entry)
            .err()
            .expect("split without api.at must fail");
        assert!(err.contains("requires a backend api.at"), "{err}");
        assert!(auto_ui_runtime::ui::ace_state_bridge::checked_back_split_base().is_none());
        assert!(!auto_ui_runtime::native_proxy::has_checked_photos("checked-desktop"));

        // 切回 merged → 用 pac.at 相对 photo_root 登记并打开零 TCP 照片会话
        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "merged");
        let guard = super::prepare_checked_back_topology(&entry)
            .expect("merged photo-only must succeed after split failure");
        assert!(auto_ui_runtime::native_proxy::has_checked_photos("checked-desktop"));
        let session = auto_ui_runtime::native_proxy::open_checked_photo_session("checked-desktop")
            .expect("open photo-only session");
        let scan = auto_ui_runtime::native_proxy::native_json_for_tests(
            &session,
            "auto.http.get-json.v1",
            "/api/photos/scan?dir=",
            None,
        )
        .expect("photo-only scan");
        assert!(scan.contains("sample.png"), "{scan}");
        // 受检边界不得放宽：越界 `dir=..` 仍拒绝
        let escape_err = auto_ui_runtime::native_proxy::native_json_for_tests(
            &session,
            "auto.http.get-json.v1",
            "/api/photos/scan?dir=..",
            None,
        )
        .expect_err("dir=.. must be refused");
        assert!(escape_err.contains("HTTP 400"), "{escape_err}");
        drop(session);
        drop(guard);
        assert!(!auto_ui_runtime::native_proxy::has_checked_photos("checked-desktop"));
    }

    /// V-02：文件授权门（`file-manager` 授予与非 `file-manager` 隔离、空根拒绝）及
    /// 非法 `AUTO_PHOTO_ROOT` / 非法拓扑失败后状态洁净与再启恢复。
    #[test]
    #[cfg(feature = "ace-vue")]
    fn plan146_file_manager_access_and_error_recovery() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_FILE_MANAGER_ROOT",
            "AUTO_FILE_MANAGER_WRITES",
            "AUTO_PHOTO_ROOT",
            "AUTO_UI_BACK_TOPOLOGY",
            auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV,
            auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV,
        ]);
        super::process_env::EnvGuard::clear("AUTO_FILE_MANAGER_WRITES");
        super::process_env::EnvGuard::clear(auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV);

        let fm = ScratchDir::new("fm-access");
        let sandbox = fm.path().join("sandbox");
        std::fs::create_dir_all(&sandbox).unwrap();
        write_file(
            &fm.path().join("pac.at"),
            "name: \"file-manager\"\nscene: \"ui\"\n",
        );
        let fm_entry = fm.path().join("src/front/app.at");
        write_file(&fm_entry, "widget App { view { text \"fm\" {} } }\n");
        write_file(
            &fm.path().join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 1 }\n",
        );

        // 1. 空白 AUTO_FILE_MANAGER_ROOT → 具名拒绝
        super::process_env::EnvGuard::set("AUTO_FILE_MANAGER_ROOT", "   ");
        let err = desktop_file_manager_access(&fm_entry).unwrap_err();
        assert!(err.to_string().contains("must name a directory"), "{err}");

        // 2. 合法目录授予 file-manager
        super::process_env::EnvGuard::set("AUTO_FILE_MANAGER_ROOT", sandbox.to_str().unwrap());
        let granted = desktop_file_manager_access(&fm_entry)
            .expect("valid file-manager grant")
            .expect("grant present");
        assert_eq!(granted.0.canonicalize().ok(), sandbox.canonicalize().ok());

        // 3. 非 file-manager 应用不继承该授权
        let other = ScratchDir::new("non-fm");
        write_file(&other.path().join("pac.at"), "name: \"other-app\"\n");
        let other_entry = other.path().join("src/front/app.at");
        write_file(&other_entry, "widget App { view { text \"o\" {} } }\n");
        assert!(desktop_file_manager_access(&other_entry).unwrap().is_none());

        // 4. 非照片应用（pac.at 未声明 photo_root）在环境有 AUTO_PHOTO_ROOT 时不误登记照片服务；
        //    声明了 photo_root: "" 的应用遇非法 AUTO_PHOTO_ROOT（指向普通文件）→ 具名拒绝，不留脏状态，随后合法恢复。
        let bad_file = fm.path().join("plain.txt");
        write_file(&bad_file, "x");
        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "merged");
        super::process_env::EnvGuard::set("AUTO_PHOTO_ROOT", bad_file.to_str().unwrap());
        let non_photo_guard = super::prepare_checked_back_topology(&fm_entry)
            .expect("non-photo manifest app ignores ambient AUTO_PHOTO_ROOT");
        assert!(!non_photo_guard.photo_registered());
        assert!(!auto_ui_runtime::native_proxy::has_checked_photos("checked-desktop"));
        drop(non_photo_guard);

        let photo_app = ScratchDir::new("photo-bad-env");
        write_file(
            &photo_app.path().join("pac.at"),
            "name: \"photo-app\"\nphoto_root: \"\"\n",
        );
        let photo_entry = photo_app.path().join("src/front/app.at");
        write_file(&photo_entry, "widget App { view { text \"p\" {} } }\n");
        let err = super::prepare_checked_back_topology(&photo_entry)
            .err()
            .expect("file AUTO_PHOTO_ROOT must fail for photo_root-declaring app");
        assert!(err.contains("must name a directory"), "{err}");
        assert!(!auto_ui_runtime::native_proxy::has_checked_photos("checked-desktop"));

        super::process_env::EnvGuard::clear("AUTO_PHOTO_ROOT");
        let recovered = super::prepare_checked_back_topology(&photo_entry)
            .expect("valid restart after bad AUTO_PHOTO_ROOT");
        assert!(recovered.photo_registered());
        drop(recovered);
    }

    /// §3 / V-04 定位边界：`AUTO_UI_ACE_ENTRY_TRACE` 在不改动桌面子进程无 stdout 约定的前提下
    /// 持久记录分流车道、触发原因、拓扑与拒绝阶段。
    #[test]
    #[cfg(feature = "ace-vue")]
    fn plan146_entry_trace_records_lane_topology_and_refusal() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_ENGINE",
            super::ACE_IMPL_ENV,
            "AUTO_UI_BACK_TOPOLOGY",
            "AUTO_UI_ACE_ENTRY_TRACE",
            auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV,
            auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV,
        ]);
        super::process_env::EnvGuard::clear(auto_ui_runtime::native_proxy::VM_SYS_KILL_POLICY_ENV);
        super::process_env::EnvGuard::set("AUTO_UI_ENGINE", "ace");
        super::process_env::EnvGuard::set(super::ACE_IMPL_ENV, "rust");

        let dir = ScratchDir::new("trace");
        let trace_file = dir.path().join("trace.jsonl");
        super::process_env::EnvGuard::set("AUTO_UI_ACE_ENTRY_TRACE", trace_file.to_str().unwrap());

        // 1. 仅声明 photo_root 的包在 split 下于拓扑阶段具名拒，并记录 package/photo_root + topology_failed
        let pkg = dir.path().join("photo_pkg");
        write_file(
            &pkg.join("pac.at"),
            "name: \"trace-photo\"\nphoto_root: \"\"\n",
        );
        let entry = pkg.join("src/front/app.at");
        write_file(&entry, "widget App { view { text \"t\" {} } }\n");
        super::process_env::EnvGuard::set("AUTO_UI_BACK_TOPOLOGY", "split");
        let err = super::run_ace_entry_file(entry.to_str().unwrap()).unwrap_err();
        assert!(err.to_string().contains("requires a backend api.at"), "{err}");

        let lines: Vec<serde_json::Value> = std::fs::read_to_string(&trace_file)
            .expect("trace file written")
            .lines()
            .map(|line| serde_json::from_str(line).expect("valid trace json"))
            .collect();
        assert!(lines.len() >= 2, "{lines:?}");
        assert_eq!(lines[0]["lane"], "package");
        assert_eq!(lines[0]["stage"], "route_decided");
        assert_eq!(lines[0]["reasons"], serde_json::json!(["photo_root"]));
        // F-04 回归：拓扑准备成功前及拓扑失败阶段绝不误报 photo_registered=true
        assert_eq!(lines[0]["photo_registered"], serde_json::json!(false));
        assert!(lines[0]["photo_app_id"].is_null());
        assert_eq!(lines[1]["stage"], "topology_failed");
        assert_eq!(lines[1]["photo_registered"], serde_json::json!(false));
        assert!(lines[1]["photo_app_id"].is_null());
        assert!(lines[1]["error"]
            .as_str()
            .unwrap_or("")
            .contains("requires a backend api.at"));

        // 2. F-01 回归：在 `src/front` 目录以相对路径 `app.at` 解析并透传规范化绝对入口（无 \\?\ 前缀），
        //    使下游 `load_app` / `ace_back_api` 仍能沿工程根解析到 `src/back/api.at`。
        let rel_pkg = dir.path().join("rel_back_pkg");
        write_file(
            &rel_pkg.join("pac.at"),
            "name: \"rel-back\"\nscene: \"ui\"\n",
        );
        write_file(
            &rel_pkg.join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 42 }\n",
        );
        let rel_entry = rel_pkg.join("src/front/app.at");
        write_file(&rel_entry, "widget App { view { text \"rel\" {} } }\n");
        let saved_cwd = std::env::current_dir().expect("capture cwd");
        std::env::set_current_dir(rel_pkg.join("src/front")).expect("enter src/front");
        let rel_plan = resolve_ace_desktop_package_plan(Path::new("app.at"));
        let _ = std::env::set_current_dir(&saved_cwd);
        let rel_plan = rel_plan.expect("relative app.at inside src/front must resolve");
        assert!(rel_plan.is_package());
        assert_eq!(rel_plan.reasons(), vec!["back_api"]);
        assert!(rel_plan.entry.is_absolute(), "{:?}", rel_plan.entry);
        assert!(
            !rel_plan.entry.to_string_lossy().starts_with(r"\\?\"),
            "resolved entry must strip Windows verbatim prefix: {:?}",
            rel_plan.entry
        );
        assert!(
            rel_plan
                .entry
                .ancestors()
                .skip(1)
                .take(3)
                .find_map(auto_ace_config::config::resolve_back_api)
                .is_some(),
            "resolved entry must allow downstream load_app ancestors walk to locate back/api.at"
        );
    }

    #[test]
    fn external_backend_path_scan_accepts_unicode_metadata() {
        assert_eq!(
            super::extract_quoted_toml_path("description = \"Shell — checked backend\""),
            None
        );
        let line = r#"backend = { package = "终端", path = "../后端" }"#;
        let (start, end, path) = super::extract_quoted_toml_path(line).unwrap();
        assert_eq!(&line[start..end], "../后端");
        assert_eq!(path, "../后端");
    }

    #[test]
    fn plan160_resolve_auto_lang_root_from_ancestor() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&["AUTO_LANG_ROOT"]);
        super::process_env::EnvGuard::clear("AUTO_LANG_ROOT");

        let root = ScratchDir::new("ext-back-root");
        write_file(
            &root.path().join("auto-lang/crates/auto-lang/Cargo.toml"),
            "[package]\nname = \"auto-lang\"\nversion = \"0.1.0\"\n",
        );
        let back_dir = root.path().join("auto-os/apps/sample/sample-back");
        std::fs::create_dir_all(&back_dir).expect("mkdir back_dir");

        let found = super::resolve_auto_lang_root(&back_dir).expect("locate ancestor auto-lang");
        assert_eq!(
            super::forward_slash_string(&found),
            super::forward_slash_string(&root.path().join("auto-lang"))
        );
    }

    #[test]
    fn plan160_rewrite_staged_backend_manifest_handles_broken_and_valid_paths() {
        let root = ScratchDir::new("ext-back-manifest");
        let lang_root = root.path().join("auto-lang");
        write_file(
            &lang_root.join("crates/auto-lang/Cargo.toml"),
            "[package]\nname = \"auto-lang\"\n",
        );
        let back_dir = root.path().join("auto-os/apps/os-config/back");
        write_file(&back_dir.join("src/lib.rs"), "");
        write_file(&back_dir.join("src/main.rs"), "");

        let broken_manifest = "[package]\nname = \"back\"\ndescription = \"Shell backend — desktop\"\n[lib]\npath = \"src/lib.rs\"\n[[bin]]\nname = \"srv\"\npath = \"src/main.rs\"\n[dependencies]\nauto-lang = { path = \"../../auto-lang/crates/auto-lang\" }\nauto-atom = { path = \"../../auto-lang/crates/auto-atom\" }\n";
        let rewritten = super::rewrite_staged_backend_manifest(broken_manifest, &back_dir, &lang_root)
            .expect("broken auto-lang path triggers staged rewrite");
        let lang_fwd = super::forward_slash_string(&lang_root);
        let back_fwd = super::forward_slash_string(&back_dir);
        assert!(rewritten.contains(&format!("path = \"{lang_fwd}/crates/auto-lang\"")), "{rewritten}");
        assert!(rewritten.contains(&format!("path = \"{lang_fwd}/crates/auto-atom\"")), "{rewritten}");
        assert!(rewritten.contains(&format!("path = \"{back_fwd}/src/lib.rs\"")), "{rewritten}");
        assert!(rewritten.contains(&format!("path = \"{back_fwd}/src/main.rs\"")), "{rewritten}");
        assert!(rewritten.contains("description = \"Shell backend — desktop\""), "{rewritten}");
        assert!(rewritten.contains("\n[workspace]\n"), "{rewritten}");
        assert!(!rewritten.contains(r"\\?\"), "{rewritten}");

        let ok_manifest = format!(
            "[package]\nname = \"back\"\n[lib]\npath = \"src/lib.rs\"\n[dependencies]\nauto-lang = {{ path = \"{lang_fwd}/crates/auto-lang\" }}\n"
        );
        assert!(
            super::rewrite_staged_backend_manifest(&ok_manifest, &back_dir, &lang_root).is_none(),
            "valid paths with no enclosing workspace must skip staging"
        );
    }

    #[test]
    fn plan160_auto_build_opt_out_returns_original_error() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&["AUTO_UI_AUTO_BUILD_BACK"]);
        super::process_env::EnvGuard::set("AUTO_UI_AUTO_BUILD_BACK", "0");

        let back_dir = ScratchDir::new("ext-back-opt-out");
        write_file(&back_dir.path().join("pac.at"), "name: \"sample-back\"\n");
        write_file(
            &back_dir.path().join("Cargo.toml"),
            "[package]\nname = \"sample-back\"\nversion = \"0.1.0\"\n",
        );

        let err = super::load_external_backend(back_dir.path())
            .err()
            .expect("missing dll with AUTO_UI_AUTO_BUILD_BACK=0 must return error");
        assert!(err.contains("build the backend project first"), "{err}");
    }

    #[test]
    fn plan157_resolve_desktop_ace_impl_and_cache_disjointness() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            super::ACE_IMPL_ENV,
        ]);
        std::env::remove_var(super::ACE_IMPL_ENV);
        assert_eq!(
            super::resolve_desktop_ace_impl().unwrap(),
            super::DesktopAceImpl::Auto
        );
        super::process_env::EnvGuard::set(super::ACE_IMPL_ENV, "auto");
        assert_eq!(
            super::resolve_desktop_ace_impl().unwrap(),
            super::DesktopAceImpl::Auto
        );
        super::process_env::EnvGuard::set(super::ACE_IMPL_ENV, "RUST");
        assert_eq!(
            super::resolve_desktop_ace_impl().unwrap(),
            super::DesktopAceImpl::Rust
        );
        for bad in ["", "legacy", "vm", "foo"] {
            super::process_env::EnvGuard::set(super::ACE_IMPL_ENV, bad);
            let err = super::resolve_desktop_ace_impl().unwrap_err();
            assert!(
                err.contains("aace.cli/invalid-impl"),
                "expected invalid-impl for `{bad}`, got: {err}"
            );
        }

        // NC-05: AACE and RACE cache directories must be strictly disjoint.
        let base = ScratchDir::new("p157-cache");
        let digest = "d44380cd6153ec87fdf639c87167789d76123bfc841b428973fe3e376fe51df9";
        for engine in ["ace", "a2r", "ac"] {
            let aace_dir = super::derive_aace_desktop_cache_dir(base.path(), digest, engine)
                .expect("valid aace cache dir");
            let race_dir = super::derive_race_desktop_cache_dir(base.path(), engine);
            assert_ne!(aace_dir, race_dir);
            assert!(!aace_dir.starts_with(&race_dir));
            assert!(!race_dir.starts_with(&aace_dir));
            assert!(aace_dir.to_string_lossy().contains("d44380cd6153ec87"));
        }
        assert!(super::derive_aace_desktop_cache_dir(base.path(), "short", "ace").is_err());
    }

    #[test]
    fn plan157_auto_impl_fails_closed_without_sdk_and_records_zero_race_trace() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_ENGINE",
            super::ACE_IMPL_ENV,
            super::AACE_SDK_ROOT_ENV,
            "AUTO_AACE_SDK",
            crate::aace_desktop::AACE_HOME_ENV,
            crate::aace_desktop::AACE_NO_AUTO_DISCOVER_ENV,
            super::ACE_ENTRY_TRACE_ENV,
        ]);
        let dir = ScratchDir::new("p157-no-sdk");
        let entry = dir.path().join("app.at");
        write_file(&entry, "widget App { view { text \"hi\" } }\n");
        let trace = dir.path().join("trace.jsonl");

        super::process_env::EnvGuard::set("AUTO_UI_ENGINE", "ace");
        super::process_env::EnvGuard::set(super::ACE_IMPL_ENV, "auto");
        std::env::remove_var(super::AACE_SDK_ROOT_ENV);
        std::env::remove_var("AUTO_AACE_SDK");
        std::env::remove_var(crate::aace_desktop::AACE_HOME_ENV);
        super::process_env::EnvGuard::set(crate::aace_desktop::AACE_NO_AUTO_DISCOVER_ENV, "1");
        super::process_env::EnvGuard::set(super::ACE_ENTRY_TRACE_ENV, trace.to_str().unwrap());

        let err = super::run_ace_entry_file(entry.to_str().unwrap())
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("aace.sdk/missing-root") && err.contains("no RACE fallback"),
            "unexpected err: {err}"
        );

        let lines = std::fs::read_to_string(&trace).expect("trace written");
        let rec: serde_json::Value =
            serde_json::from_str(lines.lines().last().unwrap()).expect("valid json trace");
        assert_eq!(rec["ace_impl"], "auto");
        assert_eq!(rec["race_invocations"], 0);
        assert_eq!(rec["stage"], "sdk_missing");
    }

    #[test]
    fn plan157_invalid_impl_env_fails_closed_with_zero_race_trace() {
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_ENGINE",
            super::ACE_IMPL_ENV,
            super::ACE_ENTRY_TRACE_ENV,
        ]);
        let dir = ScratchDir::new("p157-bad-impl");
        let entry = dir.path().join("app.at");
        write_file(&entry, "widget App { view { text \"hi\" } }\n");
        let trace = dir.path().join("trace.jsonl");

        super::process_env::EnvGuard::set("AUTO_UI_ENGINE", "ace");
        super::process_env::EnvGuard::set(super::ACE_IMPL_ENV, "bogus");
        super::process_env::EnvGuard::set(super::ACE_ENTRY_TRACE_ENV, trace.to_str().unwrap());

        let err = super::run_ace_entry_file(entry.to_str().unwrap())
            .unwrap_err()
            .to_string();
        assert!(err.contains("aace.cli/invalid-impl"), "{err}");

        let lines = std::fs::read_to_string(&trace).expect("trace written");
        let rec: serde_json::Value =
            serde_json::from_str(lines.lines().last().unwrap()).expect("valid json trace");
        assert_eq!(rec["race_invocations"], 0);
        assert_eq!(rec["stage"], "impl_invalid");
    }

    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    #[test]
    fn plan157_auto_impl_ac_lane_refuses_with_isolated_cache_and_zero_race() {
        use auto_host_runtime::aace_cli::{
            aggregate_entries_sha256, compute_sdk_digest, sha256_file_hex, AaceSdkCachePolicy,
            AaceSdkFileEntry, AaceSdkManifest, AaceSdkTools, AACE_DEFAULT_PRODUCT_IMPL,
            AACE_FRONTEND_MODE_GENERATED, AACE_SDK_MANIFEST_FILENAME, AACE_SDK_MANIFEST_SCHEMA,
            AACE_TARGET_TRIPLE_SPARK_ARM64,
        };

        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_ENGINE",
            super::ACE_IMPL_ENV,
            super::AACE_SDK_ROOT_ENV,
            "AUTO_AACE_SDK",
            "AUTO_AACE_SDK_DIGEST",
            "AUTO_UI_AACE_PIPELINE",
            crate::aace_desktop::AACE_NO_AUTO_DISCOVER_ENV,
            super::AACE_CACHE_ROOT_ENV,
            super::ACE_ENTRY_TRACE_ENV,
        ]);
        let dir = ScratchDir::new("p157-ac-refuse");
        let sdk = dir.path().join("sdk-v1");
        std::fs::create_dir_all(sdk.join("bin")).unwrap();
        std::fs::create_dir_all(sdk.join("frontend/aac")).unwrap();
        std::fs::create_dir_all(sdk.join("stdlib/std")).unwrap();
        std::fs::create_dir_all(sdk.join("lib/runtime-dev")).unwrap();
        std::fs::create_dir_all(sdk.join("grammars")).unwrap();

        let make_elf = |tag: &[u8]| -> Vec<u8> {
            let mut b = vec![0u8; 120 + tag.len()];
            b[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
            b[4] = 2;
            b[5] = 1;
            b[6] = 1;
            b[16..18].copy_from_slice(&2u16.to_le_bytes());
            b[18..20].copy_from_slice(&183u16.to_le_bytes());
            b[32..40].copy_from_slice(&64u64.to_le_bytes());
            b[54..56].copy_from_slice(&56u16.to_le_bytes());
            b[56..58].copy_from_slice(&1u16.to_le_bytes());
            b[64..68].copy_from_slice(&1u32.to_le_bytes());
            b[120..].copy_from_slice(tag);
            b
        };
        let make_ar = || -> Vec<u8> {
            let elf = make_elf(b"rt");
            let mut ar = b"!<arch>\n".to_vec();
            let hdr = format!("{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", "obj.o/", 0, 0, 0, 100644, elf.len());
            ar.extend_from_slice(hdr.as_bytes());
            ar.extend_from_slice(&elf);
            if elf.len() % 2 == 1 {
                ar.push(b'\n');
            }
            ar
        };
        let write_entry = |rel: &str, bytes: &[u8], exec: bool, elf_mach: Option<&str>, static_elf: Option<bool>| -> AaceSdkFileEntry {
            let full = sdk.join(rel);
            std::fs::write(&full, bytes).unwrap();
            let (sha256, size_bytes) = sha256_file_hex(&full).unwrap();
            AaceSdkFileEntry {
                rel_path: rel.to_string(),
                sha256,
                size_bytes,
                executable: exec,
                elf_machine: elf_mach.map(str::to_string),
                static_elf,
            }
        };
        let tools = AaceSdkTools {
            aac: write_entry("bin/aac1053-compile.exe", &make_elf(b"aac"), true, Some("EM_AARCH64"), Some(true)),
            ace_aac_bridge: write_entry("bin/ace-aac-bridge.exe", &make_elf(b"bridge"), true, Some("EM_AARCH64"), Some(true)),
            aav: write_entry("bin/aav", &make_elf(b"aav"), true, Some("EM_AARCH64"), Some(true)),
            aa2r: write_entry("bin/aa2r", &make_elf(b"aa2r"), true, Some("EM_AARCH64"), Some(true)),
            auto_parser_auto: write_entry("bin/auto-parser-auto.elf", &make_elf(b"parser"), true, Some("EM_AARCH64"), Some(true)),
        };
        let frontend_files = vec![write_entry("frontend/aac/aace_frontend_rt.at", b"// rt\n", false, None, None)];
        let stdlib_files = vec![write_entry("stdlib/std/text.at", b"// text\n", false, None, None)];
        let runtime_archives = vec![write_entry("lib/runtime-dev/libace_collections_runtime.a", &make_ar(), false, None, None)];
        let grammar_files = vec![write_entry("grammars/auto-source.at", b"// g\n", false, None, None)];
        let mut manifest = AaceSdkManifest {
            schema: AACE_SDK_MANIFEST_SCHEMA.to_string(),
            sdk_version: "0.6.0-m8.1-test".to_string(),
            sdk_digest: String::new(),
            target_triple: AACE_TARGET_TRIPLE_SPARK_ARM64.to_string(),
            frontend_mode: AACE_FRONTEND_MODE_GENERATED.to_string(),
            frontend_profile: "aac".to_string(),
            frontend_digest: aggregate_entries_sha256(&frontend_files),
            stdlib_digest: aggregate_entries_sha256(&stdlib_files),
            handwritten_syntax_files: 0,
            race_crates_count: 0,
            default_product_impl: AACE_DEFAULT_PRODUCT_IMPL.to_string(),
            tools,
            frontend_files,
            stdlib_files,
            runtime_archives,
            grammar_files,
            cache_isolation: AaceSdkCachePolicy {
                ace_impl: "auto".to_string(),
                aace_cache_namespace_prefix: format!("cache/aace/{AACE_TARGET_TRIPLE_SPARK_ARM64}"),
                race_cache_namespace: format!("cache/race/{AACE_TARGET_TRIPLE_SPARK_ARM64}"),
                shared_with_race: false,
            },
        };
        manifest.sdk_digest = compute_sdk_digest(&manifest);
        std::fs::write(
            sdk.join(AACE_SDK_MANIFEST_FILENAME),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();

        let entry = dir.path().join("app.at");
        write_file(&entry, "widget App { view { text \"hi\" } }\n");
        let trace = dir.path().join("trace.jsonl");
        let cache_root = dir.path().join("cache-root");

        super::process_env::EnvGuard::set("AUTO_UI_ENGINE", "ac");
        super::process_env::EnvGuard::set(super::ACE_IMPL_ENV, "auto");
        super::process_env::EnvGuard::set(super::AACE_SDK_ROOT_ENV, sdk.to_str().unwrap());
        std::env::remove_var("AUTO_AACE_SDK");
        super::process_env::EnvGuard::set("AUTO_UI_AACE_PIPELINE", "aav-dispatch");
        super::process_env::EnvGuard::set(crate::aace_desktop::AACE_NO_AUTO_DISCOVER_ENV, "1");
        super::process_env::EnvGuard::set(super::AACE_CACHE_ROOT_ENV, cache_root.to_str().unwrap());
        super::process_env::EnvGuard::set(super::ACE_ENTRY_TRACE_ENV, trace.to_str().unwrap());

        let err = super::run_ace_entry_file(entry.to_str().unwrap())
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("aace.desktop/unsupported") && err.contains("no RACE fallback"),
            "unexpected err: {err}"
        );

        let lines = std::fs::read_to_string(&trace).expect("trace written");
        let rec: serde_json::Value =
            serde_json::from_str(lines.lines().last().unwrap()).expect("valid json trace");
        assert_eq!(rec["ace_impl"], "auto");
        assert_eq!(rec["sdk_digest"], manifest.sdk_digest);
        assert_eq!(rec["race_invocations"], 0);
        assert_eq!(rec["stage"], "lane_unsupported");
        let ns = rec["cache_namespace"].as_str().expect("cache_namespace");
        assert!(ns.contains("cache/aace/"), "expected aace cache ns: {ns}");
        assert!(!ns.contains("cache/race/"), "must not overlap race cache: {ns}");

        // Default native pipeline without ui-frontend must also fail closed with zero RACE calls.
        std::env::remove_var("AUTO_UI_AACE_PIPELINE");
        let native_err = super::run_ace_entry_file(entry.to_str().unwrap())
            .unwrap_err()
            .to_string();
        assert!(
            native_err.contains("missing-frontend") && native_err.contains("no RACE fallback"),
            "unexpected native missing-frontend err: {native_err}"
        );
        let native_lines = std::fs::read_to_string(&trace).expect("trace written");
        let native_rec: serde_json::Value =
            serde_json::from_str(native_lines.lines().last().unwrap()).expect("valid json trace");
        assert_eq!(native_rec["race_invocations"], 0);
        assert_eq!(native_rec["stage"], "aace_native_failed");

        // TOCTOU digest pin mismatch must also fail closed with zero RACE calls.
        super::process_env::EnvGuard::set(
            "AUTO_AACE_SDK_DIGEST",
            "0000000000000000000000000000000000000000000000000000000000000000",
        );
        let mismatch_err = super::run_ace_entry_file(entry.to_str().unwrap())
            .unwrap_err()
            .to_string();
        std::env::remove_var("AUTO_AACE_SDK_DIGEST");
        assert!(
            mismatch_err.contains("aace.sdk/digest-mismatch")
                && mismatch_err.contains("no RACE fallback"),
            "unexpected digest mismatch err: {mismatch_err}"
        );
    }

    #[test]
    fn plan299_discover_aace_theme_package_resolves_counter_themes_at() {
        let counter = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("examples")
            .join("ui")
            .join("002-counter")
            .join("src")
            .join("front")
            .join("app.at");
        let found = super::discover_aace_theme_package(&counter)
            .expect("002-counter imports themes.themes and must resolve packages/themes/themes.at");
        assert!(
            found.ends_with(Path::new("packages").join("themes").join("themes.at")),
            "unexpected theme path: {}",
            found.display()
        );
        assert!(found.is_file());

        // Plain widget without theme import returns None.
        let dir = ScratchDir::new("p299-no-theme");
        let plain = dir.path().join("app.at");
        write_file(&plain, "widget App { view { text \"hi\" {} } }\n");
        assert_eq!(super::discover_aace_theme_package(&plain), None);
    }

    #[test]
    fn plan299_live_frozen_sdk_run_vm_headless_aav_mount_records_zero_race() {
        let Some(sdk_root) = std::env::var_os("AUTO_AACE_SDK_ROOT")
            .filter(|v| !v.to_string_lossy().trim().is_empty())
            .map(PathBuf::from)
        else {
            eprintln!("SKIP: AUTO_AACE_SDK_ROOT not set; live run_vm AAV mount test skipped");
            return;
        };
        let (_serial, _env) = super::process_env::EnvGuard::lock_and_capture(&[
            "AUTO_UI_ENGINE",
            super::ACE_IMPL_ENV,
            super::AACE_SDK_ROOT_ENV,
            "AUTO_AACE_SDK",
            "AUTO_AACE_SDK_DIGEST",
            "AUTO_UI_AACE_PIPELINE",
            super::AACE_CACHE_ROOT_ENV,
            super::ACE_ENTRY_TRACE_ENV,
            "AUTO_UI_AACE_HEADLESS_VERIFY",
        ]);
        let dir = ScratchDir::new("p299-live-aav");
        let entry = dir.path().join("app.at");
        write_file(
            &entry,
            r#"widget App {
    msg { Inc }
    model { var count int = 0 }
    view { col { text f"Counter: ${.count}" {} } }
    on { .Inc -> { .count += 1 } }
}
"#,
        );
        let trace = dir.path().join("trace.jsonl");
        let cache = dir.path().join("cache");

        super::process_env::EnvGuard::set("AUTO_UI_ENGINE", "ace");
        super::process_env::EnvGuard::set(super::ACE_IMPL_ENV, "auto");
        super::process_env::EnvGuard::set("AUTO_UI_AACE_PIPELINE", "aav-dispatch");
        super::process_env::EnvGuard::set(super::AACE_SDK_ROOT_ENV, sdk_root.to_str().unwrap());
        std::env::remove_var("AUTO_AACE_SDK");
        std::env::remove_var("AUTO_AACE_SDK_DIGEST");
        super::process_env::EnvGuard::set(super::AACE_CACHE_ROOT_ENV, cache.to_str().unwrap());
        super::process_env::EnvGuard::set(super::ACE_ENTRY_TRACE_ENV, trace.to_str().unwrap());
        super::process_env::EnvGuard::set("AUTO_UI_AACE_HEADLESS_VERIFY", "1");

        let ok = super::run_ace_entry_file(entry.to_str().unwrap())
            .expect("pure-Auto AAV compile & mount must succeed on frozen SDK");
        assert!(
            ok.contains("aace.aav/mounted:")
                && ok.contains("live_allocs=0")
                && ok.contains("race_invocations=0"),
            "unexpected ok summary: {ok}"
        );

        let lines = std::fs::read_to_string(&trace).expect("trace written");
        let rec: serde_json::Value =
            serde_json::from_str(lines.lines().last().unwrap()).expect("valid json trace");
        assert_eq!(rec["ace_impl"], "auto");
        assert_eq!(rec["race_invocations"], 0);
        assert_eq!(rec["stage"], "aace_aav_mounted");
    }
}
