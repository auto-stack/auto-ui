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
/// 加 `PLAN116_UNIT_PREP=1` 则先过包面 prep（与产品多单元构建同一入口），用于
/// 区分"原始源缺能力"与"prep 后仍缺能力"。
#[test]
fn plan116_t02_parse_one_unit() {
    use ace_core::source::age_component::ComponentScenario;
    use ace_core::source::cst::FrontBudget;
    use ace_core::source::packages::{parse_package_source_age, PACKAGES_CAPABILITY};

    let Ok(path) = std::env::var("PLAN116_UNIT_FILE") else {
        return;
    };
    let src = std::fs::read_to_string(&path).expect("read unit");
    let src = if std::env::var("PLAN116_UNIT_PREP").is_ok() {
        let root = auto_ui_runtime::ui::ace_source_prep::project_root_of(Path::new(&path));
        auto_ui_runtime::ui::ace_source_prep::prepare_package_source(&root, &src)
    } else {
        src
    };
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

/// PLAN-116（R-13 诊断 ②）：各单元先过**包面 prep**（`prepare_package_source`），
/// 再编译闭包——即"依赖样式落成本地 `style` 声明 + 空白化导入行"，不内联
/// store/helper。与 `plan116_t01_package_diag_probe`（原始源）对照：后者会得到
/// 产品里不存在的 `unknown module stylekit.styles`。
#[test]
fn plan116_t01_package_closure_prepped() {
    use ace_core::source::age_component::ComponentScenario;
    use ace_core::source::age_package::compile_age_package_with_scenario;
    use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
    use auto_ui_runtime::ui::ace_state_bridge::AceAlias;

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui");
    let mut failed = Vec::new();
    for (app, files) in [
        ("020-music-player", vec!["app", "controls", "nav_sidebar", "player_store", "queue_drawer", "stage", "tracklist", "viewport"]),
        ("030-video-player", vec!["app", "controls", "player_store", "playlist", "viewport"]),
    ] {
        let app_root = base.join(app);
        let mut units = Vec::new();
        for id in &files {
            let p = app_root.join("src/front").join(format!("{id}.at"));
            let src = std::fs::read_to_string(&p).unwrap();
            let src = auto_ui_runtime::ui::ace_source_prep::prepare_package_source(&app_root, &src);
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
            &ComponentScenario { instances: 1, ops: Vec::new() },
        );
        match res {
            Ok(c) => println!("PKG_PREPPED_CLOSURE {app}: OK components={}", c.description.components.len()),
            Err(ds) => {
                for d in ds.iter().take(8) {
                    // 模块限定诊断形如 `app::<unit>:<line>:<col>: …`；按 unit 取
                    // prep 后源的那一行，直接说明诊断落在哪条作者语句上。
                    let site = units.iter().find_map(|u| {
                        let rest = d.message.strip_prefix(&format!("app::{}:", u.id))?;
                        let line = rest.splitn(3, ':').next()?.parse::<usize>().ok()?;
                        let text = u.source.lines().nth(line - 1).map(str::trim).unwrap_or("");
                        Some(format!(" | {}:{line} `{text}`", u.id))
                    });
                    println!("PKG_PREPPED_CLOSURE {app}: ERR {}: {}{}", d.code, d.message, site.unwrap_or_default());
                }
                failed.push((app, ds));
            }
        }
    }
    // 两个原样包的闭包都必须编译（2026-11-25 起：020 自 R-21、030 自 R-23）。
    assert!(failed.is_empty(), "the as-is package closures must compile: {failed:#?}");
}