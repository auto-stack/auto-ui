//! Tauri project generation and build utilities
//!
//! This module provides the complete Tauri + Vue + shadcn-vue project workflow:
//! 1. Generate Vue project structure
//! 2. Generate Tauri backend structure
//! 3. Package install (bun/npm/pnpm)
//! 4. Install shadcn-vue components
//! 5. Run tauri dev (which runs both Vue dev server and Tauri backend)
//!
//! Plan 151: Tauri IPC Mode - When backend: { front: "tauri", back: "rust" },
//! generates a complete Rust backend crate from AutoLang source files.
//!
//! PLAN-1073 closure: `api.at` yields the IPC client, the Tauri commands and
//! the in-process backend crate ([`crate::tauri_backend`]); after `tauri
//! init`, [`crate::tauri_backend::wire_tauri_shell`] binds the shell to that
//! crate, declares the command permissions and grants them to window `main`.
//! A contract or backend that fails to generate is an error — the project is
//! never started on stale or missing commands.

use std::path::Path;

use colored::Colorize;

use auto_val::AutoResult;

/// Run Tauri dev server (full workflow: generate Vue, install deps, run)
///
/// Steps:
/// 1. Generate Vue project structure if not exists
/// 2. Generate API client code (if api.at exists)
/// 3. Generate Rust backend crate (Plan 151: if backend: { front: "tauri", back: "rust" })
/// 4. npm install
/// 5. Install shadcn-vue components
/// 6. Initialize Tauri if not exists
/// 7. npm run tauri dev (no build needed for dev mode)
pub fn run_tauri_project(root_dir: &Path, args: Vec<String>) -> AutoResult<()> {
    run_tauri_project_inner(root_dir, args, None)
}

/// 请求路径（PLAN-809 R1-F02）。
pub fn run_tauri_project_with_request(
    root_dir: &Path,
    args: Vec<String>,
    req: &auto_project_model::generation_request::GenerationRequest,
) -> AutoResult<()> {
    run_tauri_project_inner(root_dir, args, Some(req))
}

fn run_tauri_project_inner(
    root_dir: &Path,
    _args: Vec<String>,
    req: Option<&auto_project_model::generation_request::GenerationRequest>,
) -> AutoResult<()> {
    println!(
        "{}",
        "Running Tauri dev server (backend: tauri)".bright_cyan()
    );

    // Load Vue project context
    let project = match req {
        Some(r) => crate::vue::VueProject::from_workspace_with_request(root_dir, r)?,
        None => crate::vue::VueProject::from_workspace(root_dir)?,
    };

    // Check if Tauri is already initialized
    let vue_dir = root_dir.join("gen").join("front").join("vue");
    let tauri_dir = vue_dir.join("src-tauri");
    let tauri_exists = tauri_dir.exists();

    // Step 1: Generate project structure if not exists
    let total_steps = if project.exists() {
        if tauri_exists {
            5
        } else {
            6
        }
    } else {
        if tauri_exists {
            6
        } else {
            7
        }
    };
    let mut current_step = 0;

    if !project.exists() {
        current_step += 1;
        println!();
        println!(
            "▶ Step {}/{}: Generating Vue project...",
            current_step, total_steps
        );
        project.generate()?;
    }

    // Plan 465 T7: desktop host shell + registry refresh on every run
    // (AUTO_DESKTOP propagates from `auto run --render tauri --desktop`).
    if crate::vue::desktop_mode() {
        project.generate_desktop_host()?;
    }

    // Step 2: Generate API client code (if api.at exists)
    current_step += 1;
    println!();
    println!(
        "▶ Step {}/{}: Generating API client...",
        current_step, total_steps
    );
    auto_api_gen::api_gen::generate_api(root_dir, "tauri")?;

    // Plan 151 / PLAN-1073 Step 2.5: the in-process Rust backend crate. A
    // project without an `api.at` contract has none; one whose backend fails
    // to generate must not start on stale or missing commands.
    if let Some(plan) = crate::tauri_backend::generate_tauri_backend(root_dir)? {
        current_step += 1;
        println!();
        println!(
            "▶ Step {}/{}: Generated Rust backend crate `{}` ({} command(s))",
            current_step,
            total_steps,
            plan.package_name,
            plan.commands.len()
        );
    }

    // Step 3: Materialize bundled shadcn-vue ui components (PLAN-457).
    // Offline copies land BEFORE the dependency install so package.json is
    // complete when pnpm resolves — same ordering as run/build vue paths.
    current_step += 1;
    println!();
    println!(
        "▶ Step {}/{}: Materializing UI components...",
        current_step, total_steps
    );
    project.materialize_ui_components()?;

    // Step 4: npm install + registry fallback for non-bundled components
    current_step += 1;
    println!();
    println!(
        "▶ Step {}/{}: Installing dependencies...",
        current_step, total_steps
    );
    project.npm_install()?;

    println!();
    println!("▶ Checking shadcn-vue components...");
    project.install_shadcn_components()?;

    // Step 5: Initialize Tauri if not exists
    if !tauri_exists {
        current_step += 1;
        println!();
        println!(
            "▶ Step {}/{}: Initializing Tauri...",
            current_step, total_steps
        );
        init_tauri(&vue_dir)?;
    }

    // Step 5.5: Re-generate Tauri API code and register commands in lib.rs
    // (must run AFTER tauri init because --force overwrites src-tauri/src/)
    auto_api_gen::api_gen::generate_api(root_dir, "tauri")?;
    // Plan 465 T7: only register commands when the api generator actually
    // emitted them — a no-api project (desktop host) must keep the tauri
    // init's vanilla lib.rs, or `mod commands` fails to compile (E0583).
    // PLAN-1073: wiring also binds the backend crate, declares the command
    // permissions and grants them to window `main`.
    crate::tauri_backend::wire_tauri_shell(root_dir)?;

    // Step 6: Run Tauri dev (no build needed - tauri dev handles it)
    current_step += 1;
    println!();
    println!(
        "▶ Step {}/{}: Starting Tauri dev server...",
        current_step, total_steps
    );
    run_tauri_dev(root_dir)?;

    Ok(())
}

/// Plan 465 T7: desktop host window config — fullscreen webview (R5:
/// 一个 tauri 全屏 webview = 一个虚拟桌面). JSON-edit `app.windows[0]`:
/// `fullscreen: true`（无该数组/对象形态时尽力而为跳过，不硬造）。
fn apply_desktop_window_config(conf: &str) -> AutoResult<String> {
    let mut v: serde_json::Value = serde_json::from_str(conf)
        .map_err(|e| format!("Failed to parse tauri.conf.json: {}", e))?;
    let Some(windows) = v["app"]["windows"].as_array_mut() else {
        return Ok(conf.to_string());
    };
    if let Some(first) = windows.first_mut() {
        first["fullscreen"] = serde_json::Value::Bool(true);
        println!("  {} Tauri desktop window: fullscreen", "✓".bright_green());
    }
    serde_json::to_string_pretty(&v)
        .map(|s| {
            format!(
                "{}
",
                s
            )
        })
        .map_err(|e| e.into())
}

/// Initialize Tauri in the Vue project.
///
/// Public for explicit build lanes (PLAN-1073 `plan1073_tauri_build`): they
/// run the same `generate → install → init → wire` sequence as
/// [`run_tauri_project`] without starting the dev server.
pub fn init_tauri(vue_dir: &Path) -> AutoResult<()> {
    // Step 1: Install Tauri CLI as dev dependency
    println!("  Installing @tauri-apps/cli...");
    crate::pkg::add_packages(&["@tauri-apps/cli@^2"], true, vue_dir)
        .map_err(|e| format!("Failed to install @tauri-apps/cli: {}", e))?;
    println!("  ✓ @tauri-apps/cli installed");

    // Step 2: Install Tauri API as dependency
    println!("  Installing @tauri-apps/api...");
    crate::pkg::add_packages(&["@tauri-apps/api@^2"], false, vue_dir)
        .map_err(|e| format!("Failed to install @tauri-apps/api: {}", e))?;
    println!("  ✓ @tauri-apps/api installed");

    // Step 3: Install cross-env for cross-platform environment variables
    println!("  Installing cross-env...");
    crate::pkg::add_packages(&["cross-env"], true, vue_dir)
        .map_err(|e| format!("Failed to install cross-env: {}", e))?;
    println!("  ✓ cross-env installed");

    // Step 4: Add dev:tauri script to package.json if not present
    let package_json_path = vue_dir.join("package.json");
    if package_json_path.exists() {
        let content = std::fs::read_to_string(&package_json_path)
            .map_err(|e| format!("Failed to read package.json: {}", e))?;

        // Check if dev:tauri script exists
        if !content.contains("\"dev:tauri\"") {
            // Add dev:tauri script by finding the scripts section and adding it
            // This is a simple string replacement approach
            if let Some(pos) = content.find("\"dev\":") {
                // Find the end of the dev script line
                let before = &content[..pos];
                let after = &content[pos..];

                // Find where to insert (after the "dev" script line ends)
                if let Some(line_end) = after.find('\n') {
                    let dev_line = &after[..line_end];
                    let rest = &after[line_end..];

                    let updated = format!(
                        "{}{}\n    \"dev:tauri\": \"cross-env TAURI_ENV=1 vite\",{}",
                        before, dev_line, rest
                    );

                    std::fs::write(&package_json_path, updated)
                        .map_err(|e| format!("Failed to write package.json: {}", e))?;
                    println!("  ✓ Added dev:tauri script to package.json");
                }
            }
        }
    }

    // Step 5: Initialize Tauri using the package manager's exec command
    // Note: Vite dev server runs on port 3000 (configured in vue.rs)
    // Use --ci flag for non-interactive mode
    // Use --force to overwrite existing configuration
    let pm = crate::pkg::display_name();
    let before_dev_cmd = format!("{} run dev:tauri", pm);
    let init_args: Vec<&str> = vec![
        "init",
        "--ci",
        "--force",
        "--app-name",
        "App",
        "--window-title",
        "App",
        "--dev-url",
        "http://localhost:3000",
        "--before-dev-command",
        &before_dev_cmd,
        "--frontend-dist",
        "../dist",
    ];

    println!(
        "  Running: {} tauri {}",
        crate::pkg::exec_cmd(),
        init_args.join(" ")
    );

    crate::pkg::exec_local("tauri", &init_args, vue_dir)
        .map_err(|e| format!("Tauri init failed: {}", e))?;

    // Step 4.5: Update tauri.conf.json to use port 3000 (tauri init defaults to 5173)
    let tauri_conf = vue_dir.join("src-tauri").join("tauri.conf.json");
    if tauri_conf.exists() {
        let content = std::fs::read_to_string(&tauri_conf)
            .map_err(|e| format!("Failed to read tauri.conf.json: {}", e))?;
        // Replace default port 5173 with 3000
        let mut updated = content.replace("\"http://localhost:5173\"", "\"http://localhost:3000\"");
        // Plan 465 T7: desktop host window — fullscreen (R5: 一个 tauri 全屏
        // webview = 一个虚拟桌面) + honor AUTO_FRONT_PORT so `--front-port`
        // keeps the devUrl and the vite server in sync.
        if crate::vue::desktop_mode() {
            if let Some(port) = std::env::var("AUTO_FRONT_PORT")
                .ok()
                .filter(|p| !p.is_empty())
            {
                updated = updated.replace(
                    "http://localhost:3000",
                    &format!("http://localhost:{}", port),
                );
            }
            updated = apply_desktop_window_config(&updated)?;
        }
        std::fs::write(&tauri_conf, updated)
            .map_err(|e| format!("Failed to write tauri.conf.json: {}", e))?;
        println!("  ✓ Updated tauri.conf.json to use port 3000");
    }

    // Step 5: Add empty [workspace] to src-tauri/Cargo.toml to exclude from root workspace
    let tauri_cargo_toml = vue_dir.join("src-tauri").join("Cargo.toml");
    if tauri_cargo_toml.exists() {
        let content = std::fs::read_to_string(&tauri_cargo_toml)
            .map_err(|e| format!("Failed to read src-tauri/Cargo.toml: {}", e))?;

        // Only add if not already present
        if !content.contains("[workspace]") {
            let updated = format!(
                "{}\n\n# Exclude from root workspace\n[workspace]\n",
                content
            );
            std::fs::write(&tauri_cargo_toml, updated)
                .map_err(|e| format!("Failed to write src-tauri/Cargo.toml: {}", e))?;
            println!("  ✓ Added [workspace] to exclude from root workspace");
        }
    }

    println!("  ✓ Tauri initialized");

    Ok(())
}

/// Run tauri dev
fn run_tauri_dev(root_dir: &Path) -> AutoResult<()> {
    let vue_dir = root_dir.join("gen").join("front").join("vue");

    if !vue_dir.exists() {
        return Err("Vue project directory not found. Please run 'auto gen' first.".into());
    }

    println!();
    println!(
        "{} {}",
        "Starting Tauri dev...".bright_green(),
        "(this may take a while for first build)".bright_black()
    );
    println!();

    // Use npx tauri dev instead of npm run tauri dev
    // (tauri CLI is installed as dev dependency, exec can run it directly)
    crate::pkg::exec_local("tauri", &["dev"], &vue_dir)
        .map_err(|e| format!("Tauri dev failed: {}", e))?;

    Ok(())
}
