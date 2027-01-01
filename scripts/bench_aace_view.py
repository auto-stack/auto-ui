"""Same-core (taskset -c 0) interleaved A/B microbenchmark for AACE Store view() hot paths.

Compares three regimes per (app, backend) across 3 interleaved rounds:
  A: AACE_STORE_VIEW_OPT=0 + AUTO_STYLE_CACHE=0 (uncached style + cloning Store view)
  B: AACE_STORE_VIEW_OPT=0 + AUTO_STYLE_CACHE=1 (thread-local style cache + cloning Store view)
  C: AACE_STORE_VIEW_OPT=1 + AUTO_STYLE_CACHE=1 (thread-local style cache + borrow/static-style view)

Asserts byte-identical Debug View digests across A, B, and C under default, dark, and narrow modes.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys


UI = Path(__file__).resolve().parents[1]
ART = Path("/home/zpm/autostack/plan-artifacts/aace-spark")
FRONTEND = ART / "ui-frontend/bin/ui-frontend"
SDK = Path("/home/zpm/autostack/plan-artifacts/plan-1526/sdk-v1")
VM_SRC = ART / "aav-ui/workspace/aav_ui_recovered/src"
TARGET = ART / "target-desktop"

BENCH_MAIN_RS = r'''
mod app;
mod palette;

use app::{App, AppMsg};
use auto_ui_runtime::ui::{style::theme, Component, View};
use std::hint::black_box;
use std::time::Instant;

#[allow(dead_code)]
fn display_text(value: impl Into<String>, classes: &str) -> View<AppMsg> {
    use auto_ui_runtime::ui::style::StyleClass;
    let mut text = View::text_styled(value, classes);
    if let View::Text { style: Some(style), .. } = &mut text {
        for class in &mut style.classes {
            if matches!(class, StyleClass::FontMono) {
                *class = StyleClass::FontFamily("mono".into());
            }
        }
    }
    text
}
#[allow(dead_code)]
fn storage_get(_key: &str) -> String { String::new() }
#[allow(dead_code)]
fn storage_set(_key: &str, _value: &str) {}
#[allow(dead_code)]
fn clipboard_get() -> String { String::new() }
#[allow(dead_code)]
fn clipboard_set(_text: &str) -> bool { false }
#[allow(dead_code)]
fn tracing() -> bool { false }
#[allow(dead_code)]
fn record_event(_msg: &AppMsg, _app: &App) {}
#[allow(dead_code)]
fn calculation_limit(_app: &App) {}
#[allow(dead_code)]
fn aace_video_src(src: String) -> String { src }

fn count_nodes(v: &View<AppMsg>) -> usize {
    match v {
        View::Empty => 0,
        View::Column { children, .. }
        | View::Row { children, .. } => 1 + children.iter().map(count_nodes).sum::<usize>(),
        View::Grid { cells, .. } => 1 + cells.iter().map(count_nodes).sum::<usize>(),
        View::Container { child, .. }
        | View::Scrollable { child, .. } => 1 + count_nodes(child),
        View::Button { content: Some(c), .. } => 1 + count_nodes(c),
        View::MouseArea { content, .. } => 1 + count_nodes(content),
        View::Popover { anchor, content, .. } => {
            let a = match anchor {
                auto_ui_runtime::ui::view::PopoverAnchor::Widget(w) => count_nodes(w),
                _ => 0,
            };
            1 + a + count_nodes(content)
        }
        _ => 1,
    }
}

fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

fn main() {
    let iters: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(200);
    let warmup: usize = 20;

    let app = App::new();

    // Parity digests across default (light/1280), dark (dark/1280), and narrow (light/500).
    theme::set_dark_mode(false);
    theme::set_window_width(1280.0);
    let v_default = app.view();
    let nodes = count_nodes(&v_default);
    let digest_default = fnv1a_hex(&format!("{:?}", v_default));

    theme::set_dark_mode(true);
    let digest_dark = fnv1a_hex(&format!("{:?}", app.view()));

    theme::set_dark_mode(false);
    theme::set_window_width(500.0);
    let digest_narrow = fnv1a_hex(&format!("{:?}", app.view()));

    // Restore default mode for timed microbenchmark.
    theme::set_window_width(1280.0);
    for _ in 0..warmup {
        black_box(app.view());
    }
    let mut samples_us = Vec::with_capacity(iters);
    for _ in 0..iters {
        let t0 = Instant::now();
        let v = black_box(app.view());
        let us = t0.elapsed().as_nanos() as f64 / 1000.0;
        drop(v);
        samples_us.push(us);
    }
    samples_us.sort_by(|a, b| a.total_cmp(b));
    let p50 = samples_us[samples_us.len() / 2];
    let p90 = samples_us[(samples_us.len() * 9) / 10];
    let mean = samples_us.iter().sum::<f64>() / samples_us.len() as f64;
    let out = serde_json::json!({
        "iters": iters,
        "nodes": nodes,
        "digest_default": digest_default,
        "digest_dark": digest_dark,
        "digest_narrow": digest_narrow,
        "p50_us": p50,
        "p90_us": p90,
        "mean_us": mean,
    });
    println!("{}", out);
}
'''


def build_bench_bin(app_id: str, source: Path, backend: str, opt: bool, out_root: Path, reuse: bool = False) -> Path:
    tag = "opt" if opt else "base"
    out_dir = out_root / f"{app_id}_{backend}_{tag}"
    dest = out_dir / "bench_bin"
    if reuse and dest.is_file():
        return dest
    if out_dir.exists():
        shutil.rmtree(out_dir)

    env = os.environ.copy()
    env["AUTO_UI_LINUX_X11"] = "1"
    env["AACE_STORE_VIEW_OPT"] = "1" if opt else "0"

    cmd = [
        sys.executable, str(UI / "scripts/aace_app.py"),
        "--source", str(source),
        "--backend", backend,
        "--out", str(out_dir),
        "--frontend", str(FRONTEND),
        "--sdk", str(SDK),
        "--target", str(TARGET),
        "--jobs", "4",
        "--stage-only",
    ]
    if backend == "aav":
        cmd.extend(["--vm-src", str(VM_SRC)])
    subprocess.run(cmd, check=True, env=env, capture_output=True, text=True)

    stage = json.loads((out_dir / "stage.json").read_text(encoding="utf-8"))
    main_rs = out_dir / "project/src/main.rs"
    orig_main = main_rs.read_text(encoding="utf-8")
    # Preserve any sidecar `mod <name>;` declarations appended by aace_app_window.py
    sidecars = [
        line for line in orig_main.splitlines()
        if line.startswith("mod ") and line.endswith(";") and line not in ("mod app;", "mod palette;")
    ]
    main_rs.write_text(BENCH_MAIN_RS + "\n" + "\n".join(sidecars) + "\n", encoding="utf-8")

    subprocess.run([
        "nice", "-n", "5", "cargo", "build", "--offline", "--release", "--jobs", "4",
        "--manifest-path", stage["manifest_path"],
        "--target-dir", str(TARGET),
    ], check=True, cwd=UI, env=env, capture_output=True, text=True)

    exe = TARGET / "release" / stage["bin_name"]
    dest = out_dir / "bench_bin"
    shutil.copy2(exe, dest)
    return dest


def run_pinned(exe: Path, iters: int, style_cache: bool) -> dict:
    env = os.environ.copy()
    env["AUTO_STYLE_CACHE"] = "1" if style_cache else "0"
    res = subprocess.run(
        ["taskset", "-c", "0", str(exe), str(iters)],
        check=True, capture_output=True, text=True, env=env, timeout=120,
    )
    return json.loads(res.stdout.strip().splitlines()[-1])


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--rounds", type=int, default=3)
    ap.add_argument("--reuse", action="store_true")
    ap.add_argument("--out-json", type=Path, default=ART / "bench/view_opt_ab.json")
    args = ap.parse_args()

    out_root = ART / "bench/view_ab_builds"
    out_root.mkdir(parents=True, exist_ok=True)

    cases = [
        ("auto-calendar", Path("/home/zpm/autostack/auto-calendar"), ["aav", "aac", "aa2r"], 200),
        ("auto-jade", Path("/home/zpm/autostack/auto-jade"), ["aav", "aac", "aa2r"], 200),
        ("auto-os-shell", Path("/home/zpm/autostack/.wt/live-preview/auto-os/shell/shell.at"), ["aac", "aa2r"], 500),
    ]

    schedule = [
        ("A_base_nocache", "B_base_cached", "C_opt_cached"),
        ("C_opt_cached", "B_base_cached", "A_base_nocache"),
        ("B_base_cached", "C_opt_cached", "A_base_nocache"),
    ]

    results = []
    for app_id, src, backends, iters in cases:
        for backend in backends:
            print(f"[build] {app_id} ({backend}) baseline + optimized...", flush=True)
            base_bin = build_bench_bin(app_id, src, backend, opt=False, out_root=out_root, reuse=args.reuse)
            opt_bin = build_bench_bin(app_id, src, backend, opt=True, out_root=out_root, reuse=args.reuse)

            bins_cfg = {
                "A_base_nocache": (base_bin, False),
                "B_base_cached": (base_bin, True),
                "C_opt_cached": (opt_bin, True),
            }
            per_regime = {k: [] for k in bins_cfg}
            for r in range(args.rounds):
                order = schedule[r % len(schedule)]
                for k in order:
                    exe, sc = bins_cfg[k]
                    per_regime[k].append(run_pinned(exe, iters, sc))

            # Verify strict View structural parity across A, B, and C for default/dark/narrow modes.
            ref = per_regime["A_base_nocache"][0]
            for k, runs in per_regime.items():
                for run in runs:
                    for field in ("nodes", "digest_default", "digest_dark", "digest_narrow"):
                        if run[field] != ref[field]:
                            raise AssertionError(
                                f"PARITY MISMATCH {app_id}/{backend} {k} {field}: {run[field]} != {ref[field]}"
                            )

            agg = {}
            for k, runs in per_regime.items():
                agg[k] = {
                    "p50_us_median": round(statistics.median(x["p50_us"] for x in runs), 2),
                    "p90_us_median": round(statistics.median(x["p90_us"] for x in runs), 2),
                    "mean_us_median": round(statistics.median(x["mean_us"] for x in runs), 2),
                    "rounds": runs,
                }
            a_p50 = agg["A_base_nocache"]["p50_us_median"]
            b_p50 = agg["B_base_cached"]["p50_us_median"]
            c_p50 = agg["C_opt_cached"]["p50_us_median"]
            speedup_total = round(a_p50 / c_p50, 2) if c_p50 > 0 else 0.0
            speedup_codegen = round(b_p50 / c_p50, 2) if c_p50 > 0 else 0.0
            delta_codegen_pct = round((c_p50 - b_p50) * 100.0 / b_p50, 1) if b_p50 > 0 else 0.0
            delta_total_pct = round((c_p50 - a_p50) * 100.0 / a_p50, 1) if a_p50 > 0 else 0.0

            row = {
                "app": app_id,
                "backend": backend,
                "iters": iters,
                "nodes": ref["nodes"],
                "parity_verified": True,
                "digests": {
                    "default": ref["digest_default"],
                    "dark": ref["digest_dark"],
                    "narrow": ref["digest_narrow"],
                },
                "regimes": agg,
                "speedup_total_A_to_C": speedup_total,
                "delta_total_pct": delta_total_pct,
                "speedup_codegen_B_to_C": speedup_codegen,
                "delta_codegen_pct": delta_codegen_pct,
            }
            results.append(row)
            print(
                f"[VIEW-AB] {app_id:13s} {backend:4s} (nodes={ref['nodes']:3d}): "
                f"A(nocache)={a_p50:7.1f}us -> B(+style_cache)={b_p50:7.1f}us -> C(+borrow/fold)={c_p50:7.1f}us | "
                f"total {speedup_total}x ({delta_total_pct:+.1f}%), codegen {speedup_codegen}x ({delta_codegen_pct:+.1f}%), parity=OK",
                flush=True,
            )

    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps({
        "pinned_core": 0,
        "rounds": args.rounds,
        "results": results,
    }, indent=2) + "\n", encoding="utf-8")
    print(f"\nSaved -> {args.out_json}", flush=True)


if __name__ == "__main__":
    main()
