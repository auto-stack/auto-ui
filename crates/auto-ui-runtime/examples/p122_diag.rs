//! PLAN-122 T-01/T-02 诊断例程：028-launcher 双端首阻断的定位面。
//!
//! 用法：
//!   p122_diag.exe dump <app.at>            # 写出组件面 prep 产物（P122_PREP_OUT）
//!   p122_diag.exe probe <app.at>           # prep + 组件面装载，打印诊断串与偏移上下文
//!   p122_diag.exe arms <app.at>            # 逐 handler 臂 leave-one-out 装载扫描
//!
//! 只读源、不修改任何实现；是验收工具，不是产品入口。

use auto_ui_runtime::ui::ace_source_prep::prepare_component_source;
use auto_ui_runtime::ui::ace_node_desktop::NodeDesktopBridge;

fn project_root(path: &str) -> std::path::PathBuf {
    std::path::Path::new(path)
        .ancestors()
        .find(|p| p.join("pac.at").is_file())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::Path::new(path).parent().unwrap().to_path_buf())
}

fn prepare(path: &str) -> String {
    let src = std::fs::read_to_string(path).expect("read source");
    let root = project_root(path);
    match prepare_component_source(&root, &src) {
        Ok(p) => p.source,
        Err(e) => {
            println!("PREP: FAILED {e}");
            src
        }
    }
}

/// 诊断串里的 `@Span { start: N, end: M }` → 源上下文。
fn show_span(label: &str, err: &str, source: &str) {
    println!("{label}: {err}");
    let Some(pos) = err.find("start: ") else { return };
    let digits: String = err[pos + 7..].chars().take_while(|c| c.is_ascii_digit()).collect();
    let Ok(start) = digits.parse::<usize>() else { return };
    let end = err[pos..]
        .find("end: ")
        .and_then(|e| err[pos + e + 5..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<usize>().ok())
        .unwrap_or(start);
    let line = source[..start.min(source.len())].matches('\n').count() + 1;
    let from = source[..start.min(source.len())].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let to = source[end.min(source.len())..].find('\n').map(|i| end + i).unwrap_or(source.len());
    println!("  @ line {line} bytes {start}..{end}");
    println!("  | {}", &source[from..to]);
}

fn load_probe(prepared: &str, path: &str) -> Result<(), String> {
    auto_ui_runtime::ui::ace_node_desktop::ensure_ui980_provider().map_err(|e| format!("provider: {e}"))?;
    NodeDesktopBridge::load(prepared, path, 1).map(|_| ()).map_err(|e| format!("{e:?}"))
}

/// 源文件里以 8 空格缩进开头的单行块（`.Arm … -> {` 或 `var …`）的字节范围：
/// 从该行起到配平的 `}` / 行尾。
fn indented_blocks(source: &str, prefix: &str) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    let bytes = source.as_bytes();
    let mut i = 0usize;
    while let Some(off) = source[i..].find(prefix) {
        let start = i + off;
        if start > 0 && bytes[start - 1] != b'\n' {
            i = start + prefix.len();
            continue;
        }
        let line_end = start + source[start..].find('\n').unwrap_or(source.len());
        let line = &source[start..line_end];
        let header: String = line.chars().take_while(|c| *c != '{').collect();
        let end = if line.ends_with('{') {
            let mut depth = 0i32;
            let mut j = start;
            while j < bytes.len() {
                match bytes[j] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            source[j..].find('\n').map(|n| j + n + 1).unwrap_or(source.len())
        } else {
            line_end + 1
        };
        out.push((header.trim().to_string(), start, end));
        i = end;
    }
    out
}

fn short(err: &str) -> String {
    let mut text = err.replace('\n', " ");
    if text.len() > 260 {
        text.truncate(260);
    }
    text
}

fn load_face(face: &str, path: &str, src: &str) -> Result<(), String> {
    match face {
        "package" => {
            let units = vec![ace_core::source::packages::PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "app".into(),
                source: src.to_string(),
                provider: None,
            }];
            NodeDesktopBridge::load_package(units, "app::app", 1).map(|_| ()).map_err(|e| e)
        }
        // 包面 + 组件面 prep：生产入口 `--source` 在回落组件面之前实际先走的判据。
        "pkgprep" => {
            let root = project_root(path);
            let prepared = prepare_component_source(&root, src)
                .map(|p| p.source)
                .unwrap_or_else(|_| src.to_string());
            let units = vec![ace_core::source::packages::PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "app".into(),
                source: prepared,
                provider: None,
            }];
            NodeDesktopBridge::load_package(units, "app::app", 1).map(|_| ()).map_err(|e| e)
        }
        _ => load_probe(&prepare(path), path),
    }
}

fn ablate(face: &str, path: &str, src: &str, prefix: &str, label: &str) {
    let blocks = indented_blocks(src, prefix);
    println!("{label}: {}", blocks.len());
    let base = load_face(face, path, src).err().unwrap_or_else(|| "OK".to_string());
    println!("  BASELINE {base}");
    for (head, s, e) in &blocks {
        let mut variant = String::with_capacity(src.len());
        variant.push_str(&src[..*s]);
        if head.contains("->") {
            variant.push_str(&format!("{head} }}\n"));
        }
        variant.push_str(&src[*e..]);
        let result = load_face(face, path, &variant);
        let text = match &result {
            Ok(()) => "OK".to_string(),
            Err(err) => short(err),
        };
        // 只打印改变了判定的摘除（相同诊断 = 该块不是当前首阻断）。
        if result.is_ok() || !text.contains(&base[..base.len().min(60)]) {
            println!("  drop [{head}] -> {text}");
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "probe".to_string());
    let path = args.next().expect("usage: p122_diag <dump|probe|arms|fields> <app.at>");
    let raw = std::fs::read_to_string(&path).expect("read source");
    let face = std::env::var("P122_FACE").unwrap_or_else(|_| "component".to_string());
    if mode == "dump" {
        let out = std::env::var("P122_PREP_OUT").unwrap_or_else(|_| "prepared.at".to_string());
        let prepared = prepare(&path);
        std::fs::write(&out, &prepared).expect("write prepared");
        println!("PREP: len={} orig={} -> {out}", prepared.len(), raw.len());
        return;
    }
    if mode == "probe" {
        match load_face(&face, &path, &raw) {
            Ok(()) => println!("LOAD[{face}]: OK"),
            Err(e) => show_span(&format!("LOAD[{face}]: FAIL"), &e, &prepare(&path)),
        }
        return;
    }
    println!("FACE: {face}");
    if mode == "arms" {
        ablate(&face, &path, &raw, "        .", "ARMS");
    } else if mode == "fields" {
        ablate(&face, &path, &raw, "        var ", "FIELDS");
    }
}
