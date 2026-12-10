//! PLAN-044 T-02/T-04：driver 侧真实 SDK compile span → 原模块源定位
//! 全链先证（V-S01 driver 侧 + V-S03 变异拒用）。
//!
//! 链路：pilot 生成的冻结 world.at（diag-fault：跨模块 helper `speedup`
//! 体内 float+string 类型错误）→ SourceSnapshot 受检装配（user region）
//! → SDK compile 真实 span → node-source-map 旁件 + 受检 closure →
//! broken.at 行列 + range 精度 + helper 上下文。坏图/坏闭包回退原诊断。

use std::path::Path;

use autographics_auto_driver::authoring::behavior::{Api, SourceSnapshot};
use autographics_auto_driver::authoring::behavior_source_map::{Precision, SourceMap};
use autographics_auto_driver::Session;

const WORLD: &str =
    include_str!("../../autographics-node2d-pilot/generated-components2d/diag-fault/world.at");
const MAP_JSON: &str =
    include_str!("../../autographics-node2d-pilot/generated-components2d/diag-fault/source-map.json");
const BROKEN_AT: &str =
    include_str!("../../autographics-node2d-pilot/generated-components2d/diag-fault/closure/broken.at");

fn mapped_diag(world: &str, map_json: &str, closure_dir: &Path) -> String {
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("world.at"),
        world.as_bytes().to_vec(),
        Api::Objects2V1,
    )
    .expect("snapshot assembles");
    let world = std::str::from_utf8(&snap.bytes).expect("world utf8");
    let map = SourceMap::parse(map_json, world).expect("map parses+binds");
    let closure = map.closure_sources(closure_dir).expect("closure verifies");
    let diags = std::cell::RefCell::new(Vec::new());
    let _ = Session::new_with_diagnostics(&snap.source, |stage, e| {
        let d = snap.sdk_diagnostic_mapped(stage, e, Some(&map), Some(&closure));
        diags.borrow_mut().push(d.clone());
        d
    });
    let diags = diags.into_inner();
    assert_eq!(diags.len(), 1);
    diags.into_iter().next().unwrap()
}

#[test]
fn sdk_compile_span_maps_back_to_original_module_helper() {
    // 原诊断（无映射）：仍指向 world.at 的 user 区行列（行为保持）。
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("world.at"),
        WORLD.as_bytes().to_vec(),
        Api::Objects2V1,
    )
    .expect("snapshot assembles");
    let plain = std::cell::RefCell::new(Vec::new());
    let result = Session::new_with_diagnostics(&snap.source, |stage, e| {
        let d = snap.sdk_diagnostic(stage, e);
        plain.borrow_mut().push(d.clone());
        d
    });
    assert!(result.is_err());
    let plain = plain.into_inner();
    assert_eq!(plain.len(), 1);
    assert!(
        plain[0].contains("world.at"),
        "unmapped diagnostic keeps world.at: {}",
        plain[0]
    );

    // 映射诊断：回到 broken.at 的 speedup 体（float+string 类型错误行）。
    let closure_dir = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault/closure"
    ));
    let diag = mapped_diag(WORLD, MAP_JSON, closure_dir);
    // broken.at 第 8 行是 `    return v + absent_helper(1)`（1-based，
    // 列 16 恰为 absent_helper 标识符起点——重命名差分回算实证）。
    assert!(
        diag.contains("broken.at:8:16"),
        "mapped diagnostic must point at broken.at:8:16: {diag}"
    );
    assert!(
        diag.contains("node-source-map Range") && diag.contains("helper=speedup"),
        "precision + helper context required: {diag}"
    );
    assert!(
        diag.contains("Undefined symbol"),
        "original error text preserved: {diag}"
    );
    // 行内容实证：第 8 行确实是 fault 行。
    let line8 = BROKEN_AT.lines().nth(7).expect("line 8");
    assert!(line8.contains("absent_helper"), "fixture line 8 is the fault");
    // 不误报同链路的其它模块（helpera/helperb 的 bump 无错）。
    assert!(!diag.contains("helpera"), "must not cross into helpera: {diag}");
    assert!(!diag.contains("helperb"), "must not cross into helperb: {diag}");
}

#[test]
fn mutated_or_missing_map_falls_back_without_covering_error() {
    let closure_dir = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault/closure"
    ));
    // 坏 world hash：整图拒用 → 回退原诊断。
    let mut m: serde_json::Value = serde_json::from_str(MAP_JSON).unwrap();
    m["world_sha256"] = serde_json::Value::String("0".repeat(64));
    let bad = serde_json::to_string(&m).unwrap();
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("world.at"),
        WORLD.as_bytes().to_vec(),
        Api::Objects2V1,
    )
    .unwrap();
    assert!(SourceMap::parse(&bad, WORLD).is_err(), "bad world hash must reject");
    // 旧 world（字节漂移）：拒用。
    let mut drifted = WORLD.to_string();
    drifted.push('\n');
    assert!(
        SourceMap::parse(MAP_JSON, &drifted).is_err(),
        "stale map for drifted world must reject"
    );
    // 受检 mapped 路径在坏图上 = 原诊断（fallback 不覆盖原错误）。
    let map = SourceMap::parse(MAP_JSON, WORLD).unwrap();
    let closure = map.closure_sources(closure_dir).unwrap();
    let diags = std::cell::RefCell::new(Vec::new());
    let _ = Session::new_with_diagnostics(&snap.source, |stage, e| {
        let d = snap.sdk_diagnostic_mapped(stage, e, None, Some(&closure));
        diags.borrow_mut().push(d.clone());
        d
    });
    let diags = diags.into_inner();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains("world.at"), "no-map fallback: {}", diags[0]);
}

#[test]
fn tampered_closure_rejects_and_fallback_holds() {
    let closure_dir = std::env::temp_dir().join(format!("plan044-closure-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&closure_dir);
    std::fs::create_dir_all(&closure_dir).unwrap();
    // 合法闭包先过。
    let src = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault/closure"
    ));
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), closure_dir.join(entry.file_name())).unwrap();
    }
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("world.at"),
        WORLD.as_bytes().to_vec(),
        Api::Objects2V1,
    )
    .unwrap();
    let map = SourceMap::parse(MAP_JSON, WORLD).unwrap();
    let closure = map.closure_sources(&closure_dir).expect("good closure verifies");
    assert!(closure.contains_key("broken"));
    // 篡改 broken.at（注释漂移即 sha 不符）→ 拒用。
    std::fs::write(closure_dir.join("broken.at"), "// tampered\n").unwrap();
    assert!(map.closure_sources(&closure_dir).is_err(), "tampered closure must reject");
    std::fs::remove_dir_all(&closure_dir).ok();
}

#[test]
fn handler_context_segment_maps_to_node_event_declaration() {
    // 冻结旁件上的真实 handler context 段：gamma_lifetick 体内偏移 →
    // broken.at 的 Life.Tick 声明行 + node/event 身份（context 精度不承诺列）。
    let map = SourceMap::parse(MAP_JSON, WORLD).unwrap();
    let closure_dir = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault/closure"
    ));
    let closure = map.closure_sources(closure_dir).unwrap();
    let seg = map
        .segments
        .iter()
        .find(|s| s.precision == Precision::Context && s.node.as_deref() == Some("Gamma"))
        .expect("gamma handler context segment");
    assert_eq!(seg.event.as_deref(), Some("Life.Tick"));
    assert_eq!(seg.module.as_deref(), Some("broken"));
    let off = seg.start + 10;
    let origin = map
        .diagnose_user_offset(off, WORLD, &closure, None)
        .expect("handler context origin");
    assert_eq!(origin.precision, Precision::Context);
    assert_eq!(origin.node.as_deref(), Some("Gamma"));
    assert_eq!(origin.event.as_deref(), Some("Life.Tick"));
    assert_eq!(origin.module, "broken");
    // 锚定行 = broken.at 的 Life.Tick 声明行（行内容实证）。
    let line = BROKEN_AT.lines().nth(origin.line - 1).expect("line");
    assert!(
        line.contains("Life.Tick"),
        "context origin anchors the handler declaration line: {line}"
    );
}

#[test]
fn runtime_no_span_and_managed_region_never_map() {
    // V-S02 边界：runtime/API 错误无 span（AutoError::Msg）→ 明确
    // "SDK supplied no mapped line"，映射层不编造行；managed 区 span 亦
    // 永不映射到作者源（managed 绝不当用户）。
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("world.at"),
        WORLD.as_bytes().to_vec(),
        Api::Objects2V1,
    )
    .unwrap();
    let map = SourceMap::parse(MAP_JSON, WORLD).unwrap();
    let closure_dir = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault/closure"
    ));
    let closure = map.closure_sources(closure_dir).unwrap();

    // runtime 无 span 错误：映射层在场也不编造。
    let no_span = auto_diagnostics::error::AutoError::Msg("runtime boom".into());
    let d = snap.sdk_diagnostic_mapped("runtime", &no_span, Some(&map), Some(&closure));
    assert!(
        d.contains("SDK supplied no mapped line"),
        "runtime errors keep the no-span fact: {d}"
    );
    assert!(!d.contains("node-source-map"), "map must not invent lines: {d}");

    // managed 区（transport/api/bridge）span：永不映射，回退原诊断。
    let api_region = snap
        .regions
        .iter()
        .find(|r| r.file != "world.at")
        .expect("a managed region exists");
    let managed = auto_diagnostics::error::AutoError::MsgWithSource(
        auto_diagnostics::error::MsgWithSource {
            source: miette::NamedSource::new("<script>", snap.source.clone()),
            message: "managed failure".into(),
            span: miette::SourceSpan::new(
                (api_region.start + 2).into(),
                1usize.into(),
            ),
            help: None,
        },
    );
    let d = snap.sdk_diagnostic_mapped("compile", &managed, Some(&map), Some(&closure));
    assert!(
        !d.contains("node-source-map"),
        "managed-region spans must never map to author source: {d}"
    );
    assert!(
        d.contains("managed failure"),
        "original error text preserved: {d}"
    );
}

#[test]
fn loader_acceptance_binds_world_map_closure_or_defaults_out() {
    // T-03 loader 接受身份：好包 → Some 且映射可用；缺旁件/坏图/坏闭包
    // → None（默认路径不变，不改变准入）。
    let src = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault"
    ));
    let dir = std::env::temp_dir().join(format!("plan044-load-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["world.at", "scene.agscene", "source-map.json", "identity.json"] {
        std::fs::copy(src.join(f), dir.join(f)).unwrap();
    }
    std::fs::create_dir_all(dir.join("closure")).unwrap();
    for entry in std::fs::read_dir(src.join("closure")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join("closure").join(entry.file_name())).unwrap();
    }
    let (map, closure) = SourceMap::load_for_world(&dir.join("world.at"))
        .expect("good package accepted");
    assert!(closure.contains_key("broken"));
    let _ = map;

    // 缺旁件 → None。
    std::fs::remove_file(dir.join("source-map.json")).unwrap();
    assert!(SourceMap::load_for_world(&dir.join("world.at")).is_none());
    std::fs::copy(src.join("source-map.json"), dir.join("source-map.json")).unwrap();

    // 坏闭包 → None。
    std::fs::write(dir.join("closure").join("broken.at"), "// drift\n").unwrap();
    assert!(SourceMap::load_for_world(&dir.join("world.at")).is_none());
    std::fs::copy(
        src.join("closure").join("broken.at"),
        dir.join("closure").join("broken.at"),
    )
    .unwrap();

    // 旧世界（字节漂移）→ None。
    let mut w = std::fs::read_to_string(dir.join("world.at")).unwrap();
    w.push('\n');
    std::fs::write(dir.join("world.at"), w).unwrap();
    assert!(SourceMap::load_for_world(&dir.join("world.at")).is_none());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn fake_line_text_and_multi_occurrence_symbol_never_map() {
    // V-S03 负控：①错误文本内嵌伪造行号（"main.at:3:1"）不得被当作位置
    // 证据——映射只认受检 span/符号，文本行号一律不解析；②符号在多段
    // 出现时不猜（符号锚唯一性）。
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("world.at"),
        WORLD.as_bytes().to_vec(),
        Api::Objects2V1,
    )
    .unwrap();
    let map = SourceMap::parse(MAP_JSON, WORLD).unwrap();
    let closure_dir = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault/closure"
    ));
    let closure = map.closure_sources(closure_dir).unwrap();

    // ① 伪造行号文本 + 无 span → 原样回退，不产生 mapped 前缀。
    let fake = auto_diagnostics::error::AutoError::Msg(
        "failure at main.at:3:1 (reported by plugin)".into(),
    );
    let d = snap.sdk_diagnostic_mapped("runtime", &fake, Some(&map), Some(&closure));
    assert!(
        !d.contains("node-source-map"),
        "text-embedded line numbers must never be trusted: {d}"
    );
    assert!(d.contains("failure at main.at:3:1"), "text preserved: {d}");

    // ② "bump" 在 helpera/helperb 两段出现 → 符号锚拒绝（不猜）。
    assert!(
        map.diagnose_user_offset(0, WORLD, &closure, Some("bump")).is_none(),
        "multi-occurrence symbol must not map"
    );
    // 唯一符号仍可证（对照）。
    assert!(
        map.diagnose_user_offset(0, WORLD, &closure, Some("absent_helper")).is_some(),
        "unique symbol anchors"
    );
    // span 锚伪偏移 + 符号一致时才映射：正确段内偏移 + 符号 → Some。
    let seg = map
        .segments
        .iter()
        .find(|s| s.module.as_deref() == Some("broken"))
        .unwrap();
    let sym = WORLD[seg.start..seg.end].find("absent_helper").unwrap() + seg.start;
    assert!(
        map.diagnose_user_offset(sym, WORLD, &closure, Some("absent_helper")).is_some(),
        "span anchor + symbol agreement maps"
    );
}

#[test]
fn mapped_diagnostic_truncates_at_8kib() {
    // V-S05：8KiB 截断在 mapped 路径同样保持（正文截断、UTF8 安全、
    // map 错误不覆盖原错误）。
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("world.at"),
        WORLD.as_bytes().to_vec(),
        Api::Objects2V1,
    )
    .unwrap();
    let map = SourceMap::parse(MAP_JSON, WORLD).unwrap();
    let closure_dir = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault/closure"
    ));
    let closure = map.closure_sources(closure_dir).unwrap();
    let region = snap.regions.iter().find(|r| r.file == "world.at").unwrap();
    let seg = map
        .segments
        .iter()
        .find(|s| s.module.as_deref() == Some("broken"))
        .unwrap();
    let sym = WORLD[seg.start..seg.end].find("absent_helper").unwrap() + seg.start;
    let big = "x".repeat(20 * 1024);
    let err = auto_diagnostics::error::AutoError::MsgWithSource(
        auto_diagnostics::error::MsgWithSource {
            source: miette::NamedSource::new("<script>", snap.source.clone()),
            message: format!("Undefined symbol: absent_helper in module <main>: {big}"),
            span: miette::SourceSpan::new((region.start + sym).into(), 1usize.into()),
            help: None,
        },
    );
    let d = snap.sdk_diagnostic_mapped("compile", &err, Some(&map), Some(&closure));
    assert!(
        d.contains("broken.at:"),
        "mapped prefix preserved before truncation: {:.80}",
        d
    );
    assert!(
        d.contains("[diagnostic truncated at 8KiB]"),
        "mapped path keeps the 8KiB bound: len={}",
        d.len()
    );
    assert!(d.len() < 9 * 1024, "truncated output stays bounded: {}", d.len());
}

#[test]
fn bad_map_reject_fix_recover_and_a_to_b_relative_move() {
    // V-S06：坏 map 拒用 → 精确修复 → 下一次真实诊断恢复映射；
    // A→B（SaveAs/搬迁）只依赖包内相对结构，同一份字节在新目录等价消费。
    let src = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault"
    ));
    let a = std::env::temp_dir().join(format!("plan044-a-{}", std::process::id()));
    let b = std::env::temp_dir().join(format!("plan044-b-{}", std::process::id()));
    for d in [&a, &b] {
        let _ = std::fs::remove_dir_all(d);
        std::fs::create_dir_all(d.join("closure")).unwrap();
        for f in ["world.at", "source-map.json"] {
            std::fs::copy(src.join(f), d.join(f)).unwrap();
        }
        for entry in std::fs::read_dir(src.join("closure")).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), d.join("closure").join(entry.file_name())).unwrap();
        }
    }
    // A：好包映射可用。
    let (map, closure) = SourceMap::load_for_world(&a.join("world.at")).expect("A accepted");
    let seg = map
        .segments
        .iter()
        .find(|s| s.module.as_deref() == Some("broken"))
        .unwrap();
    let sym = WORLD[seg.start..seg.end].find("absent_helper").unwrap() + seg.start;
    assert!(map
        .diagnose_user_offset(sym, WORLD, &closure, Some("absent_helper"))
        .is_some());
    // A 坏图（sha 变异）→ 拒用。
    let mut m: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(a.join("source-map.json")).unwrap(),
    )
    .unwrap();
    m["world_sha256"] = serde_json::Value::String("f".repeat(64));
    std::fs::write(
        a.join("source-map.json"),
        serde_json::to_string(&m).unwrap(),
    )
    .unwrap();
    assert!(SourceMap::load_for_world(&a.join("world.at")).is_none(), "bad map rejected");
    // 精确修复（恢复好图）→ 下一次诊断恢复映射。
    std::fs::copy(src.join("source-map.json"), a.join("source-map.json")).unwrap();
    let (map, closure) = SourceMap::load_for_world(&a.join("world.at")).expect("fixed map accepted");
    assert!(map
        .diagnose_user_offset(sym, WORLD, &closure, Some("absent_helper"))
        .is_some());
    // B（搬迁目录）：同字节等价消费，来源无关。
    let (map_b, closure_b) = SourceMap::load_for_world(&b.join("world.at")).expect("B accepted");
    assert!(map_b
        .diagnose_user_offset(sym, WORLD, &closure_b, Some("absent_helper"))
        .is_some());
    std::fs::remove_dir_all(&a).ok();
    std::fs::remove_dir_all(&b).ok();
}

#[test]
fn precision_matrix_generated_segments_never_map() {
    // generated 段（SoA/调度）命中时 diagnose 返回 None → 调用方回退。
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("world.at"),
        WORLD.as_bytes().to_vec(),
        Api::Objects2V1,
    )
    .unwrap();
    let map = SourceMap::parse(MAP_JSON, WORLD).unwrap();
    let gen = map
        .segments
        .iter()
        .find(|s| s.precision == Precision::Generated)
        .expect("a generated segment exists");
    let closure_dir = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../autographics-node2d-pilot/generated-components2d/diag-fault/closure"
    ));
    let closure = map.closure_sources(closure_dir).unwrap();
    assert!(
        map.diagnose_user_offset(gen.start, WORLD, &closure, None)
            .is_none(),
        "generated segments never map to author lines"
    );
}
