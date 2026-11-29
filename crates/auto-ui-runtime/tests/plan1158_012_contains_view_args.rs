//! PLAN-1158（关闭 D-1155-01）：012 `--source` 的
//! `mir.use-after-move: read of moved slot (view source)`。
//!
//! 根因：prep 注入的 `__p105_str_contains` 以 owned `Str` 形参声明（helper 的
//! 实际读取面只有 `len`/`slice`/`==`，全为借用读）。于是
//! `.fired.contains(cur)` 的调用把 Tick 处理器里的 `cur` 移入 helper；同一
//! handler 余下的 `.banner = "⏰ 闹钟 " + cur` 再取 `cur` 的视图即
//! use-after-move。形参改为借用视图 `str` 后（与同在 prep 的
//! `__p117_str_split_*` 同纪律），调用点不再转移所有权，原 012 语料整段通过。
//!
//! 判据（双层，均为确定性、无真窗）：
//! - 注入的 helper 形参是 `str`（借用），不是 `Str`（owned）；
//! - 原 012 源经 prep 后能编译并过准入/所有权门
//!   （`AceStateEngine::new` = 共享前门 + verify + lower/admit 前探）。

use ace_core::source::age_h0::LegacyWidgetAlias;
use auto_ui_runtime::ui::ace_source_prep::prepare_component_source;
use auto_ui_runtime::ui::ace_state_bridge::AceStateEngine;
use std::path::{Path, PathBuf};

fn clock_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/012-clock")
}

#[test]
fn p1158_012_contains_helper_borrows_its_arguments() {
    let root = clock_root();
    let src = std::fs::read_to_string(root.join("src/front/app.at")).expect("read 012 app.at");
    let prepared = prepare_component_source(&root, &src)
        .expect("prep 012")
        .source;
    assert!(
        prepared.contains("fn __p105_str_contains(hay str, needle str) bool {"),
        "the injected contains helper must take borrowed `str` params (owned `Str` \
         moves the caller's needle and re-reading it is a use-after-move)"
    );
    assert!(
        prepared.contains(".fired.contains(cur)") == false,
        "prep rewrites `.contains(` into the injected helper call"
    );
    assert!(
        prepared.contains("__p105_str_contains(.fired, cur)"),
        "the 012 alarm comparison goes through the injected helper"
    );
}

#[test]
fn p1158_012_prepared_source_admits() {
    let root = clock_root();
    let src = std::fs::read_to_string(root.join("src/front/app.at")).expect("read 012 app.at");
    let prepared = prepare_component_source(&root, &src)
        .expect("prep 012")
        .source;
    AceStateEngine::new(&prepared, "app::main", LegacyWidgetAlias::Accept)
        .expect("012 prepared source compiles and passes the admission/ownership gate");
}
