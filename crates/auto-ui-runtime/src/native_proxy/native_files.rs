//! In-process transport for checked desktop file backends and their media.

use super::{
    open_file_session, route_request, FileBackendSession, ParsedRequest, ProxyReply, ProxyShared,
    SessionSpec, MAX_BODY_BYTES,
};
use auto_host_runtime::file_session::FileSession;
use auto_media_core::image_pipeline::{parse_media_path, MediaAssetId, MediaSurfaceStatus};
use std::path::Path;
use std::sync::{Arc, LazyLock};

static NATIVE_FILES: LazyLock<Arc<ProxyShared>> =
    LazyLock::new(|| Arc::new(ProxyShared::default()));
const MEDIA_PREFIX: &str = "native-file-media:";

pub(crate) fn open(spec: &SessionSpec, source_dir: &Path) -> Result<FileBackendSession, String> {
    let access = FileSession::for_media_source(source_dir).map_err(|error| error.to_string())?;
    open_file_session(&NATIVE_FILES, 0, spec, Arc::new(access)).map_err(|error| error.to_string())
}

pub(crate) fn open_app(spec: &SessionSpec) -> Result<FileBackendSession, String> {
    let session = super::new_in_process_session(&NATIVE_FILES, &spec.app_id)
        .map_err(|error| error.to_string())?;
    let handle = match super::av_backend::merged::spawn_registered(spec)
        .map_err(|error| error.to_string())?
    {
        Some(handle) => handle,
        None => super::spawn_app_session(spec).map_err(|error| error.to_string())?,
    };
    NATIVE_FILES.sessions.lock().unwrap().insert(session.key.clone(), handle);
    Ok(session)
}

/// PLAN-146：为仅声明 `photo_root`（无 `src/back/api.at`）的受检包打开进程内照片会话——
/// 零 TCP、不孵化 VM 后端线程，`/api/photos/*` 直达已登记的受检照片服务。
pub(crate) fn open_photo_only(app_id: &str) -> Result<FileBackendSession, String> {
    super::new_in_process_session(&NATIVE_FILES, app_id).map_err(|error| error.to_string())
}

/// PLAN-1135：给受检桌面的应用身份（如 `checked-desktop`）挂上有序照片读。
/// 进程内请求的键是 `file-session-<nonce>`，到不了回环代理那条照片臂，所以
/// 查询服务按会话自己的 `app_id` 登记在这里。`base` 是响应里缩略图与原图
/// URL 的前缀，应指向真正供字节的那个代理。
pub(crate) fn add_native_photo(app_id: &str, photo_root: Option<String>, base: &str) {
    use super::ProxyShared;
    ProxyShared::register_photo(
        &NATIVE_FILES,
        super::NativePhotoApp {
            app_id: app_id.to_string(),
            photo_root,
        },
        base,
    );
}

/// Resolve URLs emitted by a registered merged gallery using its own
/// token-checked service. No listener exists on this path. A rejected token
/// is a local miss and must not fall through to a filesystem or HTTP read.
pub(crate) fn photo_image(url: &str) -> Option<std::io::Result<Vec<u8>>> {
    if !url.contains("/api/photos/") {
        return None;
    }
    let (state, kind, id) = {
        let photos = NATIVE_FILES.native_photos.lock().unwrap();
        photos.values().find_map(|state| {
            let prefix = format!("{}/apps/{}/api/photos/", state.base, state.app_id);
            let (kind, id) = url.strip_prefix(&prefix)?.split_once('/')?;
            matches!(kind, "thumb" | "full").then(|| (state.clone(), kind, id))
        })?
    };
    let (id, query) = id.split_once('?').unwrap_or((id, ""));
    let reply = if kind == "thumb" {
        let width = super::parse_query(query)
            .get("w")
            .and_then(|value| value.parse().ok())
            .unwrap_or(260);
        ProxyShared::photo_thumb(&state, id, width, false)
    } else {
        ProxyShared::photo_full(&state, id, false)
    };
    Some(match reply {
        ProxyReply::Stream { status: 200, mut reader, .. } => {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).map(|_| bytes)
        }
        _ => Err(std::io::ErrorKind::NotFound.into()),
    })
}

#[test]
fn rq_gallery_only_reads_issued_photo_urls_while_registered() {
    let tmp = tempfile::tempdir().unwrap();
    let app = "rq-photo-fixture";
    let root = tmp.path();
    image::RgbaImage::new(16, 16).save(root.join("test.png")).unwrap();
    add_native_photo(app, Some(root.to_string_lossy().into_owned()), "");
    let listing = crate::ui::photo_service::list_directory(root, "").unwrap();
    let id = &listing.images[0].id;
    let base = format!("/apps/{app}/api/photos");
    let thumb = format!("{base}/thumb/{id}");
    let full = format!("{base}/full/{id}");
    assert!(photo_image(&format!("https://example.invalid{thumb}")).is_none());
    assert!(photo_image(&format!("{base}/full/test.png")).unwrap().is_err());
    assert!(image::load_from_memory(&photo_image(&thumb).unwrap().unwrap()).is_ok());
    assert_eq!(photo_image(&full).unwrap().unwrap(), std::fs::read(root.join("test.png")).unwrap());
    remove_native_photo(app);
    assert!(photo_image(&thumb).is_none());
}

/// PLAN-146：移除受检桌面进程内共享态上该应用身份的照片登记（会话退出或失败清理）。
pub(crate) fn remove_native_photo(app_id: &str) {
    NATIVE_FILES.native_photos.lock().unwrap().remove(app_id);
}

/// PLAN-146：该应用身份是否已在受检桌面进程内共享态上登记照片服务。
pub(crate) fn has_native_photo(app_id: &str) -> bool {
    NATIVE_FILES
        .native_photos
        .lock()
        .unwrap()
        .contains_key(app_id)
}

/// PLAN-1135：该应用身份的照片查询计数。
pub(crate) fn photo_query_stats(
    app_id: &str,
) -> Option<auto_media_core::photo_service::QueryStats> {
    NATIVE_FILES.photo_query_stats(app_id)
}

impl FileBackendSession {
    pub(crate) fn file_access(&self) -> Arc<FileSession> {
        self.access.clone()
    }

    pub(crate) fn native_json(
        &self,
        verb: &str,
        target: &str,
        body: Option<&str>,
    ) -> Result<String, String> {
        let refused = || String::from("invalid checked backend request");
        let (method, path, query, body) = match verb {
            "auto.http.get.v1" | "auto.http.get-json.v1" | "auto.http.delete.v1"
                if body.is_none() =>
            {
                let (path, params) = target.split_once('?').unwrap_or((target, ""));
                let method = if verb == "auto.http.delete.v1" { "DELETE" } else { "GET" };
                let query = if params.starts_with('{') {
                    // A checked binding's arguments: a JSON object.
                    let params = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(
                        params,
                    )
                    .map_err(|_| refused())?;
                    let mut url = reqwest::Url::parse("http://127.0.0.1/").expect("fixed URL");
                    for (key, value) in params {
                        let value = match value {
                            serde_json::Value::String(value) => value,
                            serde_json::Value::Bool(_) | serde_json::Value::Number(_) => {
                                value.to_string()
                            }
                            _ => return Err(refused()),
                        };
                        url.query_pairs_mut().append_pair(&key, &value);
                    }
                    url.query().unwrap_or_default().to_owned()
                } else {
                    // PLAN-1156 (029 `ReloadDir`): a page's own query text
                    // (`/api/photos/scan?dir=sub`, or none) travels as written,
                    // exactly as the split lane puts it on the wire.
                    params.to_owned()
                };
                (method, path, query, "")
            }
            "auto.http.post.v1" | "auto.http.post-json.v1" => {
                ("POST", target, String::new(), body.ok_or_else(refused)?)
            }
            "auto.http.put.v1" | "auto.http.put-json.v1" => {
                ("PUT", target, String::new(), body.ok_or_else(refused)?)
            }
            "auto.http.patch.v1" | "auto.http.patch-json.v1" => {
                ("PATCH", target, String::new(), body.ok_or_else(refused)?)
            }
            _ => return Err(refused()),
        };
        let path = checked_api_path(path).ok_or_else(refused)?;
        if body.len() > MAX_BODY_BYTES {
            return Err(refused());
        }
        let req = ParsedRequest {
            method: method.into(),
            path: format!("/apps/{}{path}", self.key),
            query,
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.as_bytes().to_vec(),
        };
        // PLAN-1134（T-03/AC-02）：进程内请求先过授权门——与 split 代理对同一
        // 请求的判定同一条规则、同一状态码（此前 `file-session-` 键被
        // `route_request` 整体跳过，merged 的拒绝只能落到 VM 门的 `false`）。
        if let Some((status, body)) = self.sys_kill_policy_reply(&req, &path) {
            // 与 split 的传输失败同文（状态码 + 响应体，含稳定码
            // `sys.kill.permission_denied`）——调用方据此可辨"授权拒绝"。
            return Err(format!("HTTP {status}: {body:.200}"));
        }
        // PLAN-1135：有序照片读由原生照片臂按本会话的应用身份直答——
        // `route_request` 对 `file-session-` 键跳过共享资源路由，到不了那条臂。
        // PLAN-1156：同一原因，页面自己的整目录读（029 `ReloadDir` 的
        // `/api/photos/scan?dir=`）此前也到不了 scan 臂；整条原生照片臂按同一
        // 身份直答（scan / thumb / full / 窗口查询），与 split 的路由同一判定。
        if let Some(reply) = self.shared.try_native_photos(&self.app_id, &path, &req) {
            return match reply {
                ProxyReply::Response { status, body, .. } if (200..300).contains(&status) => {
                    String::from_utf8(body).map_err(|error| error.to_string())
                }
                ProxyReply::Response { status, .. } => {
                    Err(format!("checked backend returned HTTP {status}"))
                }
                _ => Err("checked backend expected a JSON response".into()),
            };
        }
        match route_request(&self.shared, &req) {
            ProxyReply::Response { status, body, .. } if (200..300).contains(&status) => {
                if let Ok(uri) = serde_json::from_slice::<&str>(&body) {
                    if parse_media_path(uri).is_some() {
                        return serde_json::to_string(&format!("{MEDIA_PREFIX}{}{uri}", self.key))
                            .map_err(|error| error.to_string());
                    }
                }
                String::from_utf8(body).map_err(|error| error.to_string())
            }
            ProxyReply::Response { status, body, .. } => {
                Err(format!(
                    "checked backend returned HTTP {status}: {}",
                    String::from_utf8_lossy(&body)
                ))
            }
            _ => Err("checked backend expected a JSON response".into()),
        }
    }

    /// Dispatch a checked file route through this session's in-process backend.
    #[cfg(feature = "ace-bridge")]
    pub fn native_file(
        &self,
        method: &str,
        target: &str,
        headers: Vec<(String, String)>,
    ) -> Result<auto_web::http_file_service::FileReply, String> {
        if self.port != 0 || !matches!(method, "GET" | "HEAD") {
            return Err("invalid in-process file request".into());
        }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let path = checked_api_path(path).ok_or("invalid in-process file path")?;
        let request = ParsedRequest {
            method: method.into(),
            path: format!("/apps/{}{path}", self.key),
            query: query.into(),
            headers,
            body: Vec::new(),
        };
        if let Some((status, _)) = self.sys_kill_policy_reply(&request, &path) {
            return Err(format!("checked file request denied: HTTP {status}"));
        }
        match route_request(&self.shared, &request) {
            ProxyReply::File(reply) => Ok(reply),
            ProxyReply::Response { status, body, .. } => {
                Err(format!("checked file request returned HTTP {status}: {}", String::from_utf8_lossy(&body)))
            }
            _ => Err("checked file request expected a file response".into()),
        }
    }

    /// Submit raw upload bytes to this checked backend session without
    /// opening a listener or converting the body to text.
    pub fn native_upload(
        &self,
        method: &str,
        target: &str,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> Result<(u16, Vec<u8>), String> {
        if self.port != 0 || !matches!(method, "POST" | "PUT") {
            return Err("invalid in-process upload request".into());
        }
        let path = checked_api_path(target).ok_or("invalid in-process upload path")?;
        let limits = auto_native_std::http::UploadServeLimits::from_env();
        if body.len() as u64 > limits.max_wire_bytes {
            let receipt = auto_native_std::http::upload_error(413, "upload body exceeds wire limit");
            return Ok((receipt.status, receipt.json.into_bytes()));
        }
        let req = ParsedRequest {
            method: method.into(),
            path: format!("/apps/{}{path}", self.key),
            query: String::new(),
            headers,
            body,
        };
        if let Some((status, body)) = self.sys_kill_policy_reply(&req, &path) {
            return Ok((status, body.into_bytes()));
        }
        match route_request(&self.shared, &req) {
            ProxyReply::Response { status, body, .. } => Ok((status, body)),
            _ => Err("checked upload expected a receipt".into()),
        }
    }
}

fn checked_api_path(path: &str) -> Option<String> {
    // Checked bindings spell path parameters as text. Encode each segment
    // without changing the separators between the segments.
    let mut encoded = String::from("/api");
    for segment in path.strip_prefix("/api/")?.split('/') {
        if segment.is_empty() {
            return None;
        }
        encoded.push('/');
        encoded.push_str(&percent_encode_path(segment));
    }
    Some(encoded)
}

pub(crate) fn is_media(source: &str) -> bool {
    source.starts_with(MEDIA_PREFIX)
}

fn with_media<T>(
    source: &str,
    use_media: impl FnOnce(&FileSession, &str) -> Option<T>,
) -> Option<T> {
    let (key, path) = source.strip_prefix(MEDIA_PREFIX)?.split_once('/')?;
    let access = NATIVE_FILES
        .sessions
        .lock()
        .ok()?
        .get(key)?
        .file_access
        .clone()?;
    use_media(&access, &format!("/{path}"))
}

pub(crate) fn media_status(source: &str) -> MediaSurfaceStatus {
    with_media(source, FileSession::media_status)
        .unwrap_or_else(|| MediaSurfaceStatus::Failed("private media ticket unavailable".into()))
}

pub(crate) fn media_render(source: &str) -> Option<(MediaAssetId, u32, u32, Arc<[u8]>)> {
    with_media(source, FileSession::media_render)
}

/// Percent-encode every byte outside the unreserved URL characters.
pub(crate) fn percent_encode_path(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for byte in part.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_json_accepts_all_checked_http_verbs_and_refuses_invalid() {
        let session = open_photo_only("test-verbs").expect("open photo-only session");
        for (verb, body) in [
            ("auto.http.get.v1", None),
            ("auto.http.post.v1", Some("{}")),
            ("auto.http.put.v1", Some("{}")),
            ("auto.http.patch.v1", Some("{}")),
        ] {
            let err = session
                .native_json(verb, "/api/missing", body)
                .expect_err("unregistered route should fail at route_request");
            assert_ne!(
                err, "invalid checked backend request",
                "verb {verb} should pass verb/shape validation"
            );
        }
        assert_eq!(
            session.native_json("auto.http.post.v1", "/api/missing", None),
            Err(String::from("invalid checked backend request"))
        );
        assert_eq!(
            session.native_json("auto.http.bogus.v1", "/api/missing", Some("{}")),
            Err(String::from("invalid checked backend request"))
        );
    }
}
