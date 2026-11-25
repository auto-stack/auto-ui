//! PLAN-110 T-06：把原样 017-chat 的单元合成为 A2Vue 站点并冷构建。
//!
//! 入口与 PLAN-116 的播放器驱动同构（`generate_sfcs_with_lane_product_stores`
//! + 逐单元组件面 prep + store composable），差异只在语料与站点内容。
//!
//! 用法：`p110_a2vue_prepare <new-artifact-directory> [<vue-node-modules-dir>]`
//! 第二参数默认取 116 站点在主线检出里的 `node_modules`（只作依赖供给，不写回）。
use auto_ui_runtime::ui::ace_source_prep::prepare_component_source;
use auto_ui_runtime::ui::ace_vue_script::generate_sfcs_with_lane_product_stores;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP: &str = "017-chat";
const UNITS: &[&str] = &[
    "src/front/app.at",
    "src/front/chat_store.at",
    "src/front/chat_sidebar.at",
    "src/front/message_thread.at",
    "src/front/composer.at",
    "src/front/types.at",
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let output = args
        .next()
        .map(PathBuf::from)
        .ok_or("usage: p110_a2vue_prepare <new-artifact-directory> [<vue-node-modules-dir>]")?;
    let node_modules = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from("D:/autostack/auto-ui/examples/ui/030-video-player/gen/front/vue/node_modules")
        });
    std::fs::create_dir(&output)?;

    let root = repo_root().join("examples/ui").join(APP);
    let mut joined = String::new();
    for rel in UNITS {
        let src = std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{APP}/{rel}: {e}"))?;
        let prepped = prepare_component_source(&root, &src).map(|p| p.source).unwrap_or(src);
        joined.push_str(&prepped);
        joined.push('\n');
    }
    let merged = dedupe_store_blocks(&joined);

    let started = std::time::Instant::now();
    let app_at = root.join("src/front/app.at");
    let (multi, stores) = match generate_sfcs_with_lane_product_stores(
        &merged,
        &app_at.to_string_lossy(),
        "@/a2x_rt.mjs",
        "@/a2x_rt.mjs",
    ) {
        Ok(v) => v,
        Err(error) => {
            println!("GEN FAILED: {error}");
            return Err(error.into());
        }
    };
    let generated = started.elapsed();
    for widget in &multi.widgets {
        println!(
            "WIDGET {} sfc={} bytes bodies={} absent={:?} carried={:?}",
            widget.name,
            widget.sfc.len(),
            widget.bodies.len(),
            widget.absent,
            widget.carried
        );
    }
    for store in &stores {
        println!("STORE use{}.ts {} bytes", store.name, store.code.len());
    }

    let out = output.join(APP);
    std::fs::create_dir_all(out.join("components/ui/button"))?;
    std::fs::create_dir_all(out.join("stores"))?;
    std::fs::create_dir_all(out.join("lib"))?;
    std::fs::write(out.join("a2x_rt.mjs"), &multi.runtime_mjs)?;
    std::fs::write(
        out.join("lib/utils.ts"),
        "import { type ClassValue, clsx } from 'clsx'\nimport { twMerge } from 'tailwind-merge'\nexport function cn(...inputs: ClassValue[]) {\n  return twMerge(clsx(inputs))\n}\n",
    )?;
    let shadcn_root = repo_root().join("crates/auto-ui-tools/assets/shadcn-ui");
    for rel in ["button/Button.vue", "button/index.ts"] {
        std::fs::copy(shadcn_root.join(rel), out.join("components/ui").join(rel))?;
    }
    for store in &stores {
        std::fs::write(
            out.join("stores").join(format!("use{}.ts", store.name)),
            &store.code,
        )?;
    }
    // PLAN-041/057：SSE/timer 等 store 侧资源由 per-App 上下文持有并释放；
    // store composable 引用 `./__autoStoreContext`（产品车道由编译器落盘）。
    std::fs::write(
        out.join("stores/__autoStoreContext.ts"),
        auto_ui_compiler::ui_gen::api::AUTO_STORE_CONTEXT_TS,
    )?;
    for widget in &multi.widgets {
        let target = if widget.name == "App" {
            out.join("App.vue")
        } else {
            out.join("components").join(format!("{}.vue", widget.name))
        };
        std::fs::write(target, &widget.sfc)?;
    }
    std::fs::write(
        out.join("tailwind.config.cjs"),
        "module.exports = { content: ['./App.vue', './components/**/*.vue', './index.html'], theme: { extend: {} }, plugins: [] }\n",
    )?;
    std::fs::write(
        out.join("postcss.config.cjs"),
        "module.exports = { plugins: { tailwindcss: {}, autoprefixer: {} } }\n",
    )?;
    std::fs::write(
        out.join("index.css"),
        "@tailwind base;\n@tailwind components;\n@tailwind utilities;\n:root { --background: 0 0% 100%; --foreground: 240 10% 4%; --primary: 258 90% 66%; --secondary: 240 5% 96%; }\n",
    )?;
    std::fs::write(
        out.join("index.html"),
        "<!doctype html>\n<html lang=\"en\">\n  <head><meta charset=\"utf-8\" /><title>Chat</title></head>\n  <body><div id=\"app\"></div><script type=\"module\" src=\"/main.js\"></script></body>\n</html>\n",
    )?;
    std::fs::write(
        out.join("main.js"),
        "import './index.css'\nimport { createApp } from 'vue'\nimport App from './App.vue'\ncreateApp(App).mount('#app')\n",
    )?;
    std::fs::write(
        out.join("vite.config.js"),
        "import { defineConfig } from 'vite'\nimport vue from '@vitejs/plugin-vue'\nimport { fileURLToPath, URL } from 'node:url'\nexport default defineConfig({ plugins: [vue()], resolve: { alias: { '@': fileURLToPath(new URL('./', import.meta.url)), vue: 'vue/dist/vue.esm-bundler.js' } } })\n",
    )?;
    let nm = out.join("node_modules");
    if !nm.exists() {
        mklink_junction(&nm, &node_modules)?;
    }
    let build = Command::new(std::env::var("A2TS_NODE").unwrap_or_else(|_| "node".into()))
        .args(["node_modules/vite/bin/vite.js", "build"])
        .current_dir(&out)
        .output()
        .map_err(|e| format!("vite spawn: {e}"))?;
    if !build.status.success() {
        println!(
            "VITE FAILED\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&build.stdout),
            String::from_utf8_lossy(&build.stderr)
        );
        return Err("vite build failed".into());
    }
    println!(
        "PREPARED {APP} generation={generated:.3?} vite={:.3?} total={:.3?} site={}",
        started.elapsed() - generated,
        started.elapsed(),
        out.display()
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
