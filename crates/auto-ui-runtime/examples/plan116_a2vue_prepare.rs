//! Generate and cold-build both PLAN-116 player fixtures before running Chrome.
//!
//! Pass a fresh output directory under the plan artifacts directory.
#[path = "../tests/support/plan116_a2vue_prepared.rs"]
mod prepared;

use auto_ui_runtime::ui::ace_source_prep::prepare_component_source;
use auto_ui_runtime::ui::ace_vue_script::generate_sfcs_with_lane_product_stores;
use prepared::{repo_root, BrowserFixture, MUSIC, VIDEO};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

fn node_modules_dir() -> &'static str {
    "D:/autostack/auto-ui/examples/ui/030-video-player/gen/front/vue/node_modules"
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("usage: plan116_a2vue_prepare <new-artifact-directory>")?;
    std::fs::create_dir(&output)?;

    let audio = MUSIC.media(&output);
    write_wav(&audio.join("01-alpha-tone.wav"), 440.0, 3.0);
    write_wav(&audio.join("02-beta-tone.wav"), 660.0, 3.0);
    write_wav(&audio.join("03-short-chime.wav"), 523.25, 0.4);
    write_wav(&audio.join("nested/04-nested-tone.wav"), 587.33, 3.0);

    let video = VIDEO.media(&output);
    std::fs::create_dir_all(video.join("nested"))?;
    std::fs::copy(
        r"E:\Video\caelestia.mp4",
        video.join("nested/caelestia.mp4"),
    )?;
    std::fs::write(video.join("z-broken.mp4"), b"NOT_A_VALID_MP4")?;

    prepare(
        &output,
        MUSIC,
        &[
            "src/front/app.at",
            "src/front/controls.at",
            "src/front/nav_sidebar.at",
            "src/front/queue_drawer.at",
            "src/front/stage.at",
            "src/front/tracklist.at",
            "src/front/viewport.at",
            "src/front/player_store.at",
        ],
        "Music Player",
        include_str!("../tests/support/plan116_020_browser.mjs"),
    )?;
    prepare(
        &output,
        VIDEO,
        &[
            "src/front/app.at",
            "src/front/controls.at",
            "src/front/playlist.at",
            "src/front/viewport.at",
            "src/front/player_store.at",
        ],
        "Video Player",
        include_str!("../tests/support/plan116_030_browser.mjs"),
    )?;
    Ok(())
}

fn prepare(
    output: &Path,
    fixture: BrowserFixture,
    units: &[&str],
    title: &str,
    verify: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let site = build_site(output, fixture.app, units, title)?;
    let generated = start.elapsed();
    run_vite_build(&site)?;
    let built = start.elapsed();
    std::fs::write(site.join("verify.mjs"), verify)?;
    std::fs::write(fixture.receipt_path(output), fixture.receipt(output)?)?;
    println!(
        "PREPARED {} generation={generated:.3?} vite={:.3?} total={:.3?}",
        fixture.app,
        built - generated,
        start.elapsed()
    );
    Ok(())
}

fn dedupe_store_blocks(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut drops: Vec<(usize, usize)> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut i = 0usize;
    while i + 6 < bytes.len() {
        if &bytes[i..i + 6] == b"store " && (i == 0 || bytes[i - 1] == b'\n') {
            let rest = &src[i + 6..];
            let name_end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let name = rest[..name_end].to_string();
            if let Some(rel) = rest[name_end..].find('{') {
                let open = i + 6 + name_end + rel;
                let mut depth = 0i32;
                let mut j = open;
                while j < bytes.len() {
                    match bytes[j] {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                if !seen.insert(name) {
                    drops.push((i, j));
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;
    for (a, b) in drops {
        out.push_str(&src[cursor..a]);
        cursor = b;
    }
    out.push_str(&src[cursor..]);
    out
}

fn mklink_junction(link: &Path, target: &Path) -> Result<(), String> {
    let link_s = link.to_string_lossy().replace('/', "\\");
    let target_s = target.to_string_lossy().replace('/', "\\");
    let output = Command::new("cmd")
        .args(["/c", "mklink", "/J", &link_s, &target_s])
        .output()
        .map_err(|e| format!("mklink spawn: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn build_site(prepared: &Path, app: &str, units: &[&str], title: &str) -> Result<PathBuf, String> {
    let root = repo_root().join("examples/ui").join(app);
    let mut joined = String::new();
    for rel in units {
        let src =
            std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{app}/{rel}: {e}"))?;
        let prepped = prepare_component_source(&root, &src)
            .map(|p| p.source)
            .unwrap_or(src);
        joined.push_str(&prepped);
        joined.push('\n');
    }
    let merged = dedupe_store_blocks(&joined);
    let (multi, stores) = generate_sfcs_with_lane_product_stores(
        &merged,
        "src/front/app.at",
        "@/a2x_rt.mjs",
        "@/a2x_rt.mjs",
    )
    .map_err(|e| format!("{app}: lane gen failed: {e}"))?;

    let out = prepared.join(app);
    std::fs::create_dir_all(out.join("components/ui/button")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(out.join("components/ui/progress")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(out.join("stores")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(out.join("lib")).map_err(|e| e.to_string())?;
    std::fs::write(out.join("a2x_rt.mjs"), &multi.runtime_mjs).map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("lib/utils.ts"),
        "import { type ClassValue, clsx } from 'clsx'\nimport { twMerge } from 'tailwind-merge'\nexport function cn(...inputs: ClassValue[]) {\n  return twMerge(clsx(inputs))\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let shadcn_root = repo_root().join("crates/auto-ui-tools/assets/shadcn-ui");
    for rel in [
        "button/Button.vue",
        "button/index.ts",
        "progress/Progress.vue",
        "progress/index.ts",
    ] {
        std::fs::copy(shadcn_root.join(rel), out.join("components/ui").join(rel))
            .map_err(|e| format!("copy shadcn {rel}: {e}"))?;
    }
    for s in &stores {
        std::fs::write(
            out.join("stores").join(format!("use{}.ts", s.name)),
            &s.code,
        )
        .map_err(|e| e.to_string())?;
    }
    for w in &multi.widgets {
        let target = if w.name == "App" {
            out.join("App.vue")
        } else {
            out.join("components").join(format!("{}.vue", w.name))
        };
        std::fs::write(target, &w.sfc).map_err(|e| e.to_string())?;
    }
    // External components (e.g. 030-video-player/src/front/file_picker.vue)
    let fp = root.join("src/front/file_picker.vue");
    if fp.is_file() {
        std::fs::copy(&fp, out.join("components/FilePicker.vue")).map_err(|e| e.to_string())?;
        let dst = out.join("ext/src/front/file_picker.vue");
        std::fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::copy(&fp, &dst).map_err(|e| e.to_string())?;
    }

    // Minimal Tailwind + base CSS so `hidden`, `w-full`, `h-2`, flex layouts and progress bars have real boxes.
    std::fs::write(
        out.join("tailwind.config.cjs"),
        "module.exports = { content: ['./App.vue', './components/**/*.vue', './index.html'], theme: { extend: {} }, plugins: [] }\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("postcss.config.cjs"),
        "module.exports = { plugins: { tailwindcss: {}, autoprefixer: {} } }\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("index.css"),
        "@tailwind base;\n@tailwind components;\n@tailwind utilities;\n:root { --background: 0 0% 100%; --foreground: 240 10% 4%; --primary: 258 90% 66%; --secondary: 240 5% 96%; }\n.dark { --background: 240 10% 4%; --foreground: 0 0% 98%; --primary: 255 92% 76%; --secondary: 240 6% 13%; }\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("index.html"),
        format!("<!doctype html>\n<html lang=\"en\">\n  <head><meta charset=\"utf-8\" /><title>{title}</title></head>\n  <body><div id=\"app\"></div><script type=\"module\" src=\"/main.js\"></script></body>\n</html>\n"),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("main.js"),
        "import './index.css'\nimport { createApp } from 'vue'\nimport App from './App.vue'\ncreateApp(App).mount('#app')\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("vite.config.js"),
        "import { defineConfig } from 'vite'\nimport vue from '@vitejs/plugin-vue'\nimport { fileURLToPath, URL } from 'node:url'\nexport default defineConfig({ plugins: [vue()], resolve: { alias: { '@': fileURLToPath(new URL('./', import.meta.url)), vue: 'vue/dist/vue.esm-bundler.js' } } })\n",
    )
    .map_err(|e| e.to_string())?;

    let nm = out.join("node_modules");
    if !nm.exists() {
        mklink_junction(&nm, Path::new(node_modules_dir()))?;
    }
    Ok(out)
}

fn run_vite_build(site_dir: &Path) -> Result<(), String> {
    let node = std::env::var("A2TS_NODE").unwrap_or_else(|_| "node".into());
    let build = Command::new(&node)
        .args(["node_modules/vite/bin/vite.js", "build"])
        .current_dir(site_dir)
        .output()
        .map_err(|e| format!("vite spawn: {e}"))?;
    if build.status.success() {
        Ok(())
    } else {
        Err(format!(
            "vite build failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&build.stdout),
            String::from_utf8_lossy(&build.stderr)
        ))
    }
}

fn write_wav(path: &Path, freq: f64, dur_s: f64) {
    let sr: u32 = 8000;
    let n = (sr as f64 * dur_s) as u32;
    let mut pcm = Vec::with_capacity((n * 2) as usize);
    for i in 0..n {
        let t = i as f64 / sr as f64;
        let sample = (12000.0 * (2.0 * std::f64::consts::PI * freq * t).sin()) as i16;
        pcm.extend_from_slice(&sample.to_le_bytes());
    }
    let data_len = pcm.len() as u32;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sr.to_le_bytes());
    wav.extend_from_slice(&(sr * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&pcm);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, wav).unwrap();
}
