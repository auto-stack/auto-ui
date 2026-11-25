//! PLAN-1099（T-02/T-03）混合 Showcase 的 **AV 接管**永久用例。
//!
//! 输入：`tests/fixtures_plan1099/showcase/`——迁移自 age-examples `ea0fc59`
//! `showcases/ui-2d-3d/src/{main,pair,dial}.at` 的 AGE 标准方言闭包
//! （逐文件 SHA256 + 逐行映射见 `tests/fixtures_plan1099/manifest.json`）。
//! 原源是 054 作者方言（区域内嵌/var 模型/具名叶/Life），受检前门无 region
//! 概念，无法直接开为 AV 会话——迁移面与具名 pending 在计划 §9 T-01/T-02。
//!
//! 本文件钉住冻结 SDK 身份（driver `.sdk-source` = 681 基座 @ `932ad487` +
//! 1435 overlay @ auto-lang `0a167f611`）上**实际可交**的混合格：
//!   * 三出口混合组合（`view` + `view-2d` + `view-3d` 同一 node）；
//!   * 原 Showcase 业务状态/事件轨迹（Inc/Reset/Pick2/Pick3、Life.Tick）；
//!   * 2D/3D 场景行冻结值（mover/orbit/spin/anchor）；
//!   * 同定义两实例 2:1 隔离（Dial a/b）；
//!   * 会话纪律：同 PID 热更新、坏编辑保旧、Run/Stop 净零；
//!   * 判别力负控：改 `off2 + 8` → `+ 16` 必须让原 oracle 红。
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

fn open(instances: usize) -> AgeSession {
    AgeSession::open_modules(&fixture("showcase"), "main", instances, Vec::new())
        .unwrap_or_else(|ds| panic!("mixed closure rejected: {ds:?}"))
}

/// 入口组件（`app::main` 的 `Showcase`）的 model 状态（实例序 → 字段序）。
fn states(sess: &AgeSession) -> Vec<Vec<i32>> {
    let obs = sess.observe().expect("observe");
    obs.components
        .iter()
        .find(|c| c.name == "Showcase")
        .unwrap_or_else(|| panic!("Showcase component missing"))
        .instance_states
        .clone()
}

/// `count/clicks/off2/off3/ticks` 按 main.at 的 model 声明序。
fn root_state(sess: &AgeSession, instance: usize) -> (i32, i32, i32, i32, i32) {
    let s = states(sess);
    let row = s.get(instance).unwrap_or_else(|| panic!("instance {instance}"));
    assert_eq!(row.len(), 5, "Showcase model 5 int 字段: {row:?}");
    (row[0], row[1], row[2], row[3], row[4])
}

fn observed_by_name(sess: &AgeSession, name: &str) -> Vec<Vec<i32>> {
    sess.observe()
        .expect("observe")
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("component {name} missing"))
        .instance_states
        .clone()
}

fn component_index(sess: &AgeSession, name: &str) -> usize {
    sess.compiled()
        .description
        .components
        .iter()
        .position(|c| c.name == name)
        .unwrap_or_else(|| panic!("component {name} missing"))
}

fn texts(sess: &AgeSession, name: &str) -> Vec<String> {
    sess.observe()
        .expect("observe")
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("component {name} missing"))
        .instance_texts
        .first()
        .cloned()
        .unwrap_or_default()
}

fn scene_row<'a>(
    sess: &'a AgeSession,
    name: &str,
    row: &str,
) -> &'a Vec<(String, ace_core::source::age_package::AgeSceneValue)> {
    sess.compiled()
        .description
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("component {name} missing"))
        .scene
        .iter()
        .find(|r| r.name == row)
        .unwrap_or_else(|| panic!("scene row {name}::{row} missing"))
        .cpu_ref()
}

trait CpuRef {
    fn cpu_ref(&self) -> &Vec<(String, ace_core::source::age_package::AgeSceneValue)>;
}

impl CpuRef for ace_core::source::age_package::AgeSceneRow {
    fn cpu_ref(&self) -> &Vec<(String, ace_core::source::age_package::AgeSceneValue)> {
        &self.cpu
    }
}

fn f32_of(cpu: &[(String, ace_core::source::age_package::AgeSceneValue)], key: &str) -> f32 {
    match cpu.iter().find(|(k, _)| k == key) {
        Some((_, ace_core::source::age_package::AgeSceneValue::Float(v))) => *v,
        other => panic!("cpu[{key}] not Float: {other:?}"),
    }
}

fn floats_of(cpu: &[(String, ace_core::source::age_package::AgeSceneValue)], key: &str) -> Vec<f32> {
    match cpu.iter().find(|(k, _)| k == key) {
        Some((_, ace_core::source::age_package::AgeSceneValue::Floats(v))) => v.clone(),
        other => panic!("cpu[{key}] not Floats: {other:?}"),
    }
}

/// 混合组合：同一 node 三出口（UI＋2D＋3D）——原 Showcase 的 UI 与两种场景内容
/// 在同一作者单位里共存（区域嵌入本身 pending，见计划 §9）。
#[test]
fn plan1099_mixed_three_exports_in_one_node() {
    let sess = open(2);
    let names = sess.component_names();
    assert_eq!(names, ["Showcase", "Pair", "Dial"], "组件声明序: {names:?}");
    let exits = sess.exits();
    assert!(
        exits.len() >= 2,
        "入口 node 必须同时声明 UI 与场景出口: {exits:?}"
    );
}

/// 文本叶（静态标签面）与场景行声明序：UI 文本 + 2D mover/orbit + 3D spin/anchor。
#[test]
fn plan1099_declaration_facts_match_migrated_source() {
    let sess = open(2);
    assert_eq!(texts(&sess, "Showcase"), ["count", "clicks"]);
    assert_eq!(texts(&sess, "Pair"), ["show"]);
    assert_eq!(texts(&sess, "Dial"), ["旋钮", "value"]);

    let mover = scene_row(&sess, "Showcase", "mover");
    assert_eq!(floats_of(mover, "position"), vec![0.0, 20.0]);
    assert_eq!(floats_of(mover, "size"), vec![24.0, 24.0]);
    let orbit = scene_row(&sess, "Showcase", "orbit");
    assert_eq!(f32_of(orbit, "x"), 0.0);
    assert_eq!(f32_of(orbit, "y"), 60.0);
    assert_eq!(f32_of(orbit, "diameter"), 16.0);
    let spin = scene_row(&sess, "Showcase", "spin");
    assert_eq!(floats_of(spin, "position"), vec![0.0, 0.0, 0.0]);
    let anchor = scene_row(&sess, "Showcase", "anchor");
    assert_eq!(floats_of(anchor, "position"), vec![2.0, 0.0, 0.0]);
    // Dial 的 2D 行是组件自身出口（区域化/实例作用域 pending）。
    let needle = scene_row(&sess, "Dial", "needle");
    assert_eq!(floats_of(needle, "position"), vec![0.0, 30.0]);
    let hub = scene_row(&sess, "Dial", "hub");
    assert_eq!(f32_of(hub, "x"), 100.0);
    assert_eq!(f32_of(hub, "diameter"), 12.0);
}

/// 原 Showcase 业务轨迹：Inc 累计 count/off2/off3；Pick2/Pick3 只动 clicks 与
/// 各自偏移；Life.Tick 恰按次数推进 ticks；Reset 归零——全部由作者 Auto 执行。
#[test]
fn plan1099_root_business_trajectory() {
    let mut sess = open(2);
    assert_eq!(root_state(&sess, 0), (0, 0, 0, 0, 0));

    sess.send("Inc").expect("Inc");
    assert_eq!(root_state(&sess, 0), (1, 0, 8, 2, 0));
    sess.send("Inc").expect("Inc");
    assert_eq!(root_state(&sess, 0), (2, 0, 16, 4, 0), "原 off2+8/off3+2");

    sess.send("Pick2").expect("Pick2");
    assert_eq!(root_state(&sess, 0), (2, 1, 20, 4, 0), "Pick2: clicks+1/off2+4");
    sess.send("Pick3").expect("Pick3");
    assert_eq!(root_state(&sess, 0), (2, 2, 20, 5, 0), "Pick3: clicks+1/off3+1");

    sess.tick(3).expect("tick x3");
    assert_eq!(root_state(&sess, 0), (2, 2, 20, 5, 3), "Life.Tick 恰 3 次");

    sess.send("Reset").expect("Reset");
    assert_eq!(root_state(&sess, 0), (0, 0, 0, 0, 0), "Reset 归零");
}

/// 原 Pair/Dial 面：同定义两实例按定向事件 2:1 隔离（`Bump` 各自累加），
/// 父 `Toggle` 独立推进 bool 等价状态。
#[test]
fn plan1099_same_definition_instances_isolated() {
    let mut sess = open(2);
    let dial = component_index(&sess, "Dial");
    sess.send_to_component(dial, 0, "Bump").expect("bump a1");
    sess.send_to_component(dial, 0, "Bump").expect("bump a2");
    sess.send_to_component(dial, 1, "Bump").expect("bump b1");
    let dial_states = observed_by_name(&sess, "Dial");
    let value_of = |s: &Vec<i32>| s[0];
    assert_eq!(dial_states.len(), 2, "{dial_states:?}");
    assert_eq!(value_of(&dial_states[0]), 2, "a: 2 次 Bump");
    assert_eq!(value_of(&dial_states[1]), 1, "b: 1 次 Bump（隔离）");

    let pair = component_index(&sess, "Pair");
    sess.send_to_component(pair, 0, "Toggle").expect("toggle");
    assert_eq!(
        observed_by_name(&sess, "Pair")[0][0],
        0,
        "show 1 - 1 = 0（原 `1 - .show`）"
    );
}

/// 会话纪律（1075 端口同面）：坏编辑保旧（代数不动、状态不变）、修复后同 PID
/// 热更新且新值可见、Run/Stop 账面净零。
#[test]
fn plan1099_session_hot_update_bad_edit_and_balance() {
    let mut sess = open(2);
    let pid = sess.pid();
    let gen0 = sess.body_generation();
    sess.send("Inc").expect("Inc");
    let baseline = states(&sess);

    // 坏编辑：删掉 Dial 的 model 声明头（编译失败）→ 保旧。
    let broken = fixture("showcase")
        .into_iter()
        .find(|(id, _)| id == "dial")
        .map(|(_, src)| src.replace("    model {\n        value int = 0", "    model {\n        value 0"))
        .unwrap();
    assert!(sess.update_module("dial", &broken).is_err(), "坏编辑必须被拒");
    assert_eq!(sess.body_generation(), gen0, "坏编辑不进代数");
    assert_eq!(states(&sess), baseline, "坏编辑保旧");

    // 未名模块具名拒。
    let err = sess.update_module("nope", "let x = 1\n").unwrap_err();
    assert!(err[0].contains("module-unknown"), "{err:?}");

    // 修复 + 真实变更：Inc 的 off2 增量 8 → 12（同一 PID 热更新）。
    let edited = fixture("showcase")
        .into_iter()
        .find(|(id, _)| id == "main")
        .map(|(_, src)| src.replace("off2 = off2 + 8", "off2 = off2 + 12"))
        .unwrap();
    let gen1 = sess.update_module("main", &edited).expect("修复后接受");
    assert_eq!(gen1, gen0 + 1);
    sess.send("Inc").expect("Inc after edit");
    assert_eq!(
        root_state(&sess, 0),
        (2, 0, 20, 4, 0),
        "热更新后新增量可见（12 而非 8）"
    );
    assert_eq!(sess.pid(), pid, "热更新不换 PID（无 cargo/rustc）");

    // 生命周期账面。
    sess.stop().expect("stop");
    assert_eq!(sess.run_stop_balance(), (1, 1, false));
    assert_eq!(sess.run().expect("run"), 2);
    sess.stop().expect("stop 2");
    assert_eq!(sess.run_stop_balance(), (2, 2, false), "Run/Stop 净零");
    assert_eq!(sess.pid(), pid);
}

/// 判别力负控：把 `off2 + 8` 改成 `+ 16` 的输入必须让原轨迹 oracle 红
/// （即本文件的断言不是"绿 banner"，而是能区分错实现的独立预期）。
#[test]
fn plan1099_mutated_increment_breaks_original_oracle() {
    let mutated: Vec<(String, String)> = fixture("showcase")
        .into_iter()
        .map(|(id, src)| {
            if id == "main" {
                (id, src.replace("off2 = off2 + 8", "off2 = off2 + 16"))
            } else {
                (id, src)
            }
        })
        .collect();
    let mut sess = AgeSession::open_modules(&mutated, "main", 2, Vec::new())
        .unwrap_or_else(|ds| panic!("mutated source must still compile: {ds:?}"));
    sess.send("Inc").expect("Inc");
    let (_, _, off2, off3, _) = root_state(&sess, 0);
    assert_ne!(
        (off2, off3),
        (8, 2),
        "变更增量后原 +8/+2 oracle 必须红（区分错实现）"
    );
    assert_eq!((off2, off3), (16, 2));
}
