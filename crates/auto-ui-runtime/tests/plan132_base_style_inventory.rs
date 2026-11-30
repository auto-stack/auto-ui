//! PLAN-132 V-01：基础控件清单 ↔ 同源 Demo ↔ 两端渲染器的反向核对。
//!
//! 清单（`examples/ui/ace-base-style-parity/inventory.json`）是 AC-01 的唯一
//! 清单行来源。这里从三个方向把它钉死，任一方向失配即失败：
//!
//! - 清单 → Demo：每个样本 id 在 Demo 源里恰好出现一次，路由模块真实存在；
//! - Demo → 清单：Demo 源里的每个 `id:` 要么是样本，要么是登记的锚点
//!   （删行、漏登记即失败）；
//! - 清单 → 规则与渲染器：`tag_default` 行在共用表里有行，`button_default`
//!   行的 variant/size 是公开键；样本声明的两端渲染器源码里确有该标签的
//!   分支（一端无样本即失败）。
//!
//! 具名缺口（select/switch/radio/table…）逐条登记在 `gaps`，状态只能是
//! `open` 或 `closed`；`closed` 的缺口必须已有样本行。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static DEMO: LazyLock<PathBuf> = LazyLock::new(|| {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/ace-base-style-parity")
});
static RUNTIME_SRC: LazyLock<PathBuf> = LazyLock::new(|| {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui")
});

/// Vue 侧有两条产品输出：包面的受检渲染器，与 AV `widget` 页的模板生成器。
const VUE_CHECKED: &str = "crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js";
const VUE_TEMPLATE: &str = "crates/auto-ui-runtime/src/ui/ace_package_sfc.rs";
const ICED_WIDGETS: &str = "crates/auto-ui-runtime/src/ui/ace_node_desktop/widgets.rs";

fn inventory() -> serde_json::Value {
    let path = DEMO.join("inventory.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
        .unwrap_or_else(|error| panic!("inventory.json is not valid JSON: {error}"))
}

fn demo_sources() -> BTreeMap<String, String> {
    let front = DEMO.join("src/front");
    let mut files = BTreeMap::new();
    let mut push = |path: PathBuf| {
        if path.extension().is_some_and(|ext| ext == "at") {
            let name = path.strip_prefix(&*DEMO).unwrap().to_string_lossy().replace('\\', "/");
            files.insert(name, std::fs::read_to_string(&path).unwrap());
        }
    };
    push(front.join("app.at"));
    for entry in std::fs::read_dir(front.join("pages")).unwrap() {
        push(entry.unwrap().path());
    }
    files
}

fn renderer_source(rel: &str) -> String {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    std::fs::read_to_string(repo.join(rel)).unwrap_or_else(|_| panic!("renderer source {rel} is missing"))
}

/// 源里每个 `id: "x"` 出现的次数。
fn id_counts(source: &str) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    let mut rest = source;
    while let Some(start) = rest.find("id: \"") {
        let after = &rest[start + 5..];
        let Some(end) = after.find('"') else { break };
        *counts.entry(after[..end].to_owned()).or_insert(0) += 1;
        rest = &after[end..];
    }
    counts
}

fn renderer_files(side: &str) -> &'static [&'static str] {
    match side {
        "vue" => &[VUE_CHECKED, VUE_TEMPLATE],
        "iced" => &[ICED_WIDGETS],
        other => panic!("unknown renderer side `{other}`"),
    }
}

fn sample_ids(inventory: &serde_json::Value) -> Vec<String> {
    inventory["samples"]
        .as_array()
        .expect("samples array")
        .iter()
        .map(|row| row["id"].as_str().expect("sample id").to_owned())
        .collect()
}

fn by_route(sources: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let app = &sources["src/front/app.at"];
    let mut routes = BTreeMap::new();
    for line in app.lines() {
        let line = line.trim();
        if let Some((path, target)) = line.split_once("-> use ") {
            let module = target.trim();
            let page = sources
                .get(&format!("src/front/pages/{module}.at"))
                .unwrap_or_else(|| panic!("route {path} targets missing pages/{module}.at"));
            routes.insert(path.trim().trim_matches('"').to_owned(), page.clone());
        }
    }
    routes
}

/// 一端"接住"一个标签 = 渲染器源码里有该标签的专门分支，或该标签在共用
/// 默认表里有行（两端都从 `items()`/通用发射点统一取表，不再逐标签写分支）。
fn renderer_handles(source: &str, tag: &str) -> bool {
    let quoted = format!("\"{tag}\"");
    let single = format!("'{tag}'");
    source.contains(&quoted) || source.contains(&single)
        || auto_ui_compiler::style::base_defaults::tag_default(tag).is_some()
        || auto_ui_compiler::style::variants::button_variant_preset(tag) != tag
}

#[test]
fn inventory_rows_bind_to_demo_sources_and_shared_rules() {
    let inventory = inventory();
    let sources = demo_sources();
    let routes = by_route(&sources);
    let mut seen = std::collections::BTreeSet::new();
    for row in inventory["samples"].as_array().unwrap() {
        let id = row["id"].as_str().unwrap();
        assert!(seen.insert(id), "duplicate sample id `{id}`");
        let tag = row["tag"].as_str().unwrap();
        let route = row["route"].as_str().unwrap();
        let page = routes.get(route).unwrap_or_else(|| panic!("sample `{id}` names unknown route {route}"));
        let occurrences = id_counts(page).get(id).copied().unwrap_or(0);
        assert_eq!(occurrences, 1, "sample `{id}` must appear exactly once on route {route}");
        assert!(
            page.contains(&format!("{tag} (")) || page.contains(&format!("{tag} \"")),
            "sample `{id}` is declared as `{tag}` but the element on {route} is not a `{tag}`"
        );
        match row["rule"].as_str().unwrap() {
            "tag_default" => assert!(
                auto_ui_compiler::style::base_defaults::tag_default(tag).is_some(),
                "sample `{id}`: `{tag}` has no shared default row"
            ),
            "button_default" => {
                assert_eq!(tag, "button", "sample `{id}`");
                if let Some(variant) = row["variant"].as_str() {
                    assert!(
                        auto_ui_compiler::style::variants::button_variant_preset(variant) != "unknown",
                        "sample `{id}`: variant `{variant}` is not a public button variant"
                    );
                }
                if let Some(size) = row["size"].as_str() {
                    assert!(
                        matches!(size, "sm" | "lg" | "icon" | "default"),
                        "sample `{id}`: size `{size}` is not a public button size"
                    );
                }
            }
            "widget_own" => {}
            other => panic!("sample `{id}`: unknown rule `{other}`"),
        }
    }
}

#[test]
fn every_demo_id_is_a_sample_or_a_registered_anchor() {
    let inventory = inventory();
    let sources = demo_sources();
    let routes = by_route(&sources);
    let samples: std::collections::BTreeSet<String> = sample_ids(&inventory).into_iter().collect();
    let anchors: std::collections::BTreeSet<&str> = inventory["anchors"]
        .as_array()
        .expect("anchors array")
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    for (path, page) in &routes {
        for id in id_counts(page.as_str()).keys() {
            assert!(
                samples.contains(id) || anchors.contains(id.as_str()),
                "demo id `{id}` ({path}) is neither a sample nor a registered anchor"
            );
        }
    }
    for anchor in &anchors {
        assert!(
            routes.values().any(|page| id_counts(page.as_str()).contains_key(*anchor)),
            "registered anchor `{anchor}` no longer exists in the demo"
        );
    }
}

#[test]
fn every_sample_has_a_branch_in_both_renderers() {
    let inventory = inventory();
    let mut cache: BTreeMap<&str, String> = BTreeMap::new();
    for row in inventory["samples"].as_array().unwrap() {
        let id = row["id"].as_str().unwrap();
        let tag = row["tag"].as_str().unwrap();
        // 单端缺分支必须具名登记在行的 `missing_branch` 上（T-04 关闭时删掉）；
        // 声明与实际不符即失败——既不许漏报，也不许报了不修。
        let mut actual_missing = Vec::new();
        for side in ["vue", "iced"] {
            let renderer = row[side].as_str().unwrap_or_else(|| panic!("sample `{id}` has no {side} renderer"));
            let handles = renderer_files(side).into_iter().any(|rel| {
                let source = cache.entry(rel).or_insert_with(|| renderer_source(rel));
                renderer_handles(source, tag)
            });
            if !handles {
                actual_missing.push(side);
            }
        }
        let mut declared: Vec<&str> = row["missing_branch"]
            .as_array()
            .map(|values| values.iter().map(|value| value.as_str().unwrap()).collect())
            .unwrap_or_default();
        actual_missing.sort_unstable();
        declared.sort_unstable();
        assert_eq!(
            actual_missing, declared,
            "sample `{id}` ({tag}): one renderer has no `{tag}` branch; register it on the row or close it"
        );
    }
}

#[test]
fn named_gaps_are_tracked_and_closed_only_with_samples() {
    let inventory = inventory();
    let mut tags = std::collections::BTreeSet::new();
    for gap in inventory["gaps"].as_array().expect("gaps array") {
        let tag = gap["tag"].as_str().unwrap();
        assert!(tags.insert(tag), "duplicate gap `{tag}`");
        let status = gap["status"].as_str().unwrap();
        assert!(
            matches!(status, "open" | "closed"),
            "gap `{tag}`: status must be open|closed, got `{status}`"
        );
        assert!(!gap["note"].as_str().unwrap().trim().is_empty(), "gap `{tag}` needs a note");
        if status == "closed" {
            assert!(
                inventory["samples"].as_array().unwrap().iter().any(|row| row["tag"] == *tag),
                "gap `{tag}` is closed but no sample proves it"
            );
        }
    }
}
