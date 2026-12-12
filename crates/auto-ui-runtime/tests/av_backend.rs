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

#[test]
fn external_bridge_dispatches_host_calls_without_compiling_legacy_bodies() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    // Uncompilable legacy ACE body must not break external-bridge startup because
    // only ApiExtractor routes are parsed.
    std::fs::write(
        &api,
        r#"
#[api(method = "GET", path = "/api/fetchModulesRaw")]
pub fn fetchModulesRaw() str {
    let t = http.get_json("http://127.0.0.1:17701/api/modules")
    return t
}
#[api(method = "GET", path = "/api/unregistered")]
pub fn unregistered() str {
    return ""
}
"#,
    )
    .unwrap();
    let spec = SessionSpec {
        app_id: "ext-test".into(),
        back_entry: api,
    };
    fn mock_has(name: &str) -> bool {
        name == "fetchModulesRaw"
    }
    fn mock_call(name: &str, args: &str) -> Result<String, String> {
        Ok(format!(r#"{{"called":"{name}","args":{args}}}"#))
    }
    let handle =
        auto_ui_runtime::native_proxy::spawn_external_bridge_for_tests(&spec, mock_has, mock_call)
            .expect("external bridge spawns");
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    handle.send_for_tests("GET", "/api/fetchModulesRaw", reply_tx);
    let reply = reply_rx.recv().unwrap();
    assert_eq!(reply, (200, r#"{"called":"fetchModulesRaw","args":{}}"#.to_string()));
    let (reply_tx2, reply_rx2) = std::sync::mpsc::channel();
    handle.send_for_tests("GET", "/api/unregistered", reply_tx2);
    let (status2, _) = reply_rx2.recv().unwrap();
    assert_eq!(status2, 404);
}

#[test]
fn external_bridge_falls_back_to_av_and_binds_meta_str() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(
        &api,
        r#"
#[api(method = "GET", path = "/api/overridden")]
pub fn overridden() str {
    return "from-av"
}
#[api(method = "GET", path = "/api/local")]
pub fn local_helper() str {
    return "from-av-helper"
}
#[api(method = "GET", path = "/api/meta_echo")]
pub fn meta_echo(meta str) int {
    return meta.len()
}
"#,
    )
    .unwrap();
    let spec = SessionSpec {
        app_id: "hybrid-test".into(),
        back_entry: api,
    };
    fn mock_has(name: &str) -> bool {
        name == "overridden"
    }
    fn mock_call(name: &str, _args: &str) -> Result<String, String> {
        Ok(format!(r#"{{"cdylib":"{name}"}}"#))
    }
    let handle =
        auto_ui_runtime::native_proxy::spawn_external_bridge_for_tests(&spec, mock_has, mock_call)
            .expect("hybrid external bridge spawns");

    let (tx1, rx1) = std::sync::mpsc::channel();
    handle.send_for_tests("GET", "/api/overridden", tx1);
    assert_eq!(rx1.recv().unwrap(), (200, r#"{"cdylib":"overridden"}"#.to_string()));

    let (tx2, rx2) = std::sync::mpsc::channel();
    handle.send_for_tests("GET", "/api/local", tx2);
    assert_eq!(rx2.recv().unwrap(), (200, r#""from-av-helper""#.to_string()));

    let (tx3, rx3) = std::sync::mpsc::channel();
    handle.send_for_tests("GET", "/api/meta_echo", tx3);
    assert_eq!(rx3.recv().unwrap(), (200, "2".to_string()));

    let merged = open_checked_file_session(spec).unwrap();
    let meta_len = native_json_for_tests(&merged, "auto.http.get-json.v1", "/api/meta_echo", None)
        .expect("meta str default {} compiles and runs");
    assert_eq!(meta_len, "2");
}

#[test]
fn all_12_demo_backends_load_on_av() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join("ui");
    let demos = [
        ("013-todo", vec!["/api/todos"]),
        ("015-notes", vec!["/api/notes"]),
        ("017-chat", vec!["/api/contacts", "/api/messages"]),
        ("018-book-reader", vec!["/api/books"]),
        ("019-video-app", vec!["/api/videos?category=All&tab=popular&q="]),
        ("021-blog-viewer", vec!["/api/posts?category=All"]),
        ("022-kanban", vec!["/api/cards"]),
        ("023-realworld", vec!["/api/user", "/api/articles"]),
        ("025-sys-monitor", vec![]),
        ("027-file-manager", vec![]),
        ("029-photo-gallery", vec![]),
        ("031-image-viewer", vec![]),
    ];
    let mut failures = Vec::new();
    for (demo, routes) in demos {
        let back_entry = root.join(demo).join("src").join("back").join("api.at");
        let spec = SessionSpec {
            app_id: format!("test-{demo}"),
            back_entry,
        };
        match open_checked_file_session(spec) {
            Ok(session) => {
                for route in routes {
                    match native_json_for_tests(&session, "auto.http.get-json.v1", route, None) {
                        Ok(body) if !body.trim().is_empty() => {}
                        Ok(body) => failures.push(format!("{demo} {route}: empty JSON `{body}`")),
                        Err(err) => failures.push(format!("{demo} {route}: {err}")),
                    }
                }
            }
            Err(err) => failures.push(format!("{demo}: {err}")),
        }
    }
    assert!(
        failures.is_empty(),
        "demo backends failed to load or dispatch:\n{}",
        failures.join("\n")
    );
}

#[test]
fn merged_av_upload_dispatch_preserves_binary_body_and_status() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("objects");
    let staging = temp.path().join("staging");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&staging).unwrap();
    let api = temp.path().join("api.at");
    let root_literal = serde_json::to_string(&root).unwrap();
    let staging_literal = serde_json::to_string(&staging).unwrap();
    let options = serde_json::to_string(
        r#"{"mode":"raw","raw_content_types":["application/octet-stream"]}"#,
    )
    .unwrap();
    let multipart_options = serde_json::to_string(r#"{"mode":"multipart"}"#).unwrap();
    std::fs::write(
        &api,
        format!(
            r#"
#[api(method = "POST", path = "/api/upload/:name")]
pub fn save(name str, request UploadRequest) ~UploadReceipt {{
var session UploadSession = http.upload_receive(request, {root_literal}, {staging_literal}, {options})
var metadata str = http.upload_metadata(session)
    var state str = json.object_text(metadata, "state", "")
if state == "failed" {{
    return http.upload_reject(session, 0, "")
}}
return http.upload_commit(session, name)
}}
#[api(method = "POST", path = "/api/upload-form")]
pub fn save_form(request UploadRequest) ~UploadReceipt {{
    var session UploadSession = http.upload_receive(request, {root_literal}, {staging_literal}, {multipart_options})
    return http.upload_commit(session, "form.bin")
}}
#[api(method = "GET", path = "/api/value")]
pub fn value() int {{ return 42 }}
"#,
        ),
    )
    .unwrap();
    let spec = SessionSpec {
        app_id: "av-upload-probe".into(),
        back_entry: api,
    };
    let session = open_checked_file_session(spec).expect("checked in-process AV worker");
    assert!(session.base_url().starts_with("http://127.0.0.1:0/"));
    let send = |path: &str, content_type: &str, body: &[u8]| {
        let (status, body) = session
            .native_upload(
                "POST",
                path,
                vec![
                    ("content-type".into(), content_type.into()),
                    ("content-length".into(), body.len().to_string()),
                ],
                body.to_vec(),
            )
            .unwrap();
        (status, serde_json::from_slice::<serde_json::Value>(&body).unwrap())
    };
    let bytes = [0, 0xff, 0x80, 0x0a];
    let (status, receipt) = send("/api/upload/example.bin", "application/octet-stream", &bytes);
    assert_eq!(status, 201, "{receipt}");
    assert_eq!(receipt["path"], "example.bin");
    assert_eq!(std::fs::read(root.join("example.bin")).unwrap(), bytes);

    let (status, receipt) = send("/api/upload/example.bin", "application/octet-stream", b"changed");
    assert_eq!(status, 409, "{receipt}");
    assert_eq!(std::fs::read(root.join("example.bin")).unwrap(), bytes);

    let (status, receipt) = send("/api/upload/invalid.bin", "text/plain", b"unexpected");
    assert_eq!(status, 415, "{receipt}");
    assert!(!root.join("invalid.bin").exists());
    // This exercises the upload contract above the checked JSON proxy limit.
    let file = vec![0xA7; 17 * 1024 * 1024];
    let mut multipart = b"--upload-test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"form.bin\"\r\n\r\n".to_vec();
    multipart.extend_from_slice(&file);
    multipart.extend_from_slice(b"\r\n--upload-test--\r\n");
    let (status, receipt) = send("/api/upload-form", "multipart/form-data; boundary=upload-test", &multipart);
    assert_eq!(status, 201, "{receipt}");
    assert_eq!(std::fs::read(root.join("form.bin")).unwrap(), file);
    let cleanup_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while staging.read_dir().unwrap().next().is_some() {
        assert!(
            std::time::Instant::now() < cleanup_deadline,
            "terminal upload left a staging file"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        native_json_for_tests(&session, "auto.http.get-json.v1", "/api/value", None).unwrap(),
        "42"
    );
    session.close().unwrap().join().unwrap();
}

#[test]
fn merged_av_file_dispatch_serves_bytes_ranges_and_conditions() {
    use auto_web::http_file_service::{FileReply, FileReplyBody};
    use futures::StreamExt;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("objects");
    std::fs::create_dir(&root).unwrap();
    let bytes: Vec<u8> = (0..262_144u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(root.join("data.bin"), &bytes).unwrap();
    let api = temp.path().join("api.at");
    let root_literal = serde_json::to_string(&root).unwrap();
    let options = serde_json::to_string(
        r#"{"content_type":"application/octet-stream","disposition":"attachment","download_name":"附件.bin","etag":"\"fixture-v1\""}"#,
    ).unwrap();
    std::fs::write(&api, format!(r#"
#[api(method = "GET", path = "/api/file/:name")]
pub fn data(name str) FileResponse {{
    return http.file_response({root_literal}, name, {options})
}}
#[api(method = "GET", path = "/api/value")]
pub fn value() int {{ return 42 }}
"#)).unwrap();

    let session = open_checked_file_session(SessionSpec {
        app_id: "av-file-probe".into(),
        back_entry: api,
    }).expect("checked in-process AV worker");
    assert!(session.base_url().starts_with("http://127.0.0.1:0/"));
    let read = |method: &str, path: &str, headers: &[(&str, &str)]| {
        let headers = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        session.native_file(method, path, headers).unwrap()
    };
    fn header<'a>(reply: &'a FileReply, name: &str) -> &'a str {
        reply.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
            .unwrap_or_else(|| panic!("missing {name} in {:?}", reply.headers))
    }
    fn content(reply: FileReply) -> Vec<u8> {
        let FileReplyBody::Stream(mut stream) = reply.body else { panic!("expected file stream") };
        futures::executor::block_on(async {
            let mut bytes = Vec::new();
            while let Some(chunk) = stream.next().await {
                bytes.extend(chunk.unwrap());
            }
            bytes
        })
    }
    let path = "/api/file/data.bin";
    let full = read("GET", path, &[]);
    assert_eq!(full.status, 200);
    assert_eq!(header(&full, "Content-Length"), bytes.len().to_string());
    assert_eq!(header(&full, "Content-Type"), "application/octet-stream");
    assert!(header(&full, "Content-Disposition").contains("filename*=UTF-8''%E9%99%84%E4%BB%B6.bin"));
    let etag = header(&full, "ETag").to_owned();
    assert_eq!(content(full), bytes);
    let head = read("HEAD", path, &[]);
    assert_eq!(head.status, 200);
    assert_eq!(header(&head, "Content-Length"), bytes.len().to_string());
    assert!(matches!(head.body, FileReplyBody::None));

    let partial = read("GET", path, &[("Range", "bytes=1-3")]);
    assert_eq!(partial.status, 206);
    assert_eq!(header(&partial, "Content-Range"), "bytes 1-3/262144");
    assert_eq!(content(partial), bytes[1..4]);
    let invalid_range = read("GET", path, &[("Range", "bytes=999999-")]);
    assert_eq!(invalid_range.status, 416);
    assert!(matches!(invalid_range.body, FileReplyBody::None));
    let cached = read("GET", path, &[("If-None-Match", &etag)]);
    assert_eq!(cached.status, 304);
    assert!(matches!(cached.body, FileReplyBody::None));
    let missing_get = read("GET", "/api/file/missing.bin", &[]);
    assert_eq!(missing_get.status, 404);
    assert!(matches!(missing_get.body, FileReplyBody::Inline(_)));
    let missing = read("HEAD", "/api/file/missing.bin", &[]);
    assert_eq!(missing.status, 404);
    assert!(matches!(missing.body, FileReplyBody::None));

    drop(read("GET", path, &[]));
    assert_eq!(content(read("GET", path, &[])), bytes);
    assert_eq!(
        native_json_for_tests(&session, "auto.http.get-json.v1", "/api/value", None).unwrap(),
        "42"
    );
}

#[test]
fn merged_av_file_dispatch_rejects_wrong_method() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(&api, r#"
#[api(method = "POST", path = "/api/file")]
pub fn file() FileResponse {
    return http.file_response("objects", "data.bin", "{}")
}
"#).unwrap();
    let error = match open_checked_file_session(SessionSpec {
        app_id: "av-file-invalid-method".into(),
        back_entry: api,
    }) {
        Ok(_) => panic!("file response route accepted POST"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("file responses require GET/HEAD"), "{error}");
}

#[test]
fn merged_av_void_guard_returns_before_following_statement() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(&api, r#"
fn check(n int) {
    if n == 0 {
        return
    }
    let divided = 12 / n
}
#[api(method = "GET", path = "/api/guard")]
pub fn guard(n int) int {
    check(n)
    return 42
}
"#).unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "av-void-guard".into(),
        back_entry: api,
    }).expect("checked in-process AV worker");
    for path in ["/api/guard?n=0", "/api/guard?n=2"] {
        assert_eq!(
            native_json_for_tests(&session, "auto.http.get-json.v1", path, None).unwrap(),
            "42"
        );
    }
}

#[test]
fn merged_av_list_types_keep_contextual_text_parameter() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(&api, r#"
fn split(tag str) List<str> {
    var entries List<str> = List<str>.new([])
    entries.push(tag)
    entries.push("fixed")
    return entries
}
fn count(entries List<str>) int {
    return entries.len()
}
#[api(method = "GET", path = "/api/list")]
pub fn list_count(label str) int {
    return count(split(label))
}
"#).unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "av-list-types".into(),
        back_entry: api,
    }).expect("checked in-process AV worker");
    assert_eq!(
        native_json_for_tests(&session, "auto.http.get-json.v1", "/api/list?label=tag", None).unwrap(),
        "2"
    );
}

#[test]
fn merged_av_multiline_text_keeps_original_line_endings() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    let source = concat!(
        "#[api(method = \"GET\", path = \"/api/text\")]\n",
        "pub fn text() str {\n",
        "    return \"第一行\n第二行\r\n第三行\"\n",
        "}\n",
    );
    std::fs::write(&api, source).unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "av-multiline-probe".into(),
        back_entry: api,
    }).expect("checked in-process AV worker");
    let reply = native_json_for_tests(&session, "auto.http.get-json.v1", "/api/text", None).unwrap();
    assert_eq!(serde_json::from_str::<String>(&reply).unwrap(), "第一行\n第二行\r\n第三行");
}

#[test]
fn checked_backend_preserves_bound_http_and_fs_receivers() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(
        temp.path().join("http.at"),
        "pub fn get(label str) str { return \"module:\" + label }\n",
    )
    .unwrap();
    std::fs::write(
        temp.path().join("helper.at"),
        r#"pub fn write(path str, value str) str { return path + ":" + value }"#,
    )
    .unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(
        &api,
        r#"
use helper as fs

type Client {
    marker int
    fn get(path str) str { return path + .marker.str() }
}

#[api(method = "GET", path = "/api/probe")]
pub fn probe() str {
    let direct = http.get("direct")
    let aliased = fs.write("sample", "content")
    let http = Client { marker: 42 }
    return direct + "," + aliased + "," + http.get("local")
}
"#,
    )
    .unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "bound-backend-receivers".into(),
        back_entry: api,
    })
    .unwrap();
    let reply = native_json_for_tests(&session, "auto.http.get-json.v1", "/api/probe", None).unwrap();
    assert_eq!(reply, r#""module:direct,sample:content,local42""#);
}

#[test]
fn checked_backend_supports_legacy_json_file_and_env_operations() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(
        &api,
        r#"
use auto.env: get
#[api(method = "GET", path = "/api/probe")]
pub fn probe(path str) str {
    let raw = "{\"rows\":[\"中文\",7]}"
    let rows = json.get(raw, "rows")
    if json.type_of(rows) != "array" || json.len(rows) != 2 { return "bad array" }
    if json.get_at(rows, -1) != "null" { return "bad index" }
    if get("PATH") == "" { return "missing PATH" }
    if !fs.write(path, json.get_at(rows, 0)) { return "write failed" }
    return fs.read_text(path)
}
"#,
    )
    .unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "legacy-operations".into(),
        back_entry: api,
    })
    .unwrap();
    let output = temp.path().join("payload.json");
    let target = format!("/api/probe?path={}", urlencoding::encode(&output.to_string_lossy()));
    let reply = native_json_for_tests(&session, "auto.http.get-json.v1", &target, None).unwrap();
    let body: String = serde_json::from_str(&reply).unwrap();
    assert_eq!(body, r#""中文""#);
    assert_eq!(std::fs::read_to_string(output).unwrap(), body);
}

#[test]
fn checked_backend_legacy_http_keeps_status_and_body() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(
        &api,
        r#"
#[api(method = "GET", path = "/api/proxy")]
pub fn proxy(url str) str {
    let upstream = http.get(url)
    if upstream.status() == 418 {
        return upstream.body()
    }
    return "unexpected status"
}
"#,
    )
    .unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "legacy-http".into(),
        back_entry: api,
    })
    .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/probe", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "upstream request did not arrive");
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("accept: {error}"),
            }
        };
        socket.set_nonblocking(false).unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut reader = BufReader::new(&mut socket);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("GET /probe HTTP/"));
        while line != "\r\n" {
            line.clear();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        }
        // Longer than the AV slice budget. It must suspend rather than
        // spend that budget waiting for the upstream response.
        std::thread::sleep(Duration::from_millis(2200));
        socket
            .write_all(b"HTTP/1.1 418 I'm a Teapot\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbody")
            .unwrap();
    });

    let target = format!("/api/proxy?url={}", urlencoding::encode(&url));
    let reply = native_json_for_tests(&session, "auto.http.get-json.v1", &target, None);
    server.join().unwrap();
    assert_eq!(reply.unwrap(), r#""body""#);
}

#[test]
fn merged_av_upload_dispatch_preserves_binary_body_and_status() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("objects");
    let staging = temp.path().join("staging");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&staging).unwrap();
    let api = temp.path().join("api.at");
    let root_literal = serde_json::to_string(&root).unwrap();
    let staging_literal = serde_json::to_string(&staging).unwrap();
    let options = serde_json::to_string(
        r#"{"mode":"raw","raw_content_types":["application/octet-stream"]}"#,
    )
    .unwrap();
    let multipart_options = serde_json::to_string(r#"{"mode":"multipart"}"#).unwrap();
    std::fs::write(
        &api,
        format!(
            r#"
#[api(method = "POST", path = "/api/upload/:name")]
pub fn save(name str, request UploadRequest) ~UploadReceipt {{
var session UploadSession = http.upload_receive(request, {root_literal}, {staging_literal}, {options})
var metadata str = http.upload_metadata(session)
    var state str = json.object_text(metadata, "state", "")
if state == "failed" {{
    return http.upload_reject(session, 0, "")
}}
return http.upload_commit(session, name)
}}
#[api(method = "POST", path = "/api/upload-form")]
pub fn save_form(request UploadRequest) ~UploadReceipt {{
    var session UploadSession = http.upload_receive(request, {root_literal}, {staging_literal}, {multipart_options})
    return http.upload_commit(session, "form.bin")
}}
#[api(method = "GET", path = "/api/value")]
pub fn value() int {{ return 42 }}
"#,
        ),
    )
    .unwrap();
    let spec = SessionSpec {
        app_id: "av-upload-probe".into(),
        back_entry: api,
    };
    let session = open_checked_file_session(spec).expect("checked in-process AV worker");
    assert!(session.base_url().starts_with("http://127.0.0.1:0/"));
    let send = |path: &str, content_type: &str, body: &[u8]| {
        let (status, body) = session
            .native_upload(
                "POST",
                path,
                vec![
                    ("content-type".into(), content_type.into()),
                    ("content-length".into(), body.len().to_string()),
                ],
                body.to_vec(),
            )
            .unwrap();
        (status, serde_json::from_slice::<serde_json::Value>(&body).unwrap())
    };
    let bytes = [0, 0xff, 0x80, 0x0a];
    let (status, receipt) = send("/api/upload/example.bin", "application/octet-stream", &bytes);
    assert_eq!(status, 201, "{receipt}");
    assert_eq!(receipt["path"], "example.bin");
    assert_eq!(std::fs::read(root.join("example.bin")).unwrap(), bytes);

    let (status, receipt) = send("/api/upload/example.bin", "application/octet-stream", b"changed");
    assert_eq!(status, 409, "{receipt}");
    assert_eq!(std::fs::read(root.join("example.bin")).unwrap(), bytes);

    let (status, receipt) = send("/api/upload/invalid.bin", "text/plain", b"unexpected");
    assert_eq!(status, 415, "{receipt}");
    assert!(!root.join("invalid.bin").exists());
    // This exercises the upload contract above the checked JSON proxy limit.
    let file = vec![0xA7; 17 * 1024 * 1024];
    let mut multipart = b"--upload-test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"form.bin\"\r\n\r\n".to_vec();
    multipart.extend_from_slice(&file);
    multipart.extend_from_slice(b"\r\n--upload-test--\r\n");
    let (status, receipt) = send("/api/upload-form", "multipart/form-data; boundary=upload-test", &multipart);
    assert_eq!(status, 201, "{receipt}");
    assert_eq!(std::fs::read(root.join("form.bin")).unwrap(), file);
    let cleanup_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while staging.read_dir().unwrap().next().is_some() {
        assert!(
            std::time::Instant::now() < cleanup_deadline,
            "terminal upload left a staging file"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        native_json_for_tests(&session, "auto.http.get-json.v1", "/api/value", None).unwrap(),
        "42"
    );
    session.close().unwrap().join().unwrap();
}

#[test]
fn merged_av_file_dispatch_serves_bytes_ranges_and_conditions() {
    use auto_web::http_file_service::{FileReply, FileReplyBody};
    use futures::StreamExt;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("objects");
    std::fs::create_dir(&root).unwrap();
    let bytes: Vec<u8> = (0..262_144u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(root.join("data.bin"), &bytes).unwrap();
    let api = temp.path().join("api.at");
    let root_literal = serde_json::to_string(&root).unwrap();
    let options = serde_json::to_string(
        r#"{"content_type":"application/octet-stream","disposition":"attachment","download_name":"附件.bin","etag":"\"fixture-v1\""}"#,
    ).unwrap();
    std::fs::write(&api, format!(r#"
#[api(method = "GET", path = "/api/file/:name")]
pub fn data(name str) FileResponse {{
    return http.file_response({root_literal}, name, {options})
}}
#[api(method = "GET", path = "/api/value")]
pub fn value() int {{ return 42 }}
"#)).unwrap();

    let session = open_checked_file_session(SessionSpec {
        app_id: "av-file-probe".into(),
        back_entry: api,
    }).expect("checked in-process AV worker");
    assert!(session.base_url().starts_with("http://127.0.0.1:0/"));
    let read = |method: &str, path: &str, headers: &[(&str, &str)]| {
        let headers = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        session.native_file(method, path, headers).unwrap()
    };
    fn header<'a>(reply: &'a FileReply, name: &str) -> &'a str {
        reply.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
            .unwrap_or_else(|| panic!("missing {name} in {:?}", reply.headers))
    }
    fn content(reply: FileReply) -> Vec<u8> {
        let FileReplyBody::Stream(mut stream) = reply.body else { panic!("expected file stream") };
        futures::executor::block_on(async {
            let mut bytes = Vec::new();
            while let Some(chunk) = stream.next().await {
                bytes.extend(chunk.unwrap());
            }
            bytes
        })
    }
    let path = "/api/file/data.bin";
    let full = read("GET", path, &[]);
    assert_eq!(full.status, 200);
    assert_eq!(header(&full, "Content-Length"), bytes.len().to_string());
    assert_eq!(header(&full, "Content-Type"), "application/octet-stream");
    assert!(header(&full, "Content-Disposition").contains("filename*=UTF-8''%E9%99%84%E4%BB%B6.bin"));
    let etag = header(&full, "ETag").to_owned();
    assert_eq!(content(full), bytes);
    let head = read("HEAD", path, &[]);
    assert_eq!(head.status, 200);
    assert_eq!(header(&head, "Content-Length"), bytes.len().to_string());
    assert!(matches!(head.body, FileReplyBody::None));

    let partial = read("GET", path, &[("Range", "bytes=1-3")]);
    assert_eq!(partial.status, 206);
    assert_eq!(header(&partial, "Content-Range"), "bytes 1-3/262144");
    assert_eq!(content(partial), bytes[1..4]);
    let invalid_range = read("GET", path, &[("Range", "bytes=999999-")]);
    assert_eq!(invalid_range.status, 416);
    assert!(matches!(invalid_range.body, FileReplyBody::None));
    let cached = read("GET", path, &[("If-None-Match", &etag)]);
    assert_eq!(cached.status, 304);
    assert!(matches!(cached.body, FileReplyBody::None));
    let missing_get = read("GET", "/api/file/missing.bin", &[]);
    assert_eq!(missing_get.status, 404);
    assert!(matches!(missing_get.body, FileReplyBody::Inline(_)));
    let missing = read("HEAD", "/api/file/missing.bin", &[]);
    assert_eq!(missing.status, 404);
    assert!(matches!(missing.body, FileReplyBody::None));

    drop(read("GET", path, &[]));
    assert_eq!(content(read("GET", path, &[])), bytes);
    assert_eq!(
        native_json_for_tests(&session, "auto.http.get-json.v1", "/api/value", None).unwrap(),
        "42"
    );
}

#[test]
fn merged_av_file_dispatch_rejects_wrong_method() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(&api, r#"
#[api(method = "POST", path = "/api/file")]
pub fn file() FileResponse {
    return http.file_response("objects", "data.bin", "{}")
}
"#).unwrap();
    let error = match open_checked_file_session(SessionSpec {
        app_id: "av-file-invalid-method".into(),
        back_entry: api,
    }) {
        Ok(_) => panic!("file response route accepted POST"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("file responses require GET/HEAD"), "{error}");
}

#[test]
fn merged_av_void_guard_returns_before_following_statement() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(&api, r#"
fn check(n int) {
    if n == 0 {
        return
    }
    let divided = 12 / n
}
#[api(method = "GET", path = "/api/guard")]
pub fn guard(n int) int {
    check(n)
    return 42
}
"#).unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "av-void-guard".into(),
        back_entry: api,
    }).expect("checked in-process AV worker");
    for path in ["/api/guard?n=0", "/api/guard?n=2"] {
        assert_eq!(
            native_json_for_tests(&session, "auto.http.get-json.v1", path, None).unwrap(),
            "42"
        );
    }
}

#[test]
fn merged_av_list_types_keep_contextual_text_parameter() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    std::fs::write(&api, r#"
fn split(tag str) List<str> {
    var entries List<str> = List<str>.new([])
    entries.push(tag)
    entries.push("fixed")
    return entries
}
fn count(entries List<str>) int {
    return entries.len()
}
#[api(method = "GET", path = "/api/list")]
pub fn list_count(label str) int {
    return count(split(label))
}
"#).unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "av-list-types".into(),
        back_entry: api,
    }).expect("checked in-process AV worker");
    assert_eq!(
        native_json_for_tests(&session, "auto.http.get-json.v1", "/api/list?label=tag", None).unwrap(),
        "2"
    );
}

#[test]
fn merged_av_multiline_text_keeps_original_line_endings() {
    let temp = tempfile::tempdir().unwrap();
    let api = temp.path().join("api.at");
    let source = concat!(
        "#[api(method = \"GET\", path = \"/api/text\")]\n",
        "pub fn text() str {\n",
        "    return \"第一行\n第二行\r\n第三行\"\n",
        "}\n",
    );
    std::fs::write(&api, source).unwrap();
    let session = open_checked_file_session(SessionSpec {
        app_id: "av-multiline-probe".into(),
        back_entry: api,
    }).expect("checked in-process AV worker");
    let reply = native_json_for_tests(&session, "auto.http.get-json.v1", "/api/text", None).unwrap();
    assert_eq!(serde_json::from_str::<String>(&reply).unwrap(), "第一行\n第二行\r\n第三行");
}
