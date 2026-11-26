//! PLAN-120 T-01 诊断探针：041-editor_store 在包面 prep 后的文本与声明诊断。
//!
//! 用法：p120_diag.exe <editor_store.at> <输出 prep 后源码的路径>
//!
//! 走 `--project` 同一条链：`prepare_package_source` → `prepare_store_units`，
//! 再对结果调用 `project_age_package_unit`，打印每条诊断的源位置与片段。

use ace_core::source::cst::FrontBudget;
use ace_core::source::packages::{
    project_age_package_unit, PackageModuleInput, PACKAGES_CAPABILITY,
};
use std::path::Path;

fn safe_slice(src: &str, start: usize, end: usize) -> String {
    let mut s = start.min(src.len());
    while s > 0 && !src.is_char_boundary(s) {
        s -= 1;
    }
    let mut e = end.min(src.len());
    while e < src.len() && !src.is_char_boundary(e) {
        e += 1;
    }
    let line = src[..s].matches('\n').count() + 1;
    format!("L{line}: {}", src.get(s..e).unwrap_or("").replace('\n', "⏎"))
}

/// `--closure <app.at>`：与 `--project` 同形装配前端单元后整包编译，列出全部诊断。
fn closure(app_at: &Path) {
    let front = app_at.parent().unwrap_or(Path::new("."));
    let root = app_at.ancestors().find(|path| path.join("pac.at").is_file());
    let mut units = Vec::new();
    let mut push = |id: &str, path: &Path, units: &mut Vec<PackageModuleInput>| {
        let raw = std::fs::read_to_string(path).expect("read unit");
        let source = root
            .map(|root| auto_ui_runtime::ui::ace_source_prep::prepare_package_source(&root, &raw))
            .unwrap_or(raw);
        units.push(PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source,
            provider: None,
        });
    };
    push("app", app_at, &mut units);
    let mut siblings: Vec<_> = std::fs::read_dir(front)
        .expect("read front dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path != app_at
                && path.extension().is_some_and(|ext| ext == "at")
                && path.file_name().is_none_or(|name| name != "pac.at")
        })
        .collect();
    siblings.sort();
    for path in siblings {
        if let Some(id) = path.file_stem().and_then(|name| name.to_str()) {
            push(id, &path, &mut units);
        }
    }
    let units = auto_ui_runtime::ui::ace_source_prep::prepare_store_units(units);
    let caps = [PACKAGES_CAPABILITY.to_string()];
    let scenario = ace_av::age_component::ComponentScenario { instances: 1, ops: Vec::new() };
    match ace_core::source::age_package::compile_age_package_with_scenario(
        &units,
        "app::app",
        ace_av::age_component::LegacyWidgetAlias::Accept,
        &caps,
        &scenario,
    ) {
        Ok(_) => println!("closure compiled"),
        Err(diagnostics) => {
            println!("closure: {} diagnostics", diagnostics.len());
            for d in diagnostics.iter().take(60) {
                let owner = units
                    .iter()
                    .find(|unit| d.span.start <= unit.source.len())
                    .map(|unit| unit.id.as_str())
                    .unwrap_or("?");
                let unit = &units.iter().find(|u| u.id == owner).unwrap().source;
                let at = d.span.start.min(unit.len());
                println!(
                    "- {} [{}] {} | {}",
                    owner,
                    d.code,
                    d.message,
                    safe_slice(unit, at.saturating_sub(30), (d.span.end.min(unit.len()) + 20).max(at + 1))
                );
            }
        }
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();    if args.first().map(String::as_str) == Some("--closure") {
        let Some(app_at) = args.get(1).cloned() else {
            eprintln!("usage: p120_diag.exe --closure <app.at>");
            std::process::exit(2);
        };
        closure(Path::new(&app_at));
        return;
    }
    let (Some(path), Some(out)) = (args.first().cloned(), args.get(1).cloned()) else {
        eprintln!("usage: p120_diag.exe <editor_store.at> <out>");
        std::process::exit(2);
    };
    let path = Path::new(&path);
    let raw = std::fs::read_to_string(path).expect("read store");
    let root = path.ancestors().find(|p| p.join("pac.at").is_file());
    let prepared = auto_ui_runtime::ui::ace_source_prep::prepare_package_source(
        root.unwrap_or(Path::new(".")),
        &raw,
    );
    let units = vec![PackageModuleInput {
        package: "app".into(),
        version: "1.0.0".into(),
        id: "editor_store".into(),
        source: prepared,
        provider: None,
    }];
    let units = auto_ui_runtime::ui::ace_source_prep::prepare_store_units(units);
    let unit = &units[0];
    std::fs::write(&out, &unit.source).expect("write prepared");
    println!("prepared bytes={} written to {out}", unit.source.len());
    match project_age_package_unit(
        &unit.source,
        "app",
        &units,
        &[PACKAGES_CAPABILITY.to_string()],
        FrontBudget::WORK_OWNED_64MIB,
    ) {
        Ok(syntax) => println!("package projection ok: {} components", syntax.age_components.len()),
        Err(diagnostics) => {
            println!("package projection: {} diagnostics", diagnostics.len());
            for d in diagnostics.iter().take(8) {
                println!(
                    "- [{}] {} @ {}..{} | {}",
                    d.code,
                    d.message,
                    d.span.start,
                    d.span.end,
                    safe_slice(&unit.source, d.span.start.saturating_sub(40), d.span.end + 20)
                );
            }
        }
    }
}
