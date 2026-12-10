#![cfg(feature = "ace-bridge")]

use auto_ui_runtime::native_proxy::{
    native_json_for_tests, open_checked_file_session, start, BackProxyConfig, SessionSpec,
};

#[test]
fn api_functions_run_on_av_through_both_transports() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(
        temp.path().join("logic.at"),
        "pub fn inc(n int) int { return n + 1 }\n",
    )
    .unwrap();
    std::fs::write(
        &api,
        r#"
use logic
#[api(method = "GET", path = "/api/inc")]
pub fn inc(n int) int { return logic.inc(n) }
#[api(method = "POST", path = "/api/join")]
pub fn join(left str, right str) str { return left + right }
#[api(method = "GET", path = "/api/chunk")]
pub fn chunk(path str) str { return File.read_text_range(path, 0, 5) }
pub type Job = {
    label: str
    amount: int
}
#[api(method = "POST", path = "/api/job")]
pub fn job(job_info Job) int { return job_info.amount }
"#,
    )
    .unwrap();
    let spec = SessionSpec {
        app_id: "av-test".into(),
        back_entry: api,
    };
    let merged = open_checked_file_session(spec.clone()).unwrap();
    assert_eq!(
        native_json_for_tests(&merged, "auto.http.get-json.v1", "/api/inc?n=41", None).unwrap(),
        "42"
    );
    assert_eq!(
        native_json_for_tests(
            &merged,
            "auto.http.post-json.v1",
            "/api/join",
            Some(r#"{"right":"b","left":"a"}"#)
        )
        .unwrap(),
        r#""ab""#
    );
    assert!(
        native_json_for_tests(&merged, "auto.http.get-json.v1", "/api/inc", None)
            .unwrap_err()
            .contains("HTTP 400")
    );
    assert_eq!(
        native_json_for_tests(
            &merged,
            "auto.http.post-json.v1",
            "/api/job",
            Some(r#"{"job_info":{"label":"项目","amount":23}}"#)
        )
        .unwrap(),
        "23"
    );

    let path = temp.path().join("text.txt");
    std::fs::write(&path, "hello world").unwrap();
    let target = format!(
        "/api/chunk?path={}",
        urlencoding::encode(&path.to_string_lossy())
    );
    let reply = native_json_for_tests(&merged, "auto.http.get-json.v1", &target, None).unwrap();
    let chunk: String = serde_json::from_str(&reply).unwrap();
    let chunk: serde_json::Value = serde_json::from_str(&chunk).unwrap();
    assert_eq!(chunk["text"], "hello");
    assert_eq!(chunk["next_offset"], 5);

    let proxy = start(BackProxyConfig {
        sessions: vec![spec],
        ..Default::default()
    })
    .unwrap();
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .build()
        .unwrap();
    let base = proxy.base_url_for("av-test");
    assert_eq!(
        client
            .get(format!("{base}/api/inc?n=9"))
            .send()
            .unwrap()
            .text()
            .unwrap(),
        "10"
    );
    assert_eq!(
        client
            .get(format!("{base}{target}"))
            .send()
            .unwrap()
            .text()
            .unwrap(),
        reply
    );
    proxy.remove_app("av-test").unwrap().join().unwrap();
}
