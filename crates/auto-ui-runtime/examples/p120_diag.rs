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

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(path), Some(out)) = (args.next(), args.next()) else {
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
