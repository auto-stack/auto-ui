//! Cross-platform PLAN-185 probe. Its generated Cargo build is preparation;
//! the assertions exercise the actual checked desktop session.
#![cfg(feature = "ace-bridge")]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use auto_ui_runtime::native_proxy::{
    native_json_for_tests, open_checked_file_session, register_checked_rust_backend, SessionSpec,
};
use auto_web::api_gen::prepare_merged_backend;
use auto_web::http_file_service::{FileReply, FileReplyBody};
use futures::StreamExt;

fn main() {
    let preparation = Instant::now();
    let root = tempfile::tempdir().unwrap();
    let project = root.path();
    let back = project.join("src/back");
    let objects = project.join("objects");
    let staging = project.join("staging");
    for path in [&back, &objects, &staging] {
        std::fs::create_dir_all(path).unwrap();
    }
    std::fs::write(
        project.join("pac.at"),
        "name: \"merged-probe\"\napi: \"rust\"\n",
    )
    .unwrap();
    let original = [0, 0xff, 0x80, 0x0a];
    let file_root = serde_json::to_string(&objects).unwrap();
    let staging_root = serde_json::to_string(&staging).unwrap();
    let upload =
        serde_json::to_string(r#"{"mode":"raw","raw_content_types":["application/octet-stream"]}"#)
            .unwrap();
    let download = serde_json::to_string(
        r#"{"content_type":"application/octet-stream","etag":"\"fixture\""}"#,
    )
    .unwrap();
    let source = format!(
        r#"
use auto.env
use auto.json
use auto.sqlite
use auto.time
use auto.http
use fixture_ops
pub type Environment = {{ value: str }}
#[api(method = "GET", path = "/api/env")]
pub fn environment() Environment {{
    env.set("AUTO_PLAN_185_PROBE_ONLY", "checked")
    var value str = env.get("AUTO_PLAN_185_PROBE_ONLY")
    return Environment {{ value: value }}
}}
#[api(method = "GET", path = "/api/json")]
pub fn bool_value(raw str) int {{
    var value = json.parse(raw)
    return json.as_bool(json.get(value, "value"))
}}
#[api(method = "GET", path = "/api/sql")]
pub fn sql(path str) int {{
    var a SqliteDb = sqlite.open(path)
    var b SqliteDb = sqlite.open(path)
    a.exec("CREATE TABLE records(value INTEGER)")
    a.exec("BEGIN")
    if a.exec("INSERT INTO records VALUES (7)") != 1 {{ return 1 }}
    var rows List<List<str>> = a.query("SELECT value FROM records")
    if rows.len() != 1 {{ return 2 }}
    var before List<List<str>> = b.query("SELECT value FROM records")
    if before.len() != 0 {{ return 3 }}
    a.exec("ROLLBACK")
    var after List<List<str>> = a.query("SELECT value FROM records")
    if after.len() != 0 {{ return 4 }}
    if a.exec("INVALID SQL") != -1 {{ return 5 }}
    if sqlite.last_error() == "" {{ return 6 }}
    return 0
}}
#[api(method = "GET", path = "/api/time")]
pub fn milliseconds() int {{ return time.now_ms() }}
#[api(method = "GET", path = "/api/outbound")]
pub fn outbound(url str) int {{
    return fixture_ops.send(url)
}}
#[api(method = "POST", path = "/api/uploads")]
pub fn upload(req UploadRequest) ~UploadReceipt {{
    var session UploadSession = http.upload_receive(req, {file_root}, {staging_root}, {upload})
    return http.upload_commit(session, "data.bin")
}}
#[api(method = "GET", path = "/api/file/:name")]
pub fn file(name str) FileResponse {{
    return http.file_response({file_root}, name, {download})
}}
"#
    );
    std::fs::write(
        back.join("fixture_ops.at"),
        r#"
use auto.http
pub fn send(url str) int {
    var response str = http.post_bearer(url, "probe", "fixture-bearer")
    var code int = http.last_status()
    if response != "ok" {
        return 0
    }
    return code
}
"#,
    )
    .unwrap();
    let api = back.join("api.at");
    let initial = source.replace("\"checked\"", "\"older-service\"");
    assert_ne!(initial, source);
    std::fs::write(&api, initial).unwrap();
    auto_web::generate_api(project, "rust").expect("separately generated HTTP backend");
    assert!(auto_web::backend_generation_is_fresh(project));
    std::fs::write(&api, &source).unwrap();
    let artifact = prepare_merged_backend(project).expect("strictly generated merged backend");
    println!("preparation_seconds={:.3}", preparation.elapsed().as_secs_f64());
    let verification = Instant::now();
    assert!(
        !auto_web::backend_generation_is_fresh(project),
        "a checked library receipt must not allow HTTP reuse"
    );
    let registration = register_checked_rust_backend(&api, artifact).unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "plan185-probe".into(),
        back_entry: api.clone(),
    })
    .unwrap();
    assert!(session.base_url().starts_with("http://127.0.0.1:0/"));
    let request =
        |path: &str| native_json_for_tests(&session, "auto.http.get-json.v1", path, None).unwrap();
    assert_eq!(request("/api/env"), r#"{"value":"checked"}"#);
    assert_eq!(request(r#"/api/json?{"raw":"{\"value\":true}"}"#), "1");
    assert_eq!(request(r#"/api/json?{"raw":"{\"value\":false}"}"#), "0");
    let path = serde_json::json!({"path": project.join("probe.db")});
    assert_eq!(request(&format!("/api/sql?{path}")), "0");
    let clock: u128 = request("/api/time").parse().unwrap();
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    assert!(
        timestamp.abs_diff(clock) < 30_000,
        "epoch milliseconds: {clock}"
    );

    let (status, _) = session
        .native_upload(
            "POST",
            "/api/uploads",
            vec![
                ("content-type".into(), "application/octet-stream".into()),
                ("content-length".into(), original.len().to_string()),
            ],
            original.to_vec(),
        )
        .unwrap();
    assert_eq!(status, 201);
    assert_eq!(std::fs::read(objects.join("data.bin")).unwrap(), original);

    let FileReply { status, body, .. } = session
        .native_file(
            "GET",
            "/api/file/data.bin",
            vec![("range".into(), "bytes=1-2".into())],
        )
        .unwrap();
    let FileReplyBody::Stream(mut stream) = body else {
        panic!("expected bounded file stream")
    };
    let bytes = futures::executor::block_on(async {
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            bytes.extend_from_slice(&chunk.unwrap());
        }
        bytes
    });
    assert_eq!(status, 206);
    assert_eq!(bytes, original[1..3]);
    let head = session
        .native_file("HEAD", "/api/file/data.bin", Vec::new())
        .unwrap();
    assert_eq!(head.status, 200);
    assert!(matches!(head.body, FileReplyBody::None));
    assert!(head
        .headers
        .iter()
        .any(|(name, value)| { name.eq_ignore_ascii_case("content-length") && value == "4" }));

    // This explicitly supplied peer is the test's only TCP listener.
    let peer = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = peer.local_addr().unwrap();
    let reply = std::thread::spawn(move || {
        let (mut stream, _) = peer.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0; 1];
            stream.read_exact(&mut byte).unwrap();
            head.push(byte[0]);
        }
        let head = String::from_utf8(head).unwrap().to_ascii_lowercase();
        assert!(head.contains("authorization: bearer fixture-bearer\r\n"));
        let mut body = [0; 5];
        stream.read_exact(&mut body).unwrap();
        assert_eq!(&body, b"probe");
        stream
            .write_all(b"HTTP/1.1 202 Accepted\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .unwrap();
    });
    assert_eq!(
        request(&format!("/api/outbound?url=http://{address}/probe")),
        "202"
    );
    reply.join().unwrap();
    session.close().unwrap().join().unwrap();
    drop(registration);

    // A retired or unbound API is rejected by the production preparation entry.
    std::fs::write(
        &api,
        source.replace("use auto.env", "use auto.no_such_module"),
    )
    .unwrap();
    assert!(prepare_merged_backend(project).is_err());

    std::fs::write(
        &api,
        r#"pub type Message = { id: int, text: str }

#[api(method = "GET", path = "/api/stream")]
pub fn stream() ~Stream<Message> {
    return bus.subscribe()
}
"#,
    )
    .unwrap();
    let stream_error = prepare_merged_backend(project)
        .err()
        .expect("stream must be refused during preparation");
    assert!(
        stream_error
            .to_string()
            .contains("does not support streaming endpoint GET /api/stream"),
        "{stream_error}"
    );
    println!("verification_seconds={:.3}", verification.elapsed().as_secs_f64());
    println!("merged native requests passed: env, JSON, two SQLite connections and rollback, epoch, outbound HTTP, upload, Range, HEAD, invalid assembly, stream refusal at preparation, and refusal to reuse an HTTP service with a merged receipt");
}
