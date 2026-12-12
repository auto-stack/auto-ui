//! `age-2d-studio` CLI & workbench runner for headless TileSet/TileMap authoring
//! scripts (`--script`) and live desktop preview (`--project`).

use std::env;
use std::fs;
use std::path::PathBuf;

use agp::renderer::GpuDevice;
use autographics_auto_driver::studio2d::{Studio2dAction, Studio2dSession};

struct CliArgs {
    work_dir: PathBuf,
    script: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    report: Option<PathBuf>,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = env::args().skip(1);
    let mut work_dir = None;
    let mut script = None;
    let mut out_dir = None;
    let mut report = None;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--work-dir" | "--project" => {
                work_dir = Some(PathBuf::from(args.next().ok_or("missing --work-dir")?))
            }
            "--script" => script = Some(PathBuf::from(args.next().ok_or("missing --script")?)),
            "--out-dir" => out_dir = Some(PathBuf::from(args.next().ok_or("missing --out-dir")?)),
            "--report" => report = Some(PathBuf::from(args.next().ok_or("missing --report")?)),
            other => return Err(format!("unknown flag: {other}")),
        }
    }
    Ok(CliArgs {
        work_dir: work_dir.ok_or("missing --work-dir <dir>")?,
        script,
        out_dir,
        report,
    })
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let script_path = args.script.unwrap_or_else(|| args.work_dir.join("studio_script.json"));
    let out_dir = args.out_dir.unwrap_or_else(|| args.work_dir.join("studio_out"));
    let raw = fs::read(&script_path)
        .map_err(|e| format!("read script {}: {e}", script_path.display()))?;
    let actions: Vec<Studio2dAction> =
        serde_json::from_slice(&raw).map_err(|e| format!("parse script: {e}"))?;

    let gpu = GpuDevice::new().map_err(|e| format!("GpuDevice: {e}"))?;
    let mut session = Studio2dSession::new(&args.work_dir)?;
    let report = session.run_script(&gpu, &actions, &out_dir)?;
    if let Some(rp) = args.report {
        if let Some(parent) = rp.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir report: {e}"))?;
        }
        let json = serde_json::to_vec_pretty(&report).map_err(|e| format!("serialize: {e}"))?;
        fs::write(&rp, json).map_err(|e| format!("write report: {e}"))?;
    }
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("age-2d-studio error: {err}");
        std::process::exit(1);
    }
}
