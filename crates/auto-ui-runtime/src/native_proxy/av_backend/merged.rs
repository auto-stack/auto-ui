//! Host the checked, generated Rust API as a managed desktop session.

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{mpsc, Arc, LazyLock, Mutex};

use auto_api_contract::ResponseKind;
use auto_web::api_gen::PreparedMergedBackend;
use auto_web::http_file_service::{FileBodyStream, FileReply, FileReplyBody};
use auto_web::merged_backend_abi::{ApiV1, Bytes, RequestHead, ResponseHead, ENTRY_V1};

use super::{error_json, match_route, ProxyReply, ProxyRequest, SessionHandle, SessionSpec};

static BACKENDS: LazyLock<Mutex<Registry>> = LazyLock::new(|| Mutex::new(Registry::default()));

#[derive(Default)]
struct Registry {
    active: HashMap<PathBuf, Arc<Library>>,
    // A2R's HTTP kernel owns process-lifetime workers. Unloading a library
    // after its first outbound HTTP request could unmap their running code.
    images: HashMap<PathBuf, Arc<Library>>,
}

/// Keep the registered backend available to checked desktop sessions.
pub struct Registration(PathBuf);

impl Drop for Registration {
    fn drop(&mut self) {
        BACKENDS.lock().unwrap().active.remove(&self.0);
    }
}

pub fn register(api: &Path, artifact: PreparedMergedBackend) -> Result<Registration, String> {
    let key = api.canonicalize().map_err(|e| e.to_string())?;
    if key != artifact.api() {
        return Err("merged Rust backend artifact belongs to a different API".into());
    }
    let mut backends = BACKENDS.lock().unwrap();
    if backends.active.contains_key(&key) {
        return Err(format!(
            "a merged Rust backend is already registered for {}",
            key.display()
        ));
    }
    let cache_key = artifact.path().to_path_buf();
    let library = match backends.images.get(&cache_key) {
        Some(image) => image.clone(),
        None => {
            let image = Arc::new(Library::open(artifact)?);
            backends.images.insert(cache_key, image.clone());
            image
        }
    };
    backends.active.insert(key.clone(), library);
    Ok(Registration(key))
}

pub(crate) fn spawn_registered(spec: &SessionSpec) -> io::Result<Option<SessionHandle>> {
    let library = {
        let backends = BACKENDS.lock().unwrap();
        if backends.active.is_empty() {
            return Ok(None);
        }
        let key = spec.back_entry.canonicalize()?;
        backends.active.get(&key).cloned()
    };
    let Some(library) = library else {
        return Ok(None);
    };
    let (tx, requests) = mpsc::channel::<ProxyRequest>();
    let (started, startup) = mpsc::sync_channel(1);
    let app_id = spec.app_id.clone();
    let thread = std::thread::Builder::new()
        .name(format!("checked-rust-backend-{app_id}"))
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let backend = Backend::open(library);
            if started.send(backend.is_some()).is_err() {
                return;
            }
            let Some(backend) = backend else { return };
            for request in requests {
                super::super::record_service_thread(&app_id);
                let reply = backend
                    .handle(&request)
                    .unwrap_or_else(|error| ProxyReply::json(502, error_json(&error.to_string())));
                let _ = request.reply.send(reply);
            }
        })?;
    if startup.recv() != Ok(true) {
        let _ = thread.join();
        return Err(io::Error::other(
            "checked Rust backend failed to initialize",
        ));
    }
    Ok(Some(SessionHandle {
        tx,
        join: Some(thread),
        file_access: None,
    }))
}

struct Library {
    api: ApiV1,
    _library: libloading::Library,
    artifact: PreparedMergedBackend,
}

impl Library {
    fn open(artifact: PreparedMergedBackend) -> Result<Self, String> {
        // The artifact can only be constructed by the checked AutoWeb build.
        let library = unsafe { libloading::Library::new(artifact.path()) }
            .map_err(|error| error.to_string())?;
        let entry = unsafe { library.get::<unsafe extern "C" fn() -> *const ApiV1>(ENTRY_V1) }
            .map_err(|error| format!("merged Rust backend v1 entry unavailable: {error}"))?;
        let api = unsafe { entry().as_ref() }.ok_or("merged Rust backend returned no API")?;
        Ok(Self {
            api: *api,
            _library: library,
            artifact,
        })
    }
}

struct Backend {
    library: Arc<Library>,
    handle: NonNull<c_void>,
}

impl Backend {
    fn open(library: Arc<Library>) -> Option<Self> {
        let handle = NonNull::new(unsafe { (library.api.open)() })?;
        Some(Self { library, handle })
    }

    fn handle(&self, request: &ProxyRequest) -> io::Result<ProxyReply> {
        let route = match_route(self.library.artifact.routes(), request).map(|(_, route, _)| route);
        if route.is_some_and(|route| route.response == ResponseKind::Stream) {
            return Ok(ProxyReply::json(
                501,
                error_json("merged Rust streaming event routes are unavailable"),
            ));
        }
        let target = if request.query.is_empty() {
            request.path.clone()
        } else {
            format!("{}?{}", request.path, request.query)
        };
        let head = serde_json::to_vec(&RequestHead {
            method: request.method.clone(),
            target,
            headers: request
                .headers
                .iter()
                .map(|(name, value)| (name.clone(), value.as_bytes().to_vec()))
                .collect(),
        })
        .map_err(io::Error::other)?;
        let raw = unsafe {
            (self.library.api.request)(
                self.handle.as_ptr(),
                Bytes::from_slice(&head),
                Bytes::from_slice(&request.body),
            )
        };
        let handle = NonNull::new(raw.handle)
            .ok_or_else(|| io::Error::other("merged Rust backend request failed"))?;
        let mut reader = BodyReader {
            library: self.library.clone(),
            handle,
        };
        let head: ResponseHead =
            serde_json::from_slice(unsafe { raw.head.as_slice() }).map_err(io::Error::other)?;
        // Evidence runs need to observe the routes handled by the in-process backend.
        if let Some(route) = route.filter(|_| std::env::var_os("AUTO_UI_EVIDENCE_PATH").is_some()) {
            eprintln!(
                "[ace-rust-backend] {} {} {}",
                route.method, route.path, head.status
            );
        }
        if route.is_some_and(|route| route.response == ResponseKind::File) {
            return file_reply(head, reader);
        }
        let mut body = Vec::new();
        reader.read_to_end(&mut body)?;
        if body.is_empty() && route.is_some_and(|route| route.response == ResponseKind::Void) {
            body.extend_from_slice(b"null");
        }
        Ok(ProxyReply::Response {
            status: head.status,
            content_type: "application/json",
            body,
        })
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        unsafe { (self.library.api.close)(self.handle.as_ptr()) };
    }
}

struct BodyReader {
    library: Arc<Library>,
    handle: NonNull<c_void>,
}

// The guest response is owned by this reader and can be accessed only via &mut self.
// A caller can move it to a file pump since the guest body and runtime are Send.
unsafe impl Send for BodyReader {}

impl Read for BodyReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let result = unsafe {
            (self.library.api.read)(self.handle.as_ptr(), buffer.as_mut_ptr(), buffer.len())
        };
        match usize::try_from(result) {
            Ok(count) if count <= buffer.len() => Ok(count),
            _ => Err(io::Error::other("merged Rust backend body read failed")),
        }
    }
}

impl Drop for BodyReader {
    fn drop(&mut self) {
        unsafe { (self.library.api.release)(self.handle.as_ptr()) };
    }
}

fn file_reply(head: ResponseHead, mut reader: BodyReader) -> io::Result<ProxyReply> {
    let headers = head
        .headers
        .into_iter()
        .map(|(name, value)| {
            String::from_utf8(value)
                .map(|value| (name, value))
                .map_err(io::Error::other)
        })
        .collect::<io::Result<_>>()?;
    let body = if head.has_body {
        let (send, rx) = tokio::sync::mpsc::channel(1);
        std::thread::Builder::new()
            .name("checked-rust-file-body".into())
            .spawn(move || loop {
                let mut chunk = vec![0; 64 * 1024];
                match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(count) => {
                        chunk.truncate(count);
                        if send.blocking_send(Ok(chunk)).is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        let _ = send.blocking_send(Err(error));
                        break;
                    }
                }
            })?;
        FileReplyBody::Stream(FileBodyStream::from_receiver(rx))
    } else {
        FileReplyBody::None
    };
    Ok(ProxyReply::File(FileReply {
        status: head.status,
        headers,
        body,
    }))
}
