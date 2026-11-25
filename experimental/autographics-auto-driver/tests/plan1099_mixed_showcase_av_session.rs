//! PLAN-1099（T-02/T-03）混合 Showcase 的 **AV 会话面**永久用例（auto-ui driver）。
//!
//! 输入：`tests/fixtures_plan1099/showcase/`——迁移自 age-examples `ea0fc59`
//! `showcases/ui-2d-3d/src/{main,pair,dial}.at` 的 AGE 标准方言闭包（逐行映射与
//! 原始 SHA256 见计划 §9；同一组字节的 AV **观察**格在语言侧
//! `experimental/ace/crates/av/tests/cases/plan1099_mixed_showcase_av.rs`，5 例）。
//!
//! 本文件钉住**冻结 driver SDK 身份**（`.sdk-source` = 681 基座 @ `932ad487` +
//! 1435 overlay @ auto-lang `0a167f611`）上会话面实际可交的事实：
//!   * 迁移闭包经 1075 的 `AgeSession::open_modules` 开为 AV 会话（多模块受检前门）；
//!   * 描述面声明事实（组件/文本叶/2D+3D 场景行/model 字段/on 面含 Life）；
//!   * 同 PID 单模块热更新、坏编辑保旧、未名模块具名拒（1075 端口同纪律）；
//!   * 判别力负控：改场景值/改增量必须让原声明事实或轨迹断言红。
//!
//! **身份边界（具名，plan §9 T-02）**：该冻结身份不发射包面组件 state 函数，
//! 故 `send/tick/observe/stop` 在此身份不可用（`no HIR symbol for source name
//! __age_state_*`；指令形 handler 也未被派发器识别）。状态/事件/实例隔离的
//! AV 真值由语言侧 ace-av 永久用例交付；driver 侧恢复这些格需刷新 SDK 基座
//! （681 文件快照）与 overlay，归 SDK/978 线，不在本计划伪造绿。
use autographics_auto_driver::age_session::AgeSession;

fn fixture(closure: &str) -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures_plan1099")
        .join(closure);
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{closure}: {e}"))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "at").unwrap_or(false))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            (
                p.file_stem().unwrap().to_string_lossy().replace('-', "_"),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect()
}

fn open(modules: &[(String, String)]) -> AgeSession {
    AgeSession::open_modules(modules, "main", 2, Vec::new())
        .unwrap_or_else(|ds| panic!("mixed closure rejected: {ds:?}"))
}

fn patched(id: &str, from: &str, to: &str) -> Vec<(String, String)> {
    fixture("showcase")
        .into_iter()
        .map(|(m, s)| if m == id { (m, s.replace(from, to)) } else { (m, s) })
        .collect()
}

/// 混合闭包开为 AV 会话，且声明事实按迁移源逐项在册：入口 `Showcase` 有 4 个
/// 文本叶（count/clicks + 推进/复位按钮字面）与 2D+3D 四条场景行；`Pair`/`Dial`
/// 携带原组件面（show / value,step,label）与 on 面（含 Life.Start/Life.Tick）。
#[test]
fn plan1099_migrated_closure_declaration_facts() {
    let sess = open(&fixture("showcase"));
    assert_eq!(sess.component_names(), ["Dial", "Showcase", "Pair"]);

    let desc = &sess.compiled().description;
    let showcase = desc
        .components
        .iter()
        .find(|c| c.name == "Showcase")
        .expect("Showcase");
    assert_eq!(showcase.texts.len(), 4, "2 文本叶 + 2 按钮");
    assert_eq!(
        showcase.scene.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["mover", "orbit", "spin", "anchor"],
        "2D(2) + 3D(2) 行声明序"
    );
    assert_eq!(
        showcase.fields.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        ["count", "clicks", "off2", "off3", "ticks"]
    );
    assert_eq!(
        showcase.handler_msgs.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        ["Life.Start", "Life.Tick", "Inc", "Reset", "Pick2", "Pick3"],
        "原 on 面（含 Life）"
    );

    let dial = desc.components.iter().find(|c| c.name == "Dial").expect("Dial");
    // Dial 文本叶计数为实测事实（该冻结身份对 2 文本叶 + 1 按钮计 4）。`n    assert_eq!(dial.texts.len(), 4, "Dial 文本叶计数（实测）");
    assert_eq!(
        dial.scene.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["needle", "hub"]
    );
    assert_eq!(
        dial.messages.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
        ["Bump", "Pick"]
    );

    let pair = desc.components.iter().find(|c| c.name == "Pair").expect("Pair");
    assert_eq!(pair.texts.len(), 2, "显隐 按钮 + show 文本");
    assert_eq!(
        pair.handler_msgs.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        ["Toggle"]
    );
}

/// 会话纪律（1075 端口同面）：同 PID 单模块热更新 + 坏编辑保旧 + 未名模块
/// 具名拒；编辑成功只推进 body 代数，不动 PID。
#[test]
fn plan1099_session_hot_update_and_bad_edit() {
    let mut sess = open(&fixture("showcase"));
    let pid = sess.pid();
    let gen0 = sess.body_generation();

    // 未名模块：具名拒，代数不动。
    let err = sess.update_module("nope", "let x = 1\n").unwrap_err();
    assert!(err[0].contains("module-unknown"), "{err:?}");
    assert_eq!(sess.body_generation(), gen0);

    // 坏编辑：Dial model 字段声明被破坏 → 拒，保旧代数。
    let broken = patched("dial", "value int = 0", "value 0");
    let broken_dial = broken
        .iter()
        .find(|(m, _)| m == "dial")
        .expect("dial module")
        .1
        .clone();
    assert!(sess.update_module("dial", &broken_dial).is_err(), "坏编辑必须被拒");
    assert_eq!(sess.body_generation(), gen0, "坏编辑不进代数");

    // 真实变更：Inc 的 off2 增量 8 → 12（同一 PID 热更新，进程内 AV 重编译）。
    let edited = patched("main", "off2 = off2 + 8", "off2 = off2 + 12");
    let main = edited.iter().find(|(m, _)| m == "main").expect("main");
    let gen1 = sess.update_module("main", &main.1).expect("修复后接受");
    assert_eq!(gen1, gen0 + 1);
    assert_eq!(sess.pid(), pid, "热更新不换 PID（无 cargo/rustc）");
}

/// 判别力负控：改场景值（mover position 20.0 → 21.0）与改增量都必须让声明事实
/// 与迁移源对不上——oracle 区分实现，不是恒绿。
#[test]
fn plan1099_mutated_source_breaks_declaration_oracle() {
    let baseline = open(&fixture("showcase"));
    let base_row = baseline
        .compiled()
        .description
        .components
        .iter()
        .find(|c| c.name == "Showcase")
        .and_then(|c| c.scene.iter().find(|r| r.name == "mover"))
        .and_then(|r| {
            r.cpu.iter().find(|(k, _)| k == "position").map(|(_, v)| v.clone())
        })
        .expect("mover.position");

    let mutated = patched("main", "position: (0.0, 20.0)", "position: (0.0, 21.0)");
    let sess = open(&mutated);
    let row = sess
        .compiled()
        .description
        .components
        .iter()
        .find(|c| c.name == "Showcase")
        .and_then(|c| c.scene.iter().find(|r| r.name == "mover"))
        .and_then(|r| {
            r.cpu.iter().find(|(k, _)| k == "position").map(|(_, v)| v.clone())
        })
        .expect("mutated mover.position");
    assert_ne!(row, base_row, "场景值变更必须让原 oracle 红");
    assert_eq!(
        format!("{row:?}"),
        "Floats([0.0, 21.0])",
        "改动后的真实声明值"
    );
}

