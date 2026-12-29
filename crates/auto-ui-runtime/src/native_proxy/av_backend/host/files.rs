//! File descriptors stay with the AV request that issued them.

use auto_native_std::http::{file_response, FileResponse};
use auto_web::http_file_service::{serve_file_response, FileReply, FileReplyBody, ServeFileRequest};
use serde_json::Value;
use std::time::{Duration, Instant};

use super::{service_runtime, ProxyRequest};

#[derive(Default)]
pub(in crate::native_proxy::av_backend) struct Files {
    next_handle: i32,
    active: Option<Vec<(i32, FileResponse)>>,
}

impl Files {
    pub(in crate::native_proxy::av_backend) fn begin(&mut self) -> Result<(), String> {
        if self.active.is_some() {
            return Err("ACE/AV file request already active".into());
        }
        self.active = Some(Vec::new());
        Ok(())
    }

    pub(super) fn create(&mut self, args: &Value) -> Option<Value> {
        let descriptors = self.active.as_mut()?;
        let text = |name: &str| args.get(name)?.as_str();
        let descriptor = file_response(text("root")?, text("relative_path")?, text("options")?);
        self.next_handle = self.next_handle.checked_add(1)?;
        descriptors.push((self.next_handle, descriptor));
        Some(self.next_handle.into())
    }

    pub(in crate::native_proxy::av_backend) fn finish(
        &mut self,
        response: Result<String, String>,
    ) -> Result<FileResponse, String> {
        let descriptors = self.active.take().ok_or("ACE/AV file request missing")?;
        let handle = serde_json::from_str::<i32>(&response?)
            .map_err(|_| "ACE/AV backend returned an invalid file descriptor")?;
        descriptors
            .into_iter()
            .find_map(|(issued, file)| (issued == handle).then_some(file))
            .ok_or_else(|| "ACE/AV backend returned a descriptor from outside this request".into())
    }
}

pub(in crate::native_proxy::av_backend) fn serve_file(
    descriptor: FileResponse,
    request: &ProxyRequest,
) -> Result<FileReply, String> {
    let mut reply = service_runtime()?.block_on(serve_file_response(
        &descriptor,
        ServeFileRequest {
            method: &request.method,
            request_headers: &request.headers,
            prepare_deadline: Instant::now() + Duration::from_secs(30),
            finish_hook: None,
            idle_timeout: None,
        },
    ));
    if request.method.eq_ignore_ascii_case("HEAD") {
        reply.body = FileReplyBody::None;
    }
    Ok(reply)
}
