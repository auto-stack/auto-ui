//! Transport for document canvases belonging to a merged package.
//! The WebView holds a weak reference, never the owner of the application session.
use super::{route_request, FileBackendSession, ParsedRequest, ProxyReply, MAX_BODY_BYTES};
use auto_web::http_file_service::FileReplyBody;
use futures::StreamExt;
use std::borrow::Cow;
use wry::http::{Request, Response};

const MAX_SURFACE_BYTES: usize = 32 * 1024 * 1024;

impl FileBackendSession {
    pub(crate) fn document_response(
        &self,
        request: Request<Vec<u8>>,
    ) -> Option<Response<Cow<'static, [u8]>>> {
        let uri = request.uri();
        let method = request.method().as_str();
        let path = uri.path();
        if uri.authority()?.as_str() != "localhost"
            || !matches!(method, "GET" | "POST")
            || !path.starts_with("/api/")
            || request.body().len() > MAX_BODY_BYTES
        {
            return None;
        }
        let req = ParsedRequest {
            method: method.into(),
            path: format!("/apps/{}{path}", self.key),
            query: uri.query().unwrap_or_default().to_string(),
            headers: vec![("content-type".into(), "application/json".into())],
            body: request.body().clone(),
        };
        if self.sys_kill_policy_reply(&req, path).is_some() {
            return None;
        }
        let mut builder = Response::builder().header("Cache-Control", "no-store");
        let bytes = match route_request(&self.shared, &req) {
            ProxyReply::Response {
                status,
                content_type,
                body,
            } => {
                builder = builder.status(status).header("Content-Type", content_type);
                body
            }
            ProxyReply::File(file) => {
                builder = builder.status(file.status);
                for (name, value) in file.headers {
                    if name.eq_ignore_ascii_case("content-type") {
                        builder = builder.header(name, value);
                    }
                }
                match file.body {
                    FileReplyBody::None => Vec::new(),
                    FileReplyBody::Inline(bytes) => bytes,
                    FileReplyBody::Stream(mut body) => {
                        let mut bytes = Vec::new();
                        while let Some(chunk) = futures::executor::block_on(body.next()) {
                            let chunk = chunk.ok()?;
                            if chunk.len() > MAX_SURFACE_BYTES - bytes.len() {
                                return None;
                            }
                            bytes.extend_from_slice(&chunk);
                        }
                        bytes
                    }
                }
            }
            _ => return None,
        };
        if bytes.len() > MAX_SURFACE_BYTES {
            return None;
        }
        builder.body(Cow::Owned(bytes)).ok()
    }
}
