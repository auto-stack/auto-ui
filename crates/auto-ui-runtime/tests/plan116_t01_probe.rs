//! PLAN-116 T-01 probe: A2Vue lane generation for 020-music-player and 030-video-player.

#![cfg(feature = "ace-bridge")]

use auto_ui_runtime::ui::ace_source_prep::prepare_component_source;
use auto_ui_runtime::ui::ace_vue_script::{
    generate_sfc_with_lane, generate_sfcs_with_lane_product_stores,
};
use std::path::Path;

fn probe_units(app: &str, units: &[&str]) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/ui")
        .join(app);
    for rel in units {
        let path = base.join(rel);
        let src = std::fs::read_to_string(&path).expect("read unit");
        let prepped = prepare_component_source(&base, &src)
            .map(|p| p.source)
            .unwrap_or_else(|e| {
                println!("  prep {app}/{rel} err: {e}");
                src.clone()
            });
        match generate_sfc_with_lane(&prepped, rel) {
            Ok((sfc, bodies, absent)) => {
                println!(
                    "LANE_UNIT {app}/{rel}: OK sfc_bytes={} bodies={} absent={absent:?}",
                    sfc.len(),
                    bodies.len()
                );
            }
            Err(e) => {
                println!("LANE_UNIT {app}/{rel}: FAIL {e}");
            }
        }
    }
}

fn probe_merged(app: &str, units: &[&str]) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/ui")
        .join(app);
    let mut joined = String::new();
    for rel in units {
        let src = std::fs::read_to_string(base.join(rel)).expect("read unit");
        let prepped = prepare_component_source(&base, &src)
            .map(|p| p.source)
            .unwrap_or(src);
        joined.push_str(&prepped);
        joined.push('\n');
    }
    match generate_sfcs_with_lane_product_stores(
        &joined,
        "src/front/app.at",
        "./a2x_rt.mjs",
        "./a2x_rt.mjs",
    ) {
        Ok((multi, stores)) => {
            println!(
                "LANE_MERGED {app}: OK widgets={} stores={}",
                multi.widgets.len(),
                stores.len()
            );
            for w in &multi.widgets {
                println!(
                    "  widget={} sfc_bytes={} bodies={} absent={:?} carried={:?}",
                    w.name,
                    w.sfc.len(),
                    w.bodies.len(),
                    w.absent,
                    w.carried
                );
            }
            for s in &stores {
                println!("  store={} ts_bytes={}", s.name, s.code.len());
            }
        }
        Err(e) => println!("LANE_MERGED {app}: FAIL {e}"),
    }
}

#[test]
fn plan116_t01_020_lane_probe() {
    probe_units(
        "020-music-player",
        &[
            "src/front/app.at",
            "src/front/controls.at",
            "src/front/nav_sidebar.at",
            "src/front/queue_drawer.at",
            "src/front/stage.at",
            "src/front/tracklist.at",
            "src/front/viewport.at",
        ],
    );
    probe_merged(
        "020-music-player",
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
    );
}

#[test]
fn plan116_t01_030_lane_probe() {
    probe_units(
        "030-video-player",
        &[
            "src/front/app.at",
            "src/front/controls.at",
            "src/front/playlist.at",
            "src/front/viewport.at",
        ],
    );
    probe_merged(
        "030-video-player",
        &[
            "src/front/app.at",
            "src/front/controls.at",
            "src/front/playlist.at",
            "src/front/viewport.at",
            "src/front/player_store.at",
        ],
    );
}

/// T-02 诊断入口：解析单个单元文件（`PLAN116_UNIT_FILE=<path>`），打印首条
/// 诊断或落位结果。用于把每个 B-03 残余缺口定位到具体单元与具体语法点。
#[test]
fn plan116_t02_parse_one_unit() {
    use ace_core::source::age_component::ComponentScenario;
    use ace_core::source::cst::FrontBudget;
    use ace_core::source::packages::{parse_package_source_age, PACKAGES_CAPABILITY};

    let Ok(path) = std::env::var("PLAN116_UNIT_FILE") else {
        return;
    };
    let src = std::fs::read_to_string(&path).expect("read unit");
    let res = parse_package_source_age(
        &src,
        &[PACKAGES_CAPABILITY.to_string()],
        FrontBudget::WORK_OWNED_64MIB,
        &ComponentScenario {
            instances: 0,
            ops: Vec::new(),
        },
        0,
    );
    match &res {
        Ok(syn) => println!(
            "ONE {path}: OK components={} imports={}",
            syn.age_components.len(),
            syn.imports.len()
        ),
        Err(ds) => {
            for d in ds.iter().take(5) {
                let line = src[..d.span.start.min(src.len())].matches('\n').count() + 1;
                let start = src.floor_char_boundary(d.span.start.min(src.len()));
                let snip: String = src[start..]
                    .chars()
                    .take(48)
                    .collect::<String>()
                    .replace('\n', "\\n");
                println!(
                    "ONE {path}: ERR {}: {} @line {line} ({}..{}) `{snip}`",
                    d.code, d.message, d.span.start, d.span.end
                );
            }
        }
    }
}

#[test]
fn plan116_t01_package_diag_probe() {
    use ace_core::source::age_component::ComponentScenario;
    use ace_core::source::age_package::compile_age_package_with_scenario;
    use ace_core::source::cst::FrontBudget;
    use ace_core::source::packages::{parse_package_source_age, PackageModuleInput, PACKAGES_CAPABILITY};
    use auto_ui_runtime::ui::ace_state_bridge::AceAlias;

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui");
    for (app, files) in [
        (
            "020-music-player",
            vec![
                "app",
                "controls",
                "nav_sidebar",
                "player_store",
                "queue_drawer",
                "stage",
                "tracklist",
                "viewport",
            ],
        ),
        (
            "030-video-player",
            vec!["app", "controls", "player_store", "playlist", "viewport"],
        ),
    ] {
        let mut units = Vec::new();
        for id in &files {
            let p = base.join(app).join("src/front").join(format!("{id}.at"));
            let src = std::fs::read_to_string(&p).unwrap();
            let res = parse_package_source_age(
                &src,
                &[PACKAGES_CAPABILITY.to_string()],
                FrontBudget::WORK_OWNED_64MIB,
                &ComponentScenario {
                    instances: 0,
                    ops: Vec::new(),
                },
                0,
            );
            match &res {
                Ok(syn) => println!(
                    "PKG_UNIT {app}/{id}: OK components={} imports={}",
                    syn.age_components.len(),
                    syn.imports.len()
                ),
                Err(ds) => {
                    let d = &ds[0];
                    let line = src[..d.span.start.min(src.len())].matches('\n').count() + 1;
                    let start = src.floor_char_boundary(d.span.start.min(src.len()));
                    let snip: String = src[start..].chars().take(40).collect::<String>().replace('\n', "\\n");
                    println!(
                        "PKG_UNIT {app}/{id}: ERR {}: {} @line {line} ({}..{}) `{snip}`",
                        d.code, d.message, d.span.start, d.span.end
                    );
                }
            }
            units.push(PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: (*id).into(),
                source: src,
                provider: None,
            });
        }
        let res = compile_age_package_with_scenario(
            &units,
            "app::app",
            AceAlias::Accept,
            &[PACKAGES_CAPABILITY.to_string()],
            &ComponentScenario {
                instances: 1,
                ops: Vec::new(),
            },
        );
        match res {
            Ok(c) => println!("PKG_CLOSURE {app}: OK components={}", c.description.components.len()),
            Err(ds) => {
                for d in &ds {
                    println!("PKG_CLOSURE {app}: ERR {}: {} @{}..{}", d.code, d.message, d.span.start, d.span.end);
                }
            }
        }
    }
}

/// PLAN-116（R-13 诊断）：把 `pac.at` 声明的依赖包也作为**包单元**加入。
///
/// 语料用 `use stylekit.styles: …` / `use themes.themes: …`，两者都是 pac
/// `dep`（016/020/030 同形）。`ace_source_prep` 会把它们**内联**成 style 常量，
/// 但那是 lane 形态（prep 还会把 store 内联进每个单元、把 `[]` 改写成
/// `List<Str>.new()`），**不能**用于包编译。包面需要的是 dep 的**模块单元**。
/// 实测（2026-11-24）：把 dep 的 `.at` 作为包单元加入后——
/// * `stylekit.styles` 通过（`use stylekit.styles: caption_text` 解析成功）；
/// * `themes.themes` **不行**：`themes.at` 用 `pub`，在 age-package 面被判
///   "`pub` is not part of this source profile"。
/// 即 pac 依赖在包面缺一条消费路径：要么给 style/theme 包补包面模块形态，
/// 要么加一个"包面 prep"（只内联 style/theme 导入、**不**内联 store）。
#[test]
fn plan116_t01_package_closure_with_pac_deps() {
    use ace_core::source::age_component::ComponentScenario;
    use ace_core::source::age_package::compile_age_package_with_scenario;
    use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
    use auto_ui_runtime::ui::ace_state_bridge::AceAlias;

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui");
    for (app, files) in [
        ("020-music-player", vec!["app", "controls", "nav_sidebar", "player_store", "queue_drawer", "stage", "tracklist", "viewport"]),
        ("030-video-player", vec!["app", "controls", "player_store", "playlist", "viewport"]),
    ] {
        let app_root = base.join(app);
        let mut units = Vec::new();
        for id in &files {
            let p = app_root.join("src/front").join(format!("{id}.at"));
            let src = std::fs::read_to_string(&p).unwrap();
            units.push(PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: (*id).into(),
                source: src,
                provider: None,
            });
        }
        for (dep, root) in auto_ui_runtime::ui::ace_source_prep::pac_dep_roots(&app_root) {
            let mut candidates: Vec<std::path::PathBuf> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&root) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().is_some_and(|x| x == "at") { candidates.push(p); }
                }
            }
            if let Ok(rd) = std::fs::read_dir(root.join("src/front")) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().is_some_and(|x| x == "at") { candidates.push(p); }
                }
            }
            for p in candidates {
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
                // `pac.at`/`package.at` 是包声明元数据，不是模块源（ace_route 同约定）。
                if matches!(stem, "pac" | "package") { continue; }
                let Ok(src) = std::fs::read_to_string(&p) else { continue };
                println!("PKG_DEP {app}: {dep}.{stem}");
                units.push(PackageModuleInput {
                    package: dep.clone(),
                    version: "0.1.0".into(),
                    id: stem.to_string(),
                    source: src,
                    provider: None,
                });
            }
        }
        let res = compile_age_package_with_scenario(
            &units,
            "app::app",
            AceAlias::Accept,
            &[PACKAGES_CAPABILITY.to_string()],
            &ComponentScenario { instances: 1, ops: Vec::new() },
        );
        match res {
            Ok(c) => println!("PKG_DEPS_CLOSURE {app}: OK components={}", c.description.components.len()),
            Err(ds) => {
                for d in ds.iter().take(3) {
                    println!("PKG_DEPS_CLOSURE {app}: ERR {}: {}", d.code, d.message);
                }
            }
        }
    }
}
