//! Request-scoped upload capabilities carried by the existing AV host channel.

use a2r_std::http::{
    cancel_upload_session, upload_commit, upload_error, upload_metadata, upload_receive,
    upload_reject, upload_request_from_parts, UploadReceipt, UploadRequest, UploadSession,
};
use serde_json::Value;
use std::sync::OnceLock;
use tokio::runtime::{Builder, Runtime};

use super::super::{ProxyReply, ProxyRequest};

#[derive(Default)]
pub(super) struct Uploads {
    next_handle: i32,
    current: Option<UploadCall>,
}

static UPLOAD_RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();

fn upload_runtime() -> Result<&'static Runtime, String> {
    UPLOAD_RUNTIME
        .get_or_init(|| {
            // Terminal cleanup scheduled by the executor must run even when
            // this worker is idle and there are no more incoming requests.
            let runtime = Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .map_err(|error| error.to_string())?;
            auto_web::http_upload_service::install_upload_executor_service();
            Ok(runtime)
        })
        .as_ref()
        .map_err(Clone::clone)
}

struct UploadCall {
    request_handle: i32,
    request: Option<UploadRequest>,
    session: Option<(i32, UploadSession)>,
    receipts: Vec<(i32, UploadReceipt)>,
}

impl Drop for UploadCall {
    fn drop(&mut self) {
        if let Some((_, session)) = self.session.take() {
            if session.is_received() {
                cancel_upload_session(session.id());
            }
        }
    }
}

impl Uploads {
    fn allocate(&mut self) -> Option<i32> {
        self.next_handle = self.next_handle.checked_add(1)?;
        Some(self.next_handle)
    }

    pub(super) fn begin(&mut self, request: &ProxyRequest) -> Result<i32, String> {
        if self.current.is_some() {
            return Err("ACE/AV upload request already active".into());
        }
        upload_runtime()?;
        let request_handle = self.allocate().ok_or("ACE/AV upload handles exhausted")?;
        let body = futures::stream::once(futures::future::ready(Ok(request.body.clone())));
        let request = upload_request_from_parts(
            &request.method,
            &request.path,
            request.headers.clone(),
            Box::pin(body),
        );
        self.current = Some(UploadCall {
            request_handle,
            request: Some(request),
            session: None,
            receipts: Vec::new(),
        });
        Ok(request_handle)
    }

    pub(super) fn finish(
        &mut self,
        response: Result<String, String>,
    ) -> Result<ProxyReply, String> {
        let mut call = self.current.take().ok_or("ACE/AV upload request missing")?;
        let response = response?;
        let handle = serde_json::from_str::<Value>(&response)
            .ok()
            .and_then(|value| handle(&value))
            .ok_or("ACE/AV upload returned an invalid receipt")?;
        let (_, receipt) = call
            .receipts
            .drain(..)
            .find(|(issued, _)| *issued == handle)
            .ok_or("ACE/AV upload returned a receipt from outside this request")?;
        Ok(ProxyReply::json(receipt.status, receipt.json))
    }

    pub(super) fn dispatch(&mut self, operation: &str, args: &Value) -> Option<Value> {
        let text = |key: &str| args.get(key)?.as_str();
        let number = |key: &str| args.get(key)?.as_i64();
        let issued = self.allocate()?;
        let call = self.current.as_mut()?;
        let runtime = upload_runtime().ok()?;
        let receipt = match operation {
            "upload_receive" => {
                if handle(args.get("req")?)? != call.request_handle {
                    return None;
                }
                let (root, staging, options) = (text("root")?, text("staging")?, text("options")?);
                let request = call.request.take()?;
                let session = runtime.block_on(upload_receive(request, root, staging, options));
                call.session = Some((issued, session));
                return Some(issued.into());
            }
            "upload_metadata" => {
                let (expected, session) = call.session.as_ref()?;
                if handle(args.get("session")?)? != *expected {
                    return None;
                }
                return Some(Value::String(upload_metadata(session)));
            }
            "upload_commit" => {
                let target = text("target")?;
                let session = call.take_session(args)?;
                let session_id = session.id();
                let receipt = runtime.block_on(upload_commit(session, target));
                cancel_upload_session(session_id);
                receipt
            }
            "upload_reject" => {
                let (status, message) = (number("status")?, text("message")?);
                let session = call.take_session(args)?;
                let session_id = session.id();
                let receipt = runtime.block_on(upload_reject(session, status, message));
                cancel_upload_session(session_id);
                receipt
            }
            "upload_error" => upload_error(number("status")?, text("message")?),
            _ => return None,
        };
        call.receipts.push((issued, receipt));
        Some(issued.into())
    }
}

impl UploadCall {
    fn take_session(&mut self, args: &Value) -> Option<UploadSession> {
        let received_handle = handle(args.get("session")?)?;
        if self.session.as_ref()?.0 != received_handle {
            return None;
        }
        self.session.take().map(|(_, session)| session)
    }
}

fn handle(value: &Value) -> Option<i32> {
    value.as_i64()?.try_into().ok()
}
