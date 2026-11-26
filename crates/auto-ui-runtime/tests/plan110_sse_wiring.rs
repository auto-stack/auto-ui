#![cfg(feature = "ace-bridge")]

//! PLAN-110：A2Vue lane 的 store 以**变体 handler** 消费后端 `~Stream<T>` 时，
//! 必须为该端点生成 EventSource 订阅（017 的 `NewMessage`/`Typing`，原源没有
//! `use back.api: stream`）。

use auto_ui_runtime::ui::ace_vue_script::generate_sfcs_with_lane_product_stores;

fn project(tag: &str, api: Option<&str>) -> std::path::PathBuf {
    let root = std::env::current_dir()
        .expect("cwd")
        .join("target")
        .join(format!("plan110_sse_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(root.join("src/front")).expect("mkdir front");
    std::fs::create_dir_all(root.join("src/back")).expect("mkdir back");
    std::fs::write(root.join("pac.at"), "name: \"chat\"\nversion: \"1.0.0\"\n").expect("pac");
    if let Some(api) = api {
        std::fs::write(root.join("src/back/api.at"), api).expect("api");
    }
    root
}

const STREAM_API: &str = "pub tag ChatEvent {\n    NewMessage(Message),\n    Typing(str)\n}\n\n#[api(method = \"GET\", path = \"/api/stream\")]\npub fn stream() ~Stream<ChatEvent> {\n    return bus.subscribe()\n}\n";

const APP: &str = "type TypingEvent { name str }\ntype Message { text str }\n\nstore ChatStore {\n    model { var count int = 0 }\n\n    msg { NewMessage(Message), Typing(TypingEvent) }\n\n    on {\n        .NewMessage(msg) -> {\n            .count = .count + 1\n        }\n        .Typing(evt) -> {\n            .count = .count + 2\n        }\n    }\n}\n\nwidget App {\n    view { text \"chat\" {} }\n}\n";

fn lanes(root: &std::path::Path) -> (Vec<(String, String)>, Vec<String>) {
    let app_at = root.join("src/front/app.at");
    let (multi, stores) = generate_sfcs_with_lane_product_stores(
        APP,
        &app_at.to_string_lossy(),
        "@/a2x_rt.mjs",
        "@/a2x_rt.mjs",
    )
    .expect("lane products");
    (
        stores.into_iter().map(|s| (s.name, s.code)).collect(),
        multi.widgets.iter().map(|w| w.name.clone()).collect(),
    )
}

#[test]
fn plan110_store_wires_the_back_stream_consumed_by_its_variant_handlers() {
    let root = project("wired", Some(STREAM_API));
    let (stores, widgets) = lanes(&root);
    std::fs::remove_dir_all(&root).ok();

    assert_eq!(widgets, vec!["App".to_string()]);
    let code = &stores.iter().find(|(name, _)| name == "ChatStore").expect("store composable").1;
    assert!(code.contains("new EventSource('/api/stream')"), "SSE endpoint wired:\n{code}");
    assert!(
        code.contains("data.event === 'NewMessage') NewMessage(data)"),
        "NewMessage variant dispatches into the store handler:\n{code}"
    );
    assert!(
        code.contains("data.event === 'Typing') Typing(data)"),
        "Typing variant dispatches into the store handler:\n{code}"
    );
    assert!(code.contains("__autoOnCtxDispose"), "connection is owned by the App context:\n{code}");
}

#[test]
fn plan110_store_without_matching_variant_handlers_stays_unwired() {
    let root = project("unwired", Some(STREAM_API));
    // 同一后端端点，但 store 的 handler 名与端点变体无关。
    let unrelated = APP
        .replace("msg { NewMessage(Message), Typing(TypingEvent) }", "msg { Ping, Pong }")
        .replace(".NewMessage(msg) -> {", ".Ping -> {")
        .replace(".Typing(evt) -> {", ".Pong -> {");
    let app_at = root.join("src/front/app.at");
    let (_multi, stores) = generate_sfcs_with_lane_product_stores(
        &unrelated,
        &app_at.to_string_lossy(),
        "@/a2x_rt.mjs",
        "@/a2x_rt.mjs",
    )
    .expect("lane products");
    std::fs::remove_dir_all(&root).ok();
    let code = &stores.iter().find(|s| s.name == "ChatStore").expect("store composable").code;
    assert!(!code.contains("EventSource"), "no handler consumes the stream → no subscription:\n{code}");
}

#[test]
fn plan110_store_without_a_back_stream_stays_unwired() {
    let root = project("noapi", None);
    let (stores, _) = lanes(&root);
    std::fs::remove_dir_all(&root).ok();
    let code = &stores.iter().find(|(name, _)| name == "ChatStore").expect("store composable").1;
    assert!(!code.contains("EventSource"), "no back/api.at → no subscription:\n{code}");
}
