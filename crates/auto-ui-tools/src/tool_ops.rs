//! PLAN-815 T-05 work-operation implementations: `generate_ui` and `run_ui`
//! over the real (migrated) generation/run paths. Every gate — served
//! profile, validation findings, project root — is answered with a named
//! error BEFORE any side effect; the execution itself is the real path, not
//! a projection of one.

use std::path::{Path, PathBuf};

use auto_project_model::generation_request::GenerationRequest;
use auto_tool_protocol::report::{BuildReport, GenerationReport, RunOutcome, RunReport};
use auto_tool_protocol::ToolError;
use colored::Colorize;

use crate::host::{BUILD_UI_SERVED_PROFILES, GENERATE_UI_SERVED_PROFILES, RUN_UI_SERVED_PROFILES};
use crate::proc_host;

/// Normalize a declared frontend name onto the generator/profile name it
/// dispatches to (PLAN-815 R4-07 支持校验补全)：descriptor 解析把 `ark`
/// 规范化为 canonical `arkts`（from_scan 双名同源），而生成器/服务集的
/// profile 名是 `ark`——在工具边界统一到生成器名，真实 pac 声明
/// （`render: "ark"`）与 wire 直带 `ark` 两条路都能服务。
fn normalize_profile(name: &str) -> &str {
    match name {
        "arkts" => "ark",
        other => other,
    }
}

/// `generate_ui`: real generation for the request into the project's
/// generation root — EVERY declared (served) frontend, in declared order
/// (PLAN-815 R4-07 / F-815-T05-R4-07: a multi-profile request generates
/// all targets; the report never claims a frontend that did not run).
/// PLAN-816 T-05 R1（F-01/F-05）：generate_ui 的执行选项（op 级，非
/// I-PROJECT 声明）。`output`/`project` = 旧 `gen -o/-p`；`delivery_root`
/// = 792 显式交付模式（仅 rust）；`strict` = 旧 build 默认严格校验信号。
#[derive(Debug, Clone, Default)]
pub struct GenerateOptions {
    pub output: Option<std::path::PathBuf>,
    pub project: Option<bool>,
    pub delivery_root: Option<std::path::PathBuf>,
    pub strict: Option<bool>,
}

/// strict 全局的 per-op 守卫：Some(v) 时生效，op 结束恢复 false（工具
/// 默认）。None 不触碰（既有行为）。
struct StrictGuard;
impl StrictGuard {
    fn on(v: Option<bool>) -> Option<Self> {
        v.map(|strict| {
            auto_ui_compiler::ui_gen::validators::set_strict(strict);
            StrictGuard
        })
    }
}
impl Drop for StrictGuard {
    fn drop(&mut self) {
        auto_ui_compiler::ui_gen::validators::set_strict(false);
    }
}

pub fn generate_report_with(
    request: &GenerationRequest,
    options: &GenerateOptions,
) -> Result<GenerationReport, ToolError> {
    // ---- Gates (before any side effect) ----
    let frontends: Vec<String> = request
        .frontend_names()
        .iter()
        .map(|name| normalize_profile(name).to_string())
        .collect();
    let unserved: Vec<&String> = frontends
        .iter()
        .filter(|name| !GENERATE_UI_SERVED_PROFILES.contains(&name.as_str()))
        .collect();
    if frontends.is_empty() || !unserved.is_empty() {
        return Err(ToolError::invalid_field(
            "request",
            format!(
                "generate_ui serves {GENERATE_UI_SERVED_PROFILES:?} in this build; request declares {frontends:?}"
            ),
        ));
    }
    gate_on_validation(request)?;
    let root = project_root(request)?;
    // PLAN-815 R5（F-815-T05-R4-04）：本操作的包管理器单源=当前请求
    // （raw `pkg:` 字段）——guard 在操作结束/早退时恢复 legacy 形态。
    let _pm_guard = crate::pkg::set_tool_pm_for_request(request);
    let _strict_guard = StrictGuard::on(options.strict);

    // Unique profiles in declared order (a repeated frontend generates once;
    // `frontends` on the report echoes the declaration verbatim).
    let mut ordered: Vec<String> = Vec::new();
    for name in &frontends {
        if !ordered.contains(name) {
            ordered.push(name.clone());
        }
    }
    let total = ordered.len() as u64;

    // ---- 792 explicit delivery mode (PLAN-816 T-05 R1 F-01) ----
    if let Some(delivery_root) = &options.delivery_root {
        if ordered.iter().any(|p| p != "rust") || ordered.is_empty() {
            return Err(ToolError::invalid_field(
                "delivery_root",
                format!("delivery mode serves rust only; request declares {ordered:?}"),
            ));
        }
        proc_host::progress(1, Some(2), "generate rust delivery");
        crate::rust_ui::generate_rust_ui_delivery_with_request(&root, delivery_root, request)
            .map_err(|e| ToolError::internal(format!("rust delivery failed: {e}")))?;
        let (output_root, files_written) = aggregate_output_root(&root, &[delivery_root.clone()]);
        return Ok(GenerationReport {
            output_root: output_root.to_string_lossy().to_string(),
            frontends: ordered,
            files_written,
            duration_ms: 0,
        });
    }

    // ---- Real generation (dispatch by profile) ----
    let mut output_dirs: Vec<PathBuf> = Vec::new();
    for (idx, profile) in ordered.iter().enumerate() {
        proc_host::progress(
            idx as u64 + 1,
            Some(total + 1),
            &format!("generate {profile}"),
        );
        generate_profile(&root, request, profile, options)?;
        // F-816-T05-R2-02：走查锚点绑定**本次生成实际落点**。显式
        // output 重定向时四个可重定向 profile（rust/jet/ark/vscode——
        // vue/tauri 已在上臂具名拒绝）的产物都落在重定向目录本身；
        // 旧聚合按默认布局计数会把真实产物报成 "0 files under <默认根>"
        //（该默认根可能根本未创建）。
        let anchors: Vec<PathBuf> = match options.output.as_deref() {
            Some(out) => vec![out.to_path_buf()],
            None => profile_output_dirs(&root, profile),
        };
        // The walk anchor is each profile's REAL layout root (the same
        // constants the generators write to — never a guessed dir,
        // PLAN-815 R4-03 / F-815-T05-R4-03), deduped across profiles
        // (tauri shares gen/front/vue with a plain vue target).
        for dir in anchors {
            if !output_dirs.contains(&dir) {
                output_dirs.push(dir);
            }
        }
        if proc_host::cancelled() {
            return Err(ToolError::internal("operation aborted before completion"));
        }
    }

    proc_host::progress(total + 1, Some(total + 1), "count artifacts");
    let (output_root, files_written) = aggregate_output_root(&root, &output_dirs);
    Ok(GenerationReport {
        output_root: output_root.to_string_lossy().to_string(),
        frontends,
        files_written,
        duration_ms: 0, // filled by the worker
    })
}

/// The real generation arm for ONE profile (shared by the multi-target
/// loop above).
fn generate_profile(
    root: &Path,
    request: &GenerationRequest,
    profile: &str,
    options: &GenerateOptions,
) -> Result<(), ToolError> {
    let output = options.output.as_deref();
    let project = options.project.unwrap_or(true);
    match profile {
        "vue" => {
            if let Some(out) = output {
                return Err(ToolError::invalid_field(
                    "output",
                    format!(
                        "explicit output redirect is not served for vue (writes the project's gen/front/vue layout); got {}",
                        out.display()
                    ),
                ));
            }
            // PLAN-036 T-04（AC-01/V-01）：generate_ui vue 工具链入口与
            // run/build 同律前置准入——声明官方包非法即具名拒绝。
            // PLAN-036 R-03：冻结准入身份注入后续 receipt 写点。
            let gate_project = crate::vue::VueProject::from_workspace_with_request(root, request)
                .map_err(|e| ToolError::internal(format!("project context failed: {e}")))?;
            let frozen_theme = match gate_project.app_dir() {
                Some(app_dir) => crate::theme_package::admit_generation_theme_inputs(&app_dir)
                    .map_err(ToolError::internal)?,
                None => None,
            };
            drop(gate_project);
            crate::vue::incremental_compile_changed(root, Some(request))
                .map_err(|e| ToolError::internal(format!("incremental compile failed: {e}")))?;
            let mut project = crate::vue::VueProject::from_workspace_with_request(root, request)
                .map_err(|e| ToolError::internal(format!("project context failed: {e}")))?;
            project.set_frozen_theme_identity(frozen_theme);
            if !project.exists() {
                project
                    .generate()
                    .map_err(|e| ToolError::internal(format!("generation failed: {e}")))?;
            } else {
                project
                    .ensure_router_file()
                    .map_err(|e| ToolError::internal(format!("self-heal failed: {e}")))?;
                project
                    .ensure_code_editor_component()
                    .map_err(|e| ToolError::internal(format!("self-heal failed: {e}")))?;
                project
                    .refresh_component_dependencies()
                    .map_err(|e| ToolError::internal(format!("component dependencies refresh failed: {e}")))?;
                // PLAN-036 T-04（AC-03/V-04）：既有工程自愈路径补生成输入 receipt
                // （与 run/regen 同律；写失败=消费失败）。
                project
                    .write_theme_inputs_receipt()
                    .map_err(|e| ToolError::internal(format!("theme receipt failed: {e}")))?;
            }
        }
        "rust" => {
            crate::rust_ui::generate_rust_ui_with_request(root, output, project, request)
                .map_err(|e| ToolError::internal(format!("rust_ui generation failed: {e}")))?;
        }
        "iced" => {
            crate::iced_a2r::generate_iced_a2r_with_request(root, output, request)
                .map_err(|e| ToolError::internal(format!("iced A2R generation failed: {e}")))?;
        }
        "jet" => {
            crate::jet::generate_jet_project_with_request(root, output, project, request)
                .map_err(|e| ToolError::internal(format!("jet generation failed: {e}")))?;
        }
        "ark" => {
            crate::ark::generate_ark_project_with_request(root, output, project, request)
                .map_err(|e| ToolError::internal(format!("ark generation failed: {e}")))?;
        }
        "tauri" => {
            // Tauri frontends scaffold via the Vue generator; the tauri
            // backend config lands via generate_tauri_backend (same crate).
            crate::vue::incremental_compile_changed(root, Some(request))
                .map_err(|e| ToolError::internal(format!("incremental compile failed: {e}")))?;
            let project = crate::vue::VueProject::from_workspace_with_request(root, request)
                .map_err(|e| ToolError::internal(format!("project context failed: {e}")))?;
            if !project.exists() {
                project.generate().map_err(|e| {
                    ToolError::internal(format!("tauri frontend generation failed: {e}"))
                })?;
            }
            // PLAN-1073: the IPC client (`src/lib/api.ts`) and the Tauri
            // commands are generation artifacts too — parity with the run
            // path, so a generated project is complete before any build.
            auto_api_gen::api_gen::generate_api(root, "tauri").map_err(|e| {
                ToolError::internal(format!("tauri API client generation failed: {e}"))
            })?;
            crate::tauri_backend::generate_tauri_backend(root).map_err(|e| {
                ToolError::internal(format!("tauri backend generation failed: {e}"))
            })?;
        }
        "vscode" => {
            // PLAN-815 R4-04（F-815-T05-R4-04）：消费已求值请求——不再经
            // legacy 主 pac 自扫（vscode 第二真源反例的根修）。
            crate::vscode::generate_vscode_project_with_request(root, output, project, request)
                .map_err(|e| ToolError::internal(format!("vscode generation failed: {e}")))?;
        }
        other => {
            return Err(ToolError::invalid_field(
                "request",
                format!("render '{other}' is listed as served but has no dispatch arm"),
            ))
        }
    }
    Ok(())
}

/// `build_ui` (T-06): dispatch the request's render profile onto the real
/// build path.

/// PLAN-816 T-05 R1（F-05）：build 的 strict 信号（旧 CLI build 默认严格
/// 校验——跨进程显式传递，不用工具进程的全局状态冒充）。
pub fn build_report_with(
    request: &GenerationRequest,
    strict: Option<bool>,
) -> Result<BuildReport, ToolError> {
    // ---- Gates ----
    let frontends = request.frontend_names();
    let profile = frontends
        .iter()
        .map(|name| normalize_profile(name))
        .find(|name| BUILD_UI_SERVED_PROFILES.contains(name))
        .map(str::to_string);
    let Some(profile) = profile else {
        return Err(ToolError::invalid_field(
            "request",
            format!(
                "build_ui serves {BUILD_UI_SERVED_PROFILES:?} in this build (vm is interpreted — no build step); request declares {frontends:?}"
            ),
        ));
    };
    gate_on_validation(request)?;
    let root = project_root(request)?;
    // PLAN-815 R5（F-815-T05-R4-04）：包管理器单源=当前请求（见
    // set_tool_pm_for_request；guard 恢复 legacy 形态）。
    let _pm_guard = crate::pkg::set_tool_pm_for_request(request);
    let _strict_guard = StrictGuard::on(strict);

    // ---- Real build ----
    proc_host::progress(1, Some(2), "build project");
    let flow: Result<(), auto_val::AutoError> = match profile.as_str() {
        // PLAN-815 R4-04：build 链消费已求值请求（vue/vscode 此前走
        // legacy 主 pac 自扫=第二真源——F-815-T05-R4-04 根修）。
        "vue" => crate::vue::build_vue_project_with_request(&root, request).map_err(|e| e.into()),
        "rust" => crate::rust_ui::build_rust_ui_with_request(&root, request).map_err(|e| e.into()),
        "iced" => {
            crate::iced_a2r::build_iced_a2r_with_request(&root, request).map_err(|e| e.into())
        }
        "jet" => crate::jet::build_jet_project_with_request(&root, request).map_err(|e| e.into()),
        "ark" => crate::ark::build_ark_project_with_request(&root, request).map_err(|e| e.into()),
        "vscode" => {
            crate::vscode::build_vscode_project_with_request(&root, request).map_err(|e| e.into())
        }
        other => {
            return Err(ToolError::invalid_field(
                "request",
                format!("render '{other}' is listed as served but has no build arm"),
            ))
        }
    };

    let (outcome, error) = map_flow(flow.map(|_| crate::proc_host::FlowEnd::Completed));
    Ok(BuildReport {
        profile,
        outcome,
        duration_ms: 0,
        launch: None,
        error,
    })
}

/// The `run_ui` dispatch (T-06: full matrix): every profile's real run path.

/// PLAN-816 T-05 R1（F-05）：run 的命令行透传参数（`auto run -- <args>`
/// 旧语义）——穿进程边界到各 profile 真实运行链的既有 args 形参。
pub fn run_report_with(
    request: &GenerationRequest,
    args: Vec<String>,
) -> Result<RunReport, ToolError> {
    // ---- Gates (before any side effect) ----
    // Both checked desktop profiles use the package-aware host. The iced
    // profile retains its separate single-entry runner.
    match request.render.effective_backend.as_deref() {
        Some(profile @ (crate::host::AV_RUN_PROFILE | crate::host::RS_RUN_PROFILE)) => {
            return run_checked_desktop(request, args, profile);
        }
        _ => {}
    }
    let frontends = request.frontend_names();
    let profile = frontends
        .iter()
        .map(|name| normalize_profile(name))
        .find(|name| RUN_UI_SERVED_PROFILES.contains(name))
        .map(str::to_string);
    let Some(profile) = profile else {
        return Err(ToolError::invalid_field(
            "request",
            format!(
                "run_ui serves {RUN_UI_SERVED_PROFILES:?} in this build; request declares {frontends:?}"
            ),
        ));
    };
    gate_on_validation(request)?;
    let (_, args) = parse_av_window_option(&profile, args, cfg!(target_os = "linux"))?;
    let root = project_root(request)?;
    // PLAN-815 R5（F-815-T05-R4-04）：包管理器单源=当前请求（见
    // set_tool_pm_for_request；guard 恢复 legacy 形态）。
    let _pm_guard = crate::pkg::set_tool_pm_for_request(request);

    // ---- Real run (dispatch by profile) ----
    let flow: Result<proc_host::FlowEnd, auto_val::AutoError> = match profile.as_str() {
        "vue" => crate::run_vue::run_vue_flow(&root, args.clone(), Some(request)),
        "vm" => crate::run_vm::run_vm_ui_flow(
            &root,
            args.clone(),
            &crate::rust_ui::PacSource::from_request(request),
        ),
        "rust" => {
            // automan's rule: a rust-render project is a UI project iff it
            // has a front source dir; plain rust projects are not UI
            // execution. PLAN-815 T-06 R1（F-815-T06-R1-01）：判定消费
            // 请求声明的前端目录（无声明=默认 src/front 正控保持）。
            let front_dir = crate::util::request_front_dir(&root, request)
                .unwrap_or_else(|| root.join("src").join("front"));
            if !front_dir.exists() {
                return Err(ToolError::invalid_field(
                    "request",
                    format!(
                        "render 'rust' without a front source dir ({}) is not a UI project",
                        front_dir.display()
                    ),
                ));
            }
            crate::rust_ui::run_rust_ui_with_request(&root, args.clone(), request)
                .map(|_| proc_host::FlowEnd::Completed)
        }
        "iced" => crate::iced_a2r::run_iced_a2r_with_request(&root, args.clone(), request),
        "jet" => crate::jet::run_jet_project_with_request(&root, args.clone(), request)
            .map(|_| proc_host::FlowEnd::Completed),
        "ark" => crate::ark::run_ark_project_with_request(&root, args.clone(), request)
            .map(|_| proc_host::FlowEnd::Completed),
        "tauri" => crate::tauri::run_tauri_project_with_request(&root, args.clone(), request)
            .map(|_| proc_host::FlowEnd::Completed),
        "vscode" => crate::vscode::run_vscode_project_with_request(&root, args.clone(), request)
            .map(|_| proc_host::FlowEnd::Completed),
        other => {
            return Err(ToolError::invalid_field(
                "request",
                format!("render '{other}' is listed as served but has no dispatch arm"),
            ))
        }
    };

    let (outcome, error) = map_flow(flow);
    Ok(RunReport {
        profile,
        outcome,
        duration_ms: 0, // filled by the worker
        launch: None,   // filled by the worker from the launched cell
        error,
    })
}

/// Selected AV desktop window carrier on Linux (`auto run -r av [--av-window independent|rq]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvWindowMode {
    Independent,
    Rq,
}

/// Validates and consumes `--av-window <independent|rq>` (or `--av-window=<val>`) before any side
/// effect. Only supported on Linux checked AV (`profile == "av" && is_linux`); strips the flag so
/// it never leaks into app arguments.
pub fn parse_av_window_option(
    profile: &str,
    args: Vec<String>,
    is_linux: bool,
) -> Result<(AvWindowMode, Vec<String>), ToolError> {
    let mut selected: Option<AvWindowMode> = None;
    let mut forwarded = Vec::with_capacity(args.len());
    let mut it = args.into_iter().peekable();
    while let Some(arg) = it.next() {
        let raw_val = if arg == "--av-window" {
            let next = it.next().ok_or_else(|| {
                ToolError::invalid_field(
                    "args",
                    "`--av-window` requires a value (`independent` or `rq`)",
                )
            })?;
            Some(next)
        } else if let Some(v) = arg.strip_prefix("--av-window=") {
            Some(v.to_string())
        } else {
            None
        };

        let Some(val) = raw_val else {
            forwarded.push(arg);
            continue;
        };

        if !is_linux {
            return Err(ToolError::invalid_field(
                "args",
                "`--av-window` is supported only on Linux AV sessions",
            ));
        }
        if profile != crate::host::AV_RUN_PROFILE {
            return Err(ToolError::invalid_field(
                "args",
                format!("`--av-window` is only supported with `-r av` (got `{profile}`)"),
            ));
        }
        if selected.is_some() {
            return Err(ToolError::invalid_field(
                "args",
                "duplicate `--av-window` option",
            ));
        }
        let parsed = match val.as_str() {
            "independent" => AvWindowMode::Independent,
            "rq" => AvWindowMode::Rq,
            other => {
                return Err(ToolError::invalid_field(
                    "args",
                    format!("unknown `--av-window` value `{other}` (expected `independent` or `rq`)"),
                ));
            }
        };
        selected = Some(parsed);
    }
    Ok((selected.unwrap_or(AvWindowMode::Independent), forwarded))
}

/// Scope the checked engine and topology to this tool operation.
#[cfg(feature = "ace-vue")]
struct CheckedDesktopEnv {
    engine: Option<std::ffi::OsString>,
    topology: Option<std::ffi::OsString>,
    vm_merge: Option<std::ffi::OsString>,
    vm_with_http: Option<std::ffi::OsString>,
    backend_impl: Option<std::ffi::OsString>,
    av_window: Option<std::ffi::OsString>,
}

#[cfg(feature = "ace-vue")]
impl CheckedDesktopEnv {
    fn install(
        profile: &str,
        engine: &str,
        av_window: AvWindowMode,
    ) -> Result<(&'static str, Self), ToolError> {
        let inherited = std::env::var("AUTO_UI_BACK_TOPOLOGY")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .filter(|v| !v.is_empty());
        let topology = match inherited.as_deref() {
            None | Some("merged") => "merged",
            Some("split") => "split",
            Some("service") => "service",
            Some(other) => {
                return Err(ToolError::invalid_field(
                    "request",
                    format!(
                        "run_ui `{profile}`: unknown AUTO_UI_BACK_TOPOLOGY `{other}` in the tool environment (merged|split|service)"
                    ),
                ))
            }
        };
        let guard = Self {
            engine: std::env::var_os("AUTO_UI_ENGINE"),
            topology: std::env::var_os("AUTO_UI_BACK_TOPOLOGY"),
            vm_merge: std::env::var_os("AUTO_VM_MERGE"),
            vm_with_http: std::env::var_os("AUTO_VM_WITH_HTTP"),
            backend_impl: std::env::var_os("AUTO_BACKEND_IMPL"),
            av_window: std::env::var_os("AUTO_UI_AV_WINDOW"),
        };
        std::env::set_var("AUTO_UI_ENGINE", engine);
        std::env::set_var("AUTO_UI_BACK_TOPOLOGY", topology);
        std::env::set_var("AUTO_VM_MERGE", "1");
        std::env::remove_var("AUTO_VM_WITH_HTTP");
        std::env::set_var("AUTO_BACKEND_IMPL", "vm");
        match av_window {
            AvWindowMode::Rq => std::env::set_var("AUTO_UI_AV_WINDOW", "rq"),
            AvWindowMode::Independent => std::env::remove_var("AUTO_UI_AV_WINDOW"),
        }
        Ok((topology, guard))
    }
}

#[cfg(feature = "ace-vue")]
impl Drop for CheckedDesktopEnv {
    fn drop(&mut self) {
        fn restore(key: &str, value: &Option<std::ffi::OsString>) {
            match value {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
        restore("AUTO_UI_ENGINE", &self.engine);
        restore("AUTO_UI_BACK_TOPOLOGY", &self.topology);
        restore("AUTO_VM_MERGE", &self.vm_merge);
        restore("AUTO_VM_WITH_HTTP", &self.vm_with_http);
        restore("AUTO_BACKEND_IMPL", &self.backend_impl);
        restore("AUTO_UI_AV_WINDOW", &self.av_window);
    }
}

/// Dispatch through the checked desktop host selected by the run profile.
fn run_checked_desktop(
    request: &GenerationRequest,
    args: Vec<String>,
    profile: &str,
) -> Result<RunReport, ToolError> {
    #[cfg(not(feature = "ace-vue"))]
    {
        let _ = (request, args);
        Err(ToolError::invalid_field(
            "request",
            format!("run_ui `{profile}` needs auto-ui-tool built with --features ace-vue (ace-bridge): {profile}.lane-unavailable"),
        ))
    }
    #[cfg(feature = "ace-vue")]
    {
        let (av_window, args) = parse_av_window_option(profile, args, cfg!(target_os = "linux"))?;
        gate_on_validation(request)?;
        let root = project_root(request)?;
        let _pm_guard = crate::pkg::set_tool_pm_for_request(request);
        let (engine, lane) = if profile == crate::host::RS_RUN_PROFILE {
            ("a2r", "A2R")
        } else {
            ("ace", "AV")
        };
        let (topology, _env) = CheckedDesktopEnv::install(profile, engine, av_window)?;
        println!(
            "  {} checked {lane} desktop: AUTO_UI_ENGINE={engine}, topology={topology}",
            "→".bright_cyan()
        );
        let flow = crate::run_vm::run_vm_ui_flow(
            &root,
            args,
            &crate::rust_ui::PacSource::from_request(request),
        );
        let (outcome, error) = map_flow(flow);
        Ok(RunReport {
            profile: profile.to_string(),
            outcome,
            duration_ms: 0, // filled by the worker
            launch: None,   // filled by the worker from the launched cell
            error,
        })
    }
}

/// Map a flow result to (outcome, error), recognizing cancellations.
fn map_flow(flow: Result<proc_host::FlowEnd, auto_val::AutoError>) -> (RunOutcome, Option<String>) {
    match flow {
        Ok(proc_host::FlowEnd::Completed) => {
            // PLAN-815 R5（F-815-T05-R4-05-P1）：取消/EOF 之后到达的 Ok
            // 不是 completed——操作的执行已被取消打断（例如捕获排水在
            // 停止后返回的 Ok 路径），终态必须诚实为 cancelled。
            if proc_host::cancelled() {
                (RunOutcome::Cancelled, None)
            } else {
                (RunOutcome::Completed, None)
            }
        }
        Ok(proc_host::FlowEnd::Cancelled) => (RunOutcome::Cancelled, None),
        Err(e) => {
            let text = e.to_string();
            // F-815-T05-R1-05: a cancelled flow is Cancelled regardless of
            // which sentinel surfaced — a plain failure stays Failed.
            if proc_host::cancelled() || proc_host::cancelled_err(&text) {
                (RunOutcome::Cancelled, None)
            } else {
                (RunOutcome::Failed, Some(text))
            }
        }
    }
}

/// Real per-profile generation output roots (PLAN-815 R4-03 /
/// F-815-T05-R4-03): the SAME layout constants the generators write to —
/// vue/jet/ark/vscode under `gen/front/<profile>`; **tauri** covers BOTH
/// halves (Vue frontend in `gen/front/vue` + tauri backend in
/// `gen/back/rust` — the multi-output boundary); rust lands in the shared
/// workspace member. The report walks these roots; a root that does not
/// exist counts zero files honestly.
pub fn profile_output_dirs(root: &Path, profile: &str) -> Vec<PathBuf> {
    let gen_front = |name: &str| root.join("gen").join("front").join(name);
    match profile {
        "vue" => vec![gen_front("vue")],
        "iced" => vec![gen_front("iced")],
        "jet" => vec![gen_front("jet")],
        "ark" => vec![gen_front("ark")],
        "vscode" => vec![gen_front("vscode")],
        "tauri" => vec![gen_front("vue"), root.join("gen").join("back").join("rust")],
        "rust" => {
            // rust_ui generates into the shared workspace member.
            let ws = crate::rust_ui::resolve_rust_workspace_dir(root);
            vec![ws.join(auto_api_gen::generated_build::member_dir_name(
                root,
                auto_api_gen::generated_build::MemberRole::Front,
            ))]
        }
        _ => Vec::new(),
    }
}

/// Aggregate the walk oracle: `files_written` counts the deduped union of
/// the real per-profile roots; the reported `output_root` is the single
/// root when one, else the deepest shared ancestor (tauri → `gen/`,
/// [vue, jet] → `gen/front`; mixed roots outside `gen/` fall back to the
/// project root).
pub fn aggregate_output_root(root: &Path, dirs: &[PathBuf]) -> (PathBuf, u64) {
    let files_written: u64 = dirs.iter().map(|dir| count_files(dir)).sum();
    let output_root = match dirs {
        [single, ..] if dirs.len() == 1 => single.clone(),
        many => {
            let mut shared: Vec<std::path::Component<'_>> =
                many[0].components().collect::<Vec<_>>();
            for dir in &many[1..] {
                let comps = dir.components().collect::<Vec<_>>();
                let common = shared
                    .iter()
                    .zip(comps.iter())
                    .take_while(|(a, b)| a == b)
                    .count();
                shared.truncate(common);
            }
            if shared.is_empty() {
                root.to_path_buf()
            } else {
                shared.iter().collect::<PathBuf>()
            }
        }
    };
    (output_root, files_written)
}

fn gate_on_validation(request: &GenerationRequest) -> Result<(), ToolError> {
    let report = crate::validate::validate_request(request);
    if report.ok {
        return Ok(());
    }
    let errors: Vec<String> = report
        .findings
        .iter()
        .filter(|f| f.severity == auto_tool_protocol::Severity::Error)
        .map(|f| format!("{}: {}", f.code, f.message))
        .collect();
    Err(ToolError::invalid_field(
        "request",
        format!("request failed validation: {errors:?}"),
    ))
}

/// Absolute project root (the I-PROJECT anchor; validate guarantees it when
/// present and existing — the gate ordering makes the unwrap honest).
fn project_root(request: &GenerationRequest) -> Result<PathBuf, ToolError> {
    match &request.project_root {
        Some(root) if root.is_absolute() => Ok(root.clone()),
        _ => Err(ToolError::invalid_field(
            "project_root",
            "work operations require an absolute project_root",
        )),
    }
}

/// Count files under `root` recursively (generation oracle: measured on
/// disk, not the generator's self-report).
fn count_files(root: &Path) -> u64 {
    let mut count = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                count += 1;
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::{parse_av_window_option, AvWindowMode};

    #[test]
    fn av_window_option_parses_on_linux_av_and_strips_args() {
        let (mode, rest) = parse_av_window_option(
            "av",
            vec!["--av-window".into(), "rq".into(), "--keep".into()],
            true,
        )
        .unwrap();
        assert_eq!(mode, AvWindowMode::Rq);
        assert_eq!(rest, vec!["--keep".to_string()]);

        let (mode, rest) = parse_av_window_option(
            "av",
            vec!["--av-window=independent".into(), "x".into()],
            true,
        )
        .unwrap();
        assert_eq!(mode, AvWindowMode::Independent);
        assert_eq!(rest, vec!["x".to_string()]);

        let (mode, rest) = parse_av_window_option("av", vec!["--keep".into()], false).unwrap();
        assert_eq!(mode, AvWindowMode::Independent);
        assert_eq!(rest, vec!["--keep".to_string()]);
    }

    #[test]
    fn av_window_option_rejects_invalid_platforms_profiles_duplicates_and_values() {
        // Windows / non-Linux rejected even on av
        assert!(parse_av_window_option("av", vec!["--av-window=rq".into()], false).is_err());
        // Non-AV profiles rejected on Linux
        for prof in ["rs", "vm", "rust", "vue"] {
            assert!(
                parse_av_window_option(prof, vec!["--av-window=rq".into()], true).is_err(),
                "profile {prof} must reject --av-window"
            );
        }
        // Missing value
        assert!(parse_av_window_option("av", vec!["--av-window".into()], true).is_err());
        // Unknown value
        assert!(parse_av_window_option("av", vec!["--av-window=desktop".into()], true).is_err());
        assert!(parse_av_window_option("av", vec!["--av-window=".into()], true).is_err());
        // Duplicate flags (even identical)
        assert!(parse_av_window_option(
            "av",
            vec!["--av-window".into(), "rq".into(), "--av-window=rq".into()],
            true,
        )
        .is_err());
    }
}
