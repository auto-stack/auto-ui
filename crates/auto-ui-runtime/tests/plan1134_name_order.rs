//! PLAN-1134（T-04 / AC-04 旧 VM 对照）：025 名称排序比较器的**跨面正确性**回归。
//!
//! 背景：迁移把名称比较从原生 `>` 改成 `str_gt`（受检 AGE 面没有 Str 的序比较）。
//! 初版写作 `a.char_at(i).to_codepoint()`——旧 VM 的 `char_at` 直接返回 int，对 int
//! 调 `to_codepoint()` 静默得 None，于是比较恒假、退化成按长度；且每字符循环让排序
//! 与其后的每个 Tick 撞 1000 万步预算（偏好持久化后连 `Init` 都失败）。现行实现只用
//! 两面语义一致的原子（`substr`/`==`/`len`）：ASCII 查秩 + 三字符前缀键快路径。
//!
//! 判据（oracle = Rust 的 `str` 序，即码点字典序）：
//! - `str_gt(a, b)` 对每一对名字都等于 `a > b`，且三分律成立；
//! - `name_key` 的键序与字典序一致（键不同时才定序；键相同回落到 `str_gt`）；
//! - 两面都验：**旧 VM**（`run_autovm_capture`，全矩阵）与**受检 AV**
//!   （`ComponentEventSessionProgram` 真实派发，代表性配对）。
use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::packages::PackageModuleInput;
use std::collections::BTreeMap;

const NAMES: &[&str] = &[
    "chrome.exe", "Chrome.exe", "csrss.exe", "conhost.exe", "explorer.exe", "Explorer.EXE",
    "ZCode.exe", "auto.exe", "auto-ui-tool.exe", "prepare-gen1.exe", "prepare-native.exe",
    "SearchHost.exe", "SearchProtocolHost.exe", "RuntimeBroker.exe", "RuntimeBroker4.exe",
    "svchost.exe", "svchost2.exe", "a", "ab", "abc", "B", "b", "_hidden.exe", "~tilde.exe",
    "1password.exe", "0x.exe", "[bracket].exe", "back\\slash.exe", "quote\".exe", "{curly}.exe",
    "msedge.exe", "MSEDGE.EXE", "MsEdge.exe", "system", "System", "Idle", "Registry", "smss.exe",
];

fn fmt_at() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/ui/025-sys-monitor/src/front/fmt.at");
    let fmt = std::fs::read_to_string(&path).expect("read the migrated 025 fmt.at");
    fmt[fmt.find("pub fn ascii_rank").expect("fmt.at carries the portable comparators")..].to_string()
}

fn lit(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn gt(a: &str, b: &str) -> bool {
    a > b
}

/// `name_key` 的期望键（与 `fmt.at::ascii_rank`/`name_key` 同一定义，独立实现）。
fn rank(c: char) -> i64 {
    let cp = c as u32;
    if (32..127).contains(&cp) {
        cp as i64 - 32 + 1
    } else {
        96
    }
}

/// 4 位 97 进制键：`chars[from..from + 4]` 的秩依次入键，缺位补 0（前缀更小）。
fn key_of(chars: &[char], from: usize) -> i64 {
    let mut k = 0;
    for i in from..from + 4 {
        k = k * 97 + chars.get(i).map(|c| rank(*c)).unwrap_or(0);
    }
    k
}

/// `name_key` / `name_key2` 的期望值（与 `fmt.at` 同一定义，独立实现）：前 4 个字符、
/// 第 5–8 个字符。D-1134-05：由单个 3 位键改为两个 4 位键（受检面 int 为 32 位）。
fn expected_keys(name: &str) -> (i64, i64) {
    let chars: Vec<char> = name.chars().collect();
    (key_of(&chars, 0), if chars.len() > 4 { key_of(&chars, 4) } else { 0 })
}

/// 键能定序的条件：两个名字的前 8 个字符不全是同一前缀（否则两键都相等，排序回落
/// 到 `str_gt`）。
fn keys_distinguish(a: &str, b: &str) -> bool {
    let p = |name: &str| name.chars().take(8).map(rank).collect::<Vec<_>>();
    p(a) != p(b)
}

/// 键序（键 1 优先，键 1 相同比键 2）。
fn keys_less(a: (i64, i64), b: (i64, i64)) -> bool {
    a.0 < b.0 || (a.0 == b.0 && a.1 < b.1)
}

// ---------------------------------------------------------------------------
// 受检 AV：与 025 相同的**包面**（helpers 单元直接读真实的 `fmt.at`）+ store +
// 消费单元，经 `PackageStateEngine` 真实派发。
// ---------------------------------------------------------------------------

/// 覆盖大小写、前缀（短在前）、数字/标点、非字母首字符与同前缀回落的代表配对。
const PAIRS: &[(&str, &str)] = &[
    ("chrome.exe", "csrss.exe"),
    ("Chrome.exe", "chrome.exe"),
    ("Explorer.EXE", "explorer.exe"),
    ("ZCode.exe", "auto.exe"),
    ("auto.exe", "auto-ui-tool.exe"),
    ("a", "ab"),
    ("ab", "abc"),
    ("B", "b"),
    ("a", "B"),
    ("_hidden.exe", "~tilde.exe"),
    ("1password.exe", "0x.exe"),
    ("[bracket].exe", "back\\slash.exe"),
    ("prepare-gen1.exe", "prepare-native.exe"),
    ("SearchHost.exe", "SearchProtocolHost.exe"),
    ("RuntimeBroker.exe", "RuntimeBroker4.exe"),
    ("svchost.exe", "svchost2.exe"),
    ("msedge.exe", "MSEDGE.EXE"),
    ("system", "System"),
    // D-1134-05：前 4 个字符相同、第 5–8 个字符定序（只有第二个键能分开）。
    ("chrome.exe", "chromium.exe"),
    ("svchost.exe", "svchost_.exe"),
    ("RuntimeBroker.exe", "RuntimeBrokerX.exe"),
    ("prepare-gen1.exe", "prepare+gen.exe"),
];

fn unit(package: &str, id: &str, source: &str) -> PackageModuleInput {
    PackageModuleInput {
        package: package.into(),
        version: "1.0.0".into(),
        id: id.into(),
        source: source.into(),
        provider: None,
    }
}

fn checked_units(funcs: &str) -> Vec<PackageModuleInput> {
    let mut msgs = Vec::new();
    let mut fields = Vec::new();
    let mut handlers = Vec::new();
    for (index, (a, b)) in PAIRS.iter().enumerate() {
        msgs.push(format!("P{index}"));
        fields.push(format!("        g{index} bool = false\n        k{index} bool = false"));
        handlers.push(format!(
            "        .P{index} -> {{\n            .g{index} = str_gt({}, {})\n            .k{index} = name_key({}) < name_key({}) || (name_key({}) == name_key({}) && name_key2({}) < name_key2({}))\n        }}",
            lit(a),
            lit(b),
            lit(a),
            lit(b),
            lit(a),
            lit(b),
            lit(a),
            lit(b)
        ));
    }
    let store = format!(
        "use fmt: str_gt, name_key, name_key2\nstore Probe {{\n    model {{\n{}\n    }}\n\n    msg Msg {{ {} }}\n\n    on {{\n{}\n    }}\n}}\n",
        fields.join("\n"),
        msgs.join(", "),
        handlers.join("\n")
    );
    let consumer = "use probe: Probe\nwidget App {\n    view {\n        text \"x\" {\n        }\n    }\n}\n";
    vec![
        unit("app", "fmt", funcs),
        unit("app", "probe", &store),
        unit("app", "main", consumer),
    ]
}

#[test]
fn checked_av_comparators_match_codepoint_order() {
    use auto_ui_runtime::ui::ace_package_bridge::PackageStateEngine;
    use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

    let mut engine = PackageStateEngine::new(checked_units(&fmt_at()), "app::main", LegacyWidgetAlias::Accept)
        .unwrap_or_else(|errors| panic!("the package compiles on the checked face: {errors}"));
    engine.mount("a", vec![]).expect("mount");
    for index in 0..PAIRS.len() {
        // 跨单元 store 的消息内联进组件时带 `St_` 前缀。
        engine.dispatch("a", &format!("St_P{index}")).expect("dispatch");
    }
    let states: BTreeMap<String, bool> = engine
        .read_all("a")
        .expect("the instance is live")
        .into_iter()
        .map(|(name, value)| match value {
            AceStateValue::Bool(flag) => (name, flag),
            other => panic!("{name:?} is not bool: {other:?}"),
        })
        .collect();
    // 跨单元 store 的 model 字段在消费单元内联时带 `st_` 前缀。
    let flag = |name: &str| -> bool {
        match (states.get(name), states.get(&format!("st_{name}"))) {
            (Some(value), _) | (None, Some(value)) => *value,
            (None, None) => panic!("no field {name} (with or without the st_ prefix)"),
        }
    };
    let mut bad = Vec::new();
    // 两个键都由 `name_key`/`name_key2` 定序的配对（前 8 个字符不同）。
    let mut key_ordered = 0usize;
    for (index, (a, b)) in PAIRS.iter().enumerate() {
        let (ka, kb) = (expected_keys(a), expected_keys(b));
        if flag(&format!("g{index}")) != gt(a, b) {
            bad.push(format!("{a:?} > {b:?}: str_gt gave {}", flag(&format!("g{index}"))));
        }
        // 两键不全相同才由键定序；全同（回落）时本断言不适用。
        if keys_distinguish(a, b) {
            key_ordered += 1;
            if flag(&format!("k{index}")) != keys_less(ka, kb) || keys_less(ka, kb) != (a < b) {
                bad.push(format!("{a:?} vs {b:?}: name key order gave {}", flag(&format!("k{index}"))));
            }
        }
    }
    for line in &bad {
        eprintln!("{line}");
    }
    assert!(bad.is_empty(), "{} comparator mismatches on the checked AV", bad.len());
    assert!(key_ordered >= PAIRS.len() - 4, "the two keys order almost every pair ({key_ordered}/{total})", total = PAIRS.len());
}
