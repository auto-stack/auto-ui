#![cfg(feature = "ace-bridge")]

//! PLAN-1154（T-02，020 文本类型边界）：纯 store 单元同样归一顶层 helper 的
//! 结果位 `str` → owned `Str`。`front_package_units_with` 把 020 的
//! `player_store.at` 判为纯 store 单元后跳过完整包面 prep，116 R-20 的
//! `own_helper_results` 因此不作用于 store 单元自身；store 作为
//! `app::player_store` 独立模块编译时，`fn fmt_clock(sec float) str` 的
//! owned 拼接返回在 `return mm_str + ":" + ss_str` 被
//! `expected str, found Str` 拒（source.type-mismatch，内存安全的借用结果
//! 规则本身不动——只归一 VM 旧拼写）。

use std::path::Path;

#[test]
fn store_unit_helper_results_are_owned_like_package_units() {
    let authored = "fn fmt_clock(sec float) str {\n    return \"x\"\n}\n";
    let prepped = auto_ui_runtime::ui::ace_source_prep::normalize_store_helper_results(authored);
    assert!(
        prepped.contains("fn fmt_clock(sec float) Str {"),
        "borrowed `str` result spelling normalizes to owned `Str`: {prepped}"
    );

    // 参数位的借用 `str` 不动（VM 旧拼写规则只提升结果位）。
    let params = "fn base(path str) str {\n    return path\n}\n";
    let prepped = auto_ui_runtime::ui::ace_source_prep::normalize_store_helper_results(params);
    assert!(
        prepped.contains("fn base(path str) Str {"),
        "parameter position stays borrowed, result position lifts: {prepped}"
    );

    // 020 真语料：整文件归一后不再有借用结果位，参数位 `str` 保留。
    let root = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/ui/020-music-player"
    ));
    let src = std::fs::read_to_string(root.join("src/front/player_store.at"))
        .expect("authored 020 player_store");
    let prepped = auto_ui_runtime::ui::ace_source_prep::normalize_store_helper_results(&src);
    assert!(
        prepped.contains("fn fmt_clock(sec float) Str {"),
        "020's authored helper result lifts to owned: {prepped}"
    );
    assert_eq!(
        prepped.len(),
        src.len(),
        "normalization is byte-length preserving"
    );
}
