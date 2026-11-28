//! PLAN-105（U03）：真语料 app 的 **SFC 生成现状**（浏览器腿）——按 app 钉住当前
//! 首个阻断。S1（包级 `store` 语义）落地后这些断言会翻红，届时改为结构断言。
use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_package_sfc::generate_package_sfc;
use auto_ui_runtime::ui::ace_vue_script::generate_sfc_with_lane;
use auto_ui_runtime::ui::ace_source_prep::prepare_component_source;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui")
}

fn gen(app: &str, units: &[(&str, &str)], entry: &str) -> Result<String, String> {
    let base = root().join(app);
    let mut inputs = Vec::new();
    for (id, rel) in units {
        let src = std::fs::read_to_string(base.join(rel)).unwrap_or_default();
        let prepared = prepare_component_source(&base, &src).map(|p| p.source).unwrap_or(src);
        inputs.push(PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: (*id).into(),
            source: prepared,
            provider: None,
        });
    }
    generate_package_sfc(&inputs, entry)
}

fn expect_gap(app: &str, units: &[(&str, &str)], needle: &str) {
    match gen(app, units, "app::main") {
        Ok(sfc) => panic!(
            "{app} 现在已能生成 SFC（len={}）——把本用例改成结构断言",
            sfc.len()
        ),
        Err(e) => assert!(
            needle.split("|").any(|n| e.contains(n)),
            "{app} 的首个阻断应属于 `{needle}`，实际: {e}"
        ),
    }
}

#[test]
fn p105_u03_apps_sfc_status() {
    std::env::set_var("P105_MEM_BACKEND", "1");
    // 013：包级 store（S1）。
    expect_gap(
        "013-todo",
        &[
            ("main", "src/front/app.at"),
            ("todo_store", "src/front/todo_store.at"),
            ("todo_list", "src/front/todo_list.at"),
        ],
        "store semantics are not wired yet (S1)|cross-unit store loading is not wired yet (S1)|source.syntax|model has no field `store`|package view cannot observe bracket list model field",
    );
    // 016：同一条 S1 闸（CalendarStore）。PLAN-131（2026-11-28）：S1 已落地，首个阻断
    // 前移到语言侧的具名缺口——`calendar_util.build_month_grid(…)` 返回无类型的记录
    // 列表、没有返回类型注解（包面文法要求注解）。改用包面 prep ＋ 全部单元时首错相同。
    expect_gap(
        "016-calendar",
        &[
            ("main", "src/front/app.at"),
            ("calendar_store", "src/front/calendar_store.at"),
            ("calendar_util", "src/front/calendar_util.at"),
        ],
        "store semantics are not wired yet (S1)|cross-unit store loading is not wired yet (S1)|source.syntax|model has no field `store`|function return type annotation",
    );
    // 015：`.store` 引用在**同源组件面**缺 store 声明（prep 未内联）。PLAN-131
    // （2026-11-28，对齐 master 之后）：015 走包面（PLAN-1146 的入口）；在只给 main 单元、
    // 各单元过组件面 prep 的这条路上，store 块已能内联，首个阻断前移到记录类型——
    // `types.at` 的 `Note` 带 `List<..>` 字段，组件面 prep 不注入它，包面报 `unknown type`。
    expect_gap(
        "015-notes",
        &[("main", "src/front/app.at")],
        "model has no field `store`|source.syntax|unknown type",
    );
}

/// A2Vue lane（单 unit）对 U03 各 app 的**可生成性**与模板要素。
/// 这是浏览器腿的实际出口：不依赖包片段 lane / S1 / MIR。
fn lane_sfc(app: &str, rel: &str) -> String {
    let base = root().join(app);
    let src = std::fs::read_to_string(base.join(rel)).unwrap_or_default();
    let prepped = prepare_component_source(&base, &src).map(|p| p.source).unwrap_or(src);
    generate_sfc_with_lane(&prepped, rel)
        .unwrap_or_else(|e| panic!("{app} lane SFC: {e}"))
        .0
}

#[test]
fn p105_u03_apps_lane_sfc_generate() {
    std::env::set_var("P105_MEM_BACKEND", "1");
    for app in ["013-todo", "015-notes", "016-calendar", "022-kanban", "012-clock"] {
        let sfc = lane_sfc(app, "src/front/app.at");
        assert!(sfc.contains("<template>"), "{app}: 模板");
        assert!(sfc.contains("@click"), "{app}: 事件绑定");
    }
    // 列表渲染：013 的子组件、016/012 的主视图已进模板。
    assert!(lane_sfc("016-calendar", "src/front/app.at").contains("v-for"), "016 v-for");
    assert!(lane_sfc("012-clock", "src/front/app.at").contains("v-for"), "012 v-for");
    assert!(
        lane_sfc("013-todo", "src/front/todo_list.at").contains("v-for"),
        "013 todo_list v-for"
    );
}

/// PLAN-105 W104：prep 的空列表初值改写形 `List<T>.new()`（`ace_source_prep::
/// rewrite_empty_list_inits`，AGE 面语义）在 **lane 面**的发射——GenName 接收器
/// 此前落 catch-all → `undefined.new()`（setup 期 TypeError，组件空白且无
/// pageerror，012 实测）。回归：零实参 → `[]`、种子实参转发、真实 012 源
/// 经 prep 生成无 `undefined` 泄漏。
#[test]
fn p105_u03_lane_list_new_init_projects() {
    std::env::set_var("P105_MEM_BACKEND", "1");
    let src = r#"
widget App {
    model {
        var w_rows []str = List<Str>.new()
        var seeded []int = List<Int>.new([1, 2])
    }
    view {
        text "hello"
    }
}
"#;
    let (sfc, _b, _a) = generate_sfc_with_lane(src, "app.at").expect("合成源生成");
    assert!(
        sfc.contains("const w_rows = ref<any[]>([])"),
        "空 List.new → []，实际:\n{}",
        sfc.lines()
            .filter(|l| l.contains("const w_rows"))
            .next()
            .unwrap_or("")
    );
    assert!(
        sfc.contains("const seeded = ref<any[]>([1, 2])"),
        "种子 List.new → 实参数组"
    );
    assert!(!sfc.contains("undefined"), "不得泄漏 undefined");
    // 真实 012 源（w_rows 是 handler 写入的列表 state → prep 改写为
    // `List<Str>.new()`）——lane 生成不再产 `undefined.new()`。
    let clock = lane_sfc("012-clock", "src/front/app.at");
    assert!(
        !clock.contains("undefined.new"),
        "012 真实源不得再有 undefined.new()"
    );
}