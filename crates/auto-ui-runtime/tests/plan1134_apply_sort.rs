//! PLAN-1134（D-1134-05）：025 `ApplySort` 选择循环的排序正确性。
//!
//! `sys_store.at` 的前 120 项选择排序被重写成"只对下标与预抽取的基本类型键排序"
//! （受检 AGE 面上原先每次刷新 5–6 s）。本文件把**真实的循环文本**从 `sys_store.at`
//! 抽出来，放进一个最小的合成 store，用一份超过上限、含大量同名/同值的 130 条数据，
//! 对 6 列 × 升/降序逐一与 Rust 实现的基准（严格比较、同值取先出现者）比较输出顺序。
//!
//! 需要按序跑（`--test-threads=1`）。
#![cfg(all(windows, feature = "ace-bridge"))]

use std::path::PathBuf;

use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::packages::PackageModuleInput;

const FRONT: &str = "../../examples/ui/025-sys-monitor/src/front";

/// 抽取 `sys_store.at` 里的选择循环（从列判定到写回 `procsView`）。
fn apply_sort_block() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FRONT).join("sys_store.at");
    let source = std::fs::read_to_string(&path).expect("read the migrated 025 sys_store.at");
    let a = source
        .find("var byName = .sortColumn")
        .expect("sys_store.at carries the index/key selection sort");
    let b = source
       [a..]
        .find(".procsView = out")
        .expect("the selection writes procsView");
    let full = source[a..a + b + ".procsView = out".len()].to_string();
    full
}

fn fmt_helpers() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FRONT).join("fmt.at");
    let source = std::fs::read_to_string(&path).expect("read fmt.at");
    source[source.find("pub fn ascii_rank").expect("fmt.at carries the portable comparators")..].to_string()
}

/// 合成数据：130 条（超过 120 上限），名字大量重复/共享前缀，各列的值大量相同。
fn dataset() -> Vec<(i64, String, f64, i64, f64, f64)> {
    let prefixes = ["svchost", "chrome", "edge", "a", "RuntimeBroker", "z", "svchost.exe", "chrome.e"];
    (0..130)
        .map(|i| {
            let name = format!("{}{}.exe", prefixes[i % prefixes.len()], i % 7);
            let pid = ((i as i64) * 37) % 23;
            let cpu = ((i * 5) % 13) as f64 / 4.0;
            let mem = ((i as i64) * 11) % 17;
            let disk = ((i * 3) % 9) as f64 / 8.0;
            let net = ((i * 7) % 6) as f64 / 2.0;
            (pid, name, cpu, mem, disk, net)
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Column {
    Cpu,
    Mem,
    Pid,
    Disk,
    Net,
    Name,
}

const COLUMNS: &[(&str, Column)] = &[
    ("cpu", Column::Cpu),
    ("mem", Column::Mem),
    ("pid", Column::Pid),
    ("disk", Column::Disk),
    ("net", Column::Net),
    ("name", Column::Name),
];

/// 基准：与循环相同的语义——每轮在剩余项（保持原顺序）里取**第一个**严格更优者。
fn oracle(
    rows: &[(i64, String, f64, i64, f64, f64)],
    column: Column,
    desc: bool,
) -> Vec<usize> {
    let n = rows.len().min(120);
    let mut remaining: Vec<usize> = (0..rows.len()).collect();
    let mut out = Vec::new();
    let better = |a: f64, b: f64| if desc { a > b } else { a < b };
    for _ in 0..n {
        let mut best = 0;
        for i in 1..remaining.len() {
            let (x, y) = (&rows[remaining[i]], &rows[remaining[best]]);
            let take = match column {
                Column::Cpu => better(x.2, y.2),
                Column::Mem => better(x.3 as f64, y.3 as f64),
                Column::Pid => better(x.0 as f64, y.0 as f64),
                Column::Disk => better(x.4, y.4),
                Column::Net => better(x.5, y.5),
                // 名称：全部 ASCII → 码点字典序（`str_gt` 的保证范围）。
                Column::Name => better(
                    if x.1 == y.1 { 0.0 } else if x.1.as_str() > y.1.as_str() { 1.0 } else { -1.0 },
                    0.0,
                ),
            };
            if take {
                best = i;
            }
        }
        out.push(remaining[best]);
        remaining.remove(best);
    }
    out
}

fn unit(package: &str, id: &str, source: &str) -> PackageModuleInput {
    PackageModuleInput {
        package: package.into(),
        version: "1.0.0".into(),
        id: id.into(),
        source: source.into(),
        provider: None,
    }
}

#[test]
fn selection_sort_matches_the_reference_for_every_column_and_direction() {
    use auto_ui_runtime::ui::ace_package_bridge::PackageStateEngine;
    use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

    let rows = dataset();
    // 与 025 的 `Refresh` 同形：先填局部列表，再整体赋给模型字段。
    let mut seed = String::from("        .Seed -> {\n            var filled []ProcInfo = []\n");
    for (pid, name, cpu, mem, disk, net) in &rows {
        seed.push_str(&format!(
            "            filled.push(ProcInfo {{ pid: {pid}, name: \"{name}\", nameKey: name_key(\"{name}\"), nameKey2: name_key2(\"{name}\"), cpu: {cpu:.3}, mem_mb: {mem}, disk_kbs: {disk:.3}, net_kbs: {net:.3} }})\n"
        ));
    }
    seed.push_str("            .procs = filled\n        }\n");
    let mut msgs = Vec::new();
    let mut handlers = Vec::new();
    // F-8（复审）：持久化偏好可能是任意列名——未知列不排序、按原顺序取前 120。
    msgs.push("Bogus".to_string());
    handlers.push(format!(
        "        .Bogus -> {{
            .sortColumn = \"bogus\"
            .sortDir = \"desc\"
{}
            var acc = \"\"
            for p in .procsView {{ acc = acc + f\"${{p.pid}}:${{p.name}}|\" }}
            .summary = acc
        }}",
        apply_sort_block()
    ));
    for (index, (column, _)) in COLUMNS.iter().enumerate() {
        for (dir_index, dir) in ["asc", "desc"].iter().enumerate() {
            let tag = format!("C{index}{dir_index}");
            msgs.push(tag.clone());
            handlers.push(format!(
                "        .{tag} -> {{\n            .sortColumn = \"{column}\"\n            .sortDir = \"{dir}\"\n{}\n            var acc = \"\"\n            for p in .procsView {{ acc = acc + f\"${{p.pid}}:${{p.name}}|\" }}\n            .summary = acc\n        }}",
                apply_sort_block()
            ));
        }
    }
    let types = "pub type ProcInfo {\n    pid int\n    name str\n    nameKey int\n    nameKey2 int\n    cpu float\n    mem_mb int\n    disk_kbs float\n    net_kbs float\n}\n";
    let store = format!(
        "use fmt: str_gt, name_key, name_key2\nuse types: ProcInfo\n\
store SortProbe {{\n    model {{\n        var procs []ProcInfo = []\n        var procsView []ProcInfo = []\n        var sortColumn str = \"cpu\"\n        var sortDir str = \"desc\"\n        var summary str = \"\"\n    }}\n\n    msg Msg {{ Seed, {} }}\n\n    on {{\n{}\n{}\n    }}\n}}\n",
        msgs.join(", "),
        seed,
        handlers.join("\n")
    );
    let consumer = "use sort_probe: SortProbe\nwidget App {\n    view {\n        text \"x\" {\n        }\n    }\n}\n";
    let units = vec![
        unit("app", "fmt", &fmt_helpers()),
        unit("app", "types", types),
        unit("app", "sort_probe", &store),
        unit("app", "main", consumer),
    ];
    let mut engine = PackageStateEngine::new(units, "app::main", LegacyWidgetAlias::Accept)
        .unwrap_or_else(|errors| panic!("the probe package compiles: {errors}"));
    engine.mount("a", vec![]).expect("mount");
    engine.dispatch("a", "St_Seed").expect("seed");

    let mut bad = Vec::new();
    let mut cases = 0;
    for (index, (column, kind)) in COLUMNS.iter().enumerate() {
        for (dir_index, dir) in ["asc", "desc"].iter().enumerate() {
            let tag = format!("St_C{index}{dir_index}");
            let started = std::time::Instant::now();
            engine.dispatch("a", &tag).unwrap_or_else(|error| panic!("{column} {dir}: {error}"));
            let took = started.elapsed();
            let states: std::collections::BTreeMap<String, String> = engine
                .read_all("a")
                .expect("the instance is live")
                .into_iter()
                .filter_map(|(name, value)| match value {
                    AceStateValue::Str(text) => Some((name, text)),
                    _ => None,
                })
                .collect();
            let summary = states
                .get("st_summary")
                .or_else(|| states.get("summary"))
                .unwrap_or_else(|| panic!("no summary field: {states:?}"));
            let got: Vec<String> = summary.split('|').filter(|s| !s.is_empty()).map(str::to_owned).collect();
            let expected: Vec<String> = oracle(&rows, *kind, *dir == "desc")
                .iter()
                .map(|&i| format!("{}:{}", rows[i].0, rows[i].1))
                .collect();
            cases += 1;
            if got != expected {
                let first = got.iter().zip(&expected).position(|(g, e)| g != e);
                let at = first.unwrap_or(0);
                bad.push(format!(
                    "{column} {dir}: order differs (len {} vs {}, first at {at:?}: got {:?} expected {:?}; took {took:?})",
                    got.len(),
                    expected.len(),
                    got.get(at),
                    expected.get(at)
                ));
            }
        }
    }
    // 未知列：与改动前的退化行为一致——按原顺序取前 120 行。
    engine.dispatch("a", "St_Bogus").expect("unknown column dispatch");
    let states: std::collections::BTreeMap<String, String> = engine
        .read_all("a")
        .expect("the instance is live")
        .into_iter()
        .filter_map(|(name, value)| match value {
            AceStateValue::Str(text) => Some((name, text)),
            _ => None,
        })
        .collect();
    let summary = states
        .get("st_summary")
        .or_else(|| states.get("summary"))
        .unwrap_or_else(|| panic!("no summary field: {states:?}"));
    let got: Vec<String> = summary.split('|').filter(|s| !s.is_empty()).map(str::to_owned).collect();
    let expected: Vec<String> = rows
        .iter()
        .take(120)
        .map(|(pid, name, ..)| format!("{pid}:{name}"))
        .collect();
    assert_eq!(got, expected, "an unknown column keeps the incoming order (no key list is read)");

    for line in &bad {
        eprintln!("{line}");
    }
    assert!(bad.is_empty(), "{} sort mismatches", bad.len());
    assert_eq!(cases, 12, "6 columns x 2 directions");
}
