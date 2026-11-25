//! PLAN-110 T-01/T-02 诊断例程：017-chat 的 store 片断在 prep 内联门
//! （`project_component_stores` + `project_component_candidates`）的逐构造归因。
//!
//! 用法：p110_diag.exe store <store-file.at> <StoreType>
//!         整块 / model+msg / model 分区，各打印受理判定与诊断（code + span + snippet）。
//!       p110_diag.exe face <app.at>
//!         组件面 prep 产物整源的 `project_component_candidates` 诊断（逐条带行号与
//!         snippet），并转储 prep 产物（P110_DUMP_PREP=1）。
//! 只读源、不改任何实现；是验收工具，不是产品入口。

use ace_core::atom_text::Diagnostic;
use ace_core::source::age_component::{project_component_candidates, project_component_stores};

const PROBE_WIDGET: &str = "\nwidget __StoreProbe {\n    model { var __n int = 0 }\n    view { text \"x\" {} }\n}\n";

fn slice(src: &str, start: usize, end: usize) -> String {
    let mut s = start.min(src.len());
    while s > 0 && !src.is_char_boundary(s) {
        s -= 1;
    }
    let mut e = end.min(src.len());
    while e > s && !src.is_char_boundary(e) {
        e -= 1;
    }
    src[s..e].chars().take(110).collect()
}

fn probe(label: &str, store_src: &str) -> bool {
    let text = format!("{store_src}{PROBE_WIDGET}");
    let stores_ok = project_component_stores(&text).map(|s| !s.is_empty()).unwrap_or(false);
    match project_component_candidates(&text) {
        Ok(_) => {
            println!("PROBE[{label}]: ok={stores_ok}");
            stores_ok
        }
        Err(ds) => {
            println!("PROBE[{label}]: ok=false ({} diagnostics)", ds.len());
            for d in &ds {
                println!("  - [{}] {} @ {}..{}: {:?}", d.code, d.message, d.span.start, d.span.end, slice(&text, d.span.start, d.span.end));
            }
            false
        }
    }
}

/// 以 4 空格缩进起的顶层块（`kw {`）的内部文本。
fn section_inner(block: &str, kw: &str) -> String {
    let key = format!("\n    {kw} {{");
    let Some(at) = block.find(&key) else { return String::new() };
    let open = at + key.len() - 1;
    let bytes = block.as_bytes();
    let (mut depth, mut in_str, mut i) = (0i32, false, open);
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return block[open + 1..i].to_string();
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    String::new()
}

/// `on { … }` 内部逐 `.Msg(..) -> { … }` 臂（含臂头），按花括号配平切分。
fn arms(on_inner: &str) -> Vec<(String, String)> {
    let bytes = on_inner.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if !on_inner.is_char_boundary(i) || bytes[i] != b'.' || on_inner[..i].trim_end().ends_with('\n') == false {
            i += 1;
            continue;
        }
        let Some(rel) = on_inner[i..].find('{') else { break };
        let open = i + rel;
        let (mut depth, mut in_str, mut j) = (0i32, false, open);
        while j < bytes.len() {
            let b = bytes[j];
            if in_str {
                if b == b'\\' {
                    j += 2;
                    continue;
                }
                if b == b'"' {
                    in_str = false;
                }
            } else {
                match b {
                    b'"' => in_str = true,
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            j += 1;
        }
        if j >= bytes.len() {
            break;
        }
        let arm = on_inner[i..=j].to_string();
        let head = arm.split("->").next().unwrap_or("").trim().to_string();
        out.push((head, arm));
        i = j + 1;
    }
    out
}

fn face(path: &str) {
    let src = std::fs::read_to_string(path).expect("read source");
    let root = std::path::Path::new(path)
        .ancestors()
        .find(|p| p.join("pac.at").is_file())
        .map(|p| p.to_path_buf())
        .expect("project root (pac.at)");
    let prepared = auto_ui_runtime::ui::ace_source_prep::prepare_component_source(&root, &src)
        .map(|p| p.source)
        .unwrap_or_else(|_| src.clone());
    println!("PREP: prepared_len={} (src_len={})", prepared.len(), src.len());
    if std::env::var("P110_DUMP_PREP").ok().as_deref() == Some("1") {
        println!("=== PREPARED SOURCE ===\n{prepared}\n=== END ===");
    }
    match project_component_candidates(&prepared) {
        Ok(_) => println!("FACE: ok"),
        Err(ds) => {
            println!("FACE: {} diagnostics", ds.len());
            for d in &ds {
                let line = prepared[..d.span.start.min(prepared.len())].matches('\n').count() + 1;
                println!(
                    "  - [{}] {} @ line {line} ({}..{}): {:?}",
                    d.code, d.message, d.span.start, d.span.end,
                    slice(&prepared, d.span.start, d.span.end)
                );
            }
        }
    }
}

/// 宿主首门：`NodeDesktopBridge::load_source` 先过 `package_candidates`（AGE 包面）；
/// 这里对 prep 产物跑同一判据，逐条打印诊断（行号 + snippet）。
fn pkg(path: &str) {
    let src = std::fs::read_to_string(path).expect("read source");
    let root = std::path::Path::new(path)
        .ancestors()
        .find(|p| p.join("pac.at").is_file())
        .map(|p| p.to_path_buf())
        .expect("project root (pac.at)");
    let prepared = auto_ui_runtime::ui::ace_source_prep::prepare_component_source(&root, &src)
        .map(|p| p.source)
        .unwrap_or_else(|_| src.clone());
    let normalized = prepared.clone();
    let scenario = ace_core::source::age_component::ComponentScenario { instances: 0, ops: Vec::new() };
    match ace_core::source::packages::parse_package_source_age(
        &normalized,
        &[ace_core::source::packages::PACKAGES_CAPABILITY.to_string()],
        ace_core::source::cst::FrontBudget::WORK_OWNED_64MIB,
        &scenario,
        0,
    ) {
        Ok(syntax) => println!("PKG: ok ({} nodes)", syntax.age_components.len()),
        Err(ds) => {
            println!("PKG: {} diagnostics", ds.len());
            for d in &ds {
                let line = normalized[..d.span.start.min(normalized.len())].matches(char::from(10)).count() + 1;
                println!(
                    "  - [{}] {} @ line {line} ({}..{}): {:?}",
                    d.code, d.message, d.span.start, d.span.end,
                    slice(&normalized, d.span.start, d.span.end)
                );
            }
        }
    }
}

/// 包面按单元判定：`p110_diag pkgunit <file.at> [...]`。纯 store 单元先过
/// `prepare_store_units`（与 `load_package` 同一归一），其余单元原样；逐单元跑
/// `parse_package_source_age`，定位是哪个单元的哪个构造让包面回退。
fn prepared_units(paths: &[String]) -> Vec<ace_core::source::packages::PackageModuleInput> {
    let units: Vec<ace_core::source::packages::PackageModuleInput> = paths
        .iter()
        .map(|path| {
            let src = std::fs::read_to_string(path).expect("read unit");
            let id = std::path::Path::new(path)
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("unit")
                .to_string();
            ace_core::source::packages::PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id,
                source: src,
                provider: None,
            }
        })
        .collect();
    auto_ui_runtime::ui::ace_source_prep::prepare_store_units(units)
}

fn pkgunit(paths: &[String]) {
    // 全部单元一起过 `prepare_store_units`（store 提示、类型注入、包面源形归一都
    // 要看整包），再逐单元跑 `parse_package_source_age` 定位回退的单元。
    let units = prepared_units(paths);
    let scenario = ace_core::source::age_component::ComponentScenario { instances: 0, ops: Vec::new() };
    for unit in &units {
        if std::env::var("P110_DUMP").ok().as_deref() == Some("1") {
            println!("===== [{}] =====
{}
===== end [{}] =====", unit.id, unit.source, unit.id);
        }
        match ace_core::source::packages::parse_package_source_age(
            &unit.source,
            &[ace_core::source::packages::PACKAGES_CAPABILITY.to_string()],
            ace_core::source::cst::FrontBudget::WORK_OWNED_64MIB,
            &scenario,
            0,
        ) {
            Ok(syntax) => println!("[{}] ok ({} nodes)", unit.id, syntax.age_components.len()),
            Err(ds) => {
                println!("[{}] {} diagnostics", unit.id, ds.len());
                for d in &ds {
                    let line = unit.source[..d.span.start.min(unit.source.len())].matches(char::from(10)).count() + 1;
                    println!(
                        "  - [{}] {} @ line {line} ({}..{}): {:?}",
                        d.code, d.message, d.span.start, d.span.end,
                        slice(&unit.source, d.span.start, d.span.end)
                    );
                }
            }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_default();
    if mode == "prep" {
        // `p110_diag prep <in.at> <out.at>`：写出组件面 prep 产物（探针用）。
        let path = args.next().expect("prep <in> <out>");
        let out = args.next().expect("prep <in> <out>");
        let src = std::fs::read_to_string(&path).expect("read source");
        let root = std::path::Path::new(&path)
            .ancestors()
            .find(|p| p.join("pac.at").is_file())
            .map(|p| p.to_path_buf())
            .expect("project root (pac.at)");
        let prepare = auto_ui_runtime::ui::ace_source_prep::prepare_component_source;
        let prepared = if std::env::var("P110_PKGPREP").is_ok() {
            auto_ui_runtime::ui::ace_source_prep::prepare_package_source(&root, &src)
        } else {
            prepare(&root, &src)
                .map(|p| p.source)
                .map_err(|e| eprintln!("PREP ERR: {e}"))
                .unwrap_or(src)
        };
        eprintln!(
            "PREP deps={:?} inlined-styles={:?}",
            auto_ui_runtime::ui::ace_source_prep::pac_dep_roots(&root),
            auto_ui_runtime::ui::ace_source_prep::prepare_component_source(
                &root,
                &std::fs::read_to_string(&path).expect("read source"),
            )
                .map(|p| p.inlined.iter().map(|s| s.name.clone()).collect::<Vec<_>>())
        );
        std::fs::write(&out, prepared).expect("write prepared");
        return;
    }
    if mode == "pkgunit" {
        pkgunit(&args.collect::<Vec<String>>());
        return;
    }
    if mode == "bind" {
        let paths = args.collect::<Vec<String>>();
        let units = prepared_units(&paths);
        match auto_ui_runtime::ui::ace_node_desktop::NodeDesktopBridge::load_package(units, "app::app", 1) {
            Ok(_) => println!("BIND: ok"),
            Err(error) => println!("BIND: {error}"),
        }
        return;
    }
    if mode == "pkg" {
        pkg(&args.next().expect("pkg <app.at>"));
        return;
    }
    if mode == "face" {
        face(&args.next().expect("face <app.at>"));
        return;
    }
    let ty = args.next().expect("store <file> <StoreType>");
    let path = args.next().expect("usage: p110_diag <store-file.at> <StoreType>");
    let src = std::fs::read_to_string(&path).expect("read store source");
    let needle = format!("store {ty}");
    let start = src.find(&needle).expect("store block");
    let open = src[start..].find('{').expect("store brace") + start;
    let bytes = src.as_bytes();
    let (mut depth, mut end) = (0i32, open);
    for (i, b) in bytes.iter().enumerate().skip(open) {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
    }
    let block = &src[start..=end];

    probe("whole", block);
    let model = section_inner(block, "model");
    let msgs = section_inner(block, "msg");
    let on = section_inner(block, "on");
    probe("model+msg", &format!("store __P {{\n    model {{{model}}}\n    msg {{{msgs}}}\n    on {{ .Init -> {{ }} }}\n}}"));
    probe("model", &format!("store __P {{\n    model {{{model}}}\n    msg {{ Init }}\n    on {{ .Init -> {{ }} }}\n}}"));
    for (head, arm) in arms(&on) {
        probe(
            &format!("arm {head}"),
            &format!("store __P {{\n    model {{{model}}}\n    msg {{{msgs}}}\n    on {{\n        {arm}\n    }}\n}}"),
        );
    }
}
