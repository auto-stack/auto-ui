//! Standalone `a2lvgl` CLI: compiles an AutoUI `.at` widget into freestanding LVGL v9 `.h` + `.c`.
//!
//! Usage:
//!   a2lvgl <input.at> <out_dir> [--header <name.h>] [--source <name.c>]
//!          [--font-prefix <lv_font_cjk>] [--keyboard] [--anim]

use auto_ui_compiler::ui_gen::{transpile_lvgl_file_split_aura, LvglConfig};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!(
            "usage: a2lvgl <input.at> <out_dir> [--header <name.h>] [--source <name.c>] [--font-prefix <prefix>] [--keyboard] [--anim]"
        );
        std::process::exit(2);
    }
    let input = PathBuf::from(&args[0]);
    let out_dir = PathBuf::from(&args[1]);
    let mut header_override: Option<String> = None;
    let mut source_override: Option<String> = None;
    let mut font_prefix: Option<String> = None;
    let mut enable_keyboard = false;
    let mut enable_animations = false;

    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--header" if i + 1 < args.len() => {
                header_override = Some(args[i + 1].clone());
                i += 2;
            }
            "--source" if i + 1 < args.len() => {
                source_override = Some(args[i + 1].clone());
                i += 2;
            }
            "--font-prefix" if i + 1 < args.len() => {
                font_prefix = Some(args[i + 1].clone());
                i += 2;
            }
            "--keyboard" => {
                enable_keyboard = true;
                i += 1;
            }
            "--anim" => {
                enable_animations = true;
                i += 1;
            }
            other => {
                eprintln!("unknown argument: {}", other);
                std::process::exit(2);
            }
        }
    }

    let cfg = LvglConfig {
        header_include: header_override.clone(),
        font_prefix,
        enable_keyboard,
        enable_animations,
    };
    let out = transpile_lvgl_file_split_aura(&input, cfg).unwrap_or_else(|e| {
        eprintln!("a2lvgl compilation failed for {}: {}", input.display(), e);
        std::process::exit(1);
    });

    std::fs::create_dir_all(&out_dir).unwrap_or_else(|e| {
        eprintln!("failed to create {}: {}", out_dir.display(), e);
        std::process::exit(1);
    });

    let h_name = header_override.unwrap_or(out.header_name);
    let c_name = source_override.unwrap_or(out.source_name);
    let h_path = out_dir.join(&h_name);
    let c_path = out_dir.join(&c_name);

    std::fs::write(&h_path, &out.header).unwrap_or_else(|e| {
        eprintln!("failed to write {}: {}", h_path.display(), e);
        std::process::exit(1);
    });
    std::fs::write(&c_path, &out.source).unwrap_or_else(|e| {
        eprintln!("failed to write {}: {}", c_path.display(), e);
        std::process::exit(1);
    });

    println!(
        "a2lvgl emitted {} ({} B) and {} ({} B)",
        h_path.display(),
        out.header.len(),
        c_path.display(),
        out.source.len()
    );
}
