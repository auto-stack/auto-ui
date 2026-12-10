use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use auto_host_runtime::host_runtime::async_http::{
    alloc_async_id, cancel_live_op, register_live_op, resolve_http_base_url, submit_client_job,
    take_live_op, AsyncResult,
};
use auto_media_core::image_pipeline::{
    global_media_registry, global_media_worker_pool, media_surface_status, media_uri,
    MediaAssetError, MediaAssetKey, MediaAssetTicket, MediaMetadata, MediaOrientation,
    MediaPriority, MediaSurfaceStatus, RenditionSpec, MAX_IMAGE_FILE_BYTES,
};
use reqwest::Url;

use crate::ui::ace_package_bridge::PackageQueuedAction;

use super::widgets::PublicImages;

// Bound downloaded images retained while the shared decoder is busy.
const MAX_HTTP_READS: usize = 4;

#[derive(Debug)]
pub(super) struct PackageImages {
    public: Option<PublicImages>,
    backend: Option<Url>,
    surfaces: Mutex<BTreeMap<(usize, Vec<usize>), HttpSurface>>,
}

impl PackageImages {
    pub(super) fn new(public_root: Option<Arc<PathBuf>>) -> Self {
        // PLAN-146 (F-03): split 拓扑的 `AUTO_UI_CHECKED_BACK_SPLIT` 优先于环境残留的
        // `AUTO_HTTP_BASE`/`AUTO_HTTP_PORT`，且补齐尾斜杠 `/` 使相对 `/api/...` 保留
        // `/apps/checked-desktop/` 前缀；merged 拓扑已显式清掉 split env，自然回落后者。
        let backend = crate::ui::ace_state_bridge::checked_back_split_base()
            .map(|base| format!("{}/", base.trim_end_matches('/')))
            .and_then(|base| Url::parse(&base).ok())
            .filter(is_http)
            .or_else(|| Url::parse(&resolve_http_base_url("/")).ok().filter(is_http));
        Self {
            public: public_root.map(PublicImages::new),
            backend,
            surfaces: Mutex::default(),
        }
    }

    pub(super) fn http_url(&self, source: &str) -> Option<Url> {
        let backend = self.backend.as_ref()?;
        let url = if source.starts_with("/api/") {
            backend.join(source.trim_start_matches('/')).ok()?
        } else {
            Url::parse(source).ok()?
        };
        (is_http(&url) && backend.origin() == url.origin()).then_some(url)
    }

    pub(super) fn public_source(&self, source: &str) -> Option<String> {
        self.public.as_ref()?.surface_source(source)
    }

    pub(super) fn project_http(
        &self,
        instance: usize,
        path: &[usize],
        url: Url,
        identity: &str,
        callbacks: SurfaceCallbacks,
    ) -> String {
        let mut surfaces = self.surfaces.lock().unwrap();
        let surface = surfaces
            .entry((instance, path.to_vec()))
            .or_insert_with(|| HttpSurface::request(url.clone(), identity));
        if surface.url.as_ref() != Some(&url) || surface.identity != identity {
            *surface = HttpSurface::request(url, identity);
        }
        surface.callbacks = callbacks;
        surface.ready_projected = matches!(
            media_surface_status(&surface.source),
            MediaSurfaceStatus::Ready
        );
        surface.source.clone()
    }

    pub(super) fn project_private(
        &self,
        instance: usize,
        path: &[usize],
        source: &str,
        callbacks: SurfaceCallbacks,
    ) {
        let mut surfaces = self.surfaces.lock().unwrap();
        let surface = surfaces.entry((instance, path.to_vec()))
            .or_insert_with(|| HttpSurface::private(source));
        if surface.source != source {
            *surface = HttpSurface::private(source);
        }
        surface.callbacks = callbacks;
        surface.ready_projected = matches!(
            crate::native_proxy::native_files::media_status(source), MediaSurfaceStatus::Ready
        );
    }

    pub(super) fn finish_frame(&self, instance: usize, revision: u64) {
        self.surfaces.lock().unwrap().retain(|(root, _), surface| {
            *root != instance || surface.callbacks.revision == revision
        });
    }

    pub(super) fn next_event(
        &self,
        resolve: impl Fn(usize, &PackageQueuedAction) -> Option<(u64, usize)>,
    ) -> Option<(usize, u64, usize)> {
        let mut surfaces = self.surfaces.lock().unwrap();
        let mut reads = surfaces
            .values()
            .filter(|surface| {
                matches!(surface.download, Download::Active(_) | Download::Encoded(_))
            })
            .count();
        for ((instance, _), surface) in surfaces.iter_mut() {
            if matches!(surface.download, Download::Queued(_)) {
                if reads >= MAX_HTTP_READS {
                    continue;
                }
                reads += 1;
            }
            surface.poll_request();
            let Some(notice) = surface.notification() else {
                continue;
            };
            let Some((revision, target)) = resolve(*instance, notice) else {
                continue;
            };
            surface.notified = true;
            return Some((*instance, revision, target));
        }
        None
    }
}

fn is_http(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
}

#[derive(Debug, Default)]
pub(super) struct SurfaceCallbacks {
    pub(super) revision: u64,
    pub(super) loaded: Option<PackageQueuedAction>,
    pub(super) error: Option<PackageQueuedAction>,
}

#[derive(Debug)]
struct HttpSurface {
    url: Option<Url>,
    identity: String,
    source: String,
    ticket: Option<MediaAssetTicket>,
    download: Download,
    callbacks: SurfaceCallbacks,
    ready_projected: bool,
    notified: bool,
}

#[derive(Debug)]
enum Download {
    Queued(u64),
    Active(u64),
    Encoded(Arc<[u8]>),
    Finished,
}

impl HttpSurface {
    fn request(url: Url, identity: &str) -> Self {
        let request = alloc_async_id();
        let ticket = global_media_registry().queue(
            MediaAssetKey {
                source_fingerprint: format!("checked-package-http:{request}"),
                orientation: MediaOrientation::Normal,
                rendition: RenditionSpec::original(),
                revision: 1,
            },
            MediaMetadata::default(),
        );
        Self {
            url: Some(url),
            identity: identity.to_owned(),
            source: media_uri(ticket),
            ticket: Some(ticket),
            download: Download::Queued(request),
            callbacks: SurfaceCallbacks::default(),
            ready_projected: false,
            notified: false,
        }
    }

    fn private(source: &str) -> Self {
        Self {
            url: None,
            identity: String::new(),
            source: source.to_owned(),
            ticket: None,
            download: Download::Finished,
            callbacks: SurfaceCallbacks::default(),
            ready_projected: false,
            notified: false,
        }
    }

    fn poll_request(&mut self) {
        let (Some(ticket), Some(url)) = (self.ticket, self.url.as_ref()) else { return };
        let request = match self.download {
            Download::Queued(request) => {
                register_live_op(request);
                submit_client_job(request, fetch_image(url.clone()));
                self.download = Download::Active(request);
                return;
            }
            Download::Active(request) => request,
            Download::Encoded(ref body) => {
                if global_media_worker_pool().submit_bytes(
                    ticket,
                    Arc::clone(body),
                    RenditionSpec::original(),
                    MediaPriority::Current,
                    1,
                    ticket.revision,
                ) {
                    self.download = Download::Finished;
                }
                return;
            }
            Download::Finished => return,
        };
        let Some(result) = take_live_op(request) else {
            return;
        };
        self.download = Download::Finished;
        let error = match result {
            Ok(AsyncResult::Structured { body, .. }) => {
                self.download = Download::Encoded(body.into());
                return;
            }
            Err(error) => error,
            _ => "invalid image response".into(),
        };
        let _ = global_media_registry().fail(ticket.id, MediaAssetError::Rejected(error));
    }

    fn notification(&self) -> Option<&PackageQueuedAction> {
        if self.notified {
            return None;
        }
        let status = if self.ticket.is_some() {
            media_surface_status(&self.source)
        } else {
            crate::native_proxy::native_files::media_status(&self.source)
        };
        match status {
            MediaSurfaceStatus::Ready if self.ready_projected => self.callbacks.loaded.as_ref(),
            MediaSurfaceStatus::Failed(_) => self.callbacks.error.as_ref(),
            _ => None,
        }
    }
}

impl Drop for HttpSurface {
    fn drop(&mut self) {
        if let Download::Active(request) = self.download {
            cancel_live_op(request);
        }
        if let Some(ticket) = self.ticket {
            global_media_registry().release(ticket.id);
        }
    }
}

async fn fetch_image(url: Url) -> Result<AsyncResult, String> {
    static CLIENT: LazyLock<Result<reqwest::Client, reqwest::Error>> = LazyLock::new(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
    });
    let client = CLIENT.as_ref().map_err(|error| error.to_string())?;
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP image request returned {status}"));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_IMAGE_FILE_BYTES)
    {
        return Err(MediaAssetError::FileTooLarge.to_string());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        if body.len() as u64 + chunk.len() as u64 > MAX_IMAGE_FILE_BYTES {
            return Err(MediaAssetError::FileTooLarge.to_string());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(AsyncResult::Structured {
        status: status.as_u16(),
        headers: Vec::new(),
        body,
    })
}

#[cfg(test)]
mod plan146_package_images_tests {
    use super::PackageImages;
    use crate::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV;
    use std::ffi::OsString;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvRestore(Vec<(&'static str, Option<OsString>)>);

    impl EnvRestore {
        fn capture(keys: &[&'static str]) -> Self {
            Self(keys.iter().map(|k| (*k, std::env::var_os(k))).collect())
        }
    }

    impl Drop for EnvRestore {
        fn drop(&mut self) {
            for (k, v) in &self.0 {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
    }

    /// PLAN-146 (F-03)：split 代理基址优先于环境残留 `AUTO_HTTP_BASE`/`AUTO_HTTP_PORT`，
    /// 且相对 `/api/...` 保留 `/apps/checked-desktop/` 段；跨源 URL 仍被拒绝。
    #[test]
    fn split_base_takes_precedence_and_preserves_app_prefix_on_relative_api() {
        let _serial = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let _restore = EnvRestore::capture(&[
            CHECKED_BACK_SPLIT_ENV,
            "AUTO_HTTP_BASE",
            "AUTO_HTTP_PORT",
        ]);

        std::env::set_var("AUTO_HTTP_BASE", "http://127.0.0.1:9999");
        std::env::set_var("AUTO_HTTP_PORT", "8888");
        std::env::set_var(
            CHECKED_BACK_SPLIT_ENV,
            "http://127.0.0.1:41234/apps/checked-desktop",
        );

        let images = PackageImages::new(None);
        let rel = images
            .http_url("/api/photos/thumb/abc")
            .expect("relative /api/ joins onto split app base");
        assert_eq!(
            rel.as_str(),
            "http://127.0.0.1:41234/apps/checked-desktop/api/photos/thumb/abc"
        );
        let abs = images
            .http_url("http://127.0.0.1:41234/apps/checked-desktop/api/photos/full/abc")
            .expect("same-origin split full_url is accepted");
        assert_eq!(
            abs.as_str(),
            "http://127.0.0.1:41234/apps/checked-desktop/api/photos/full/abc"
        );
        assert!(
            images
                .http_url("http://127.0.0.1:9999/apps/checked-desktop/api/photos/full/abc")
                .is_none(),
            "ambient AUTO_HTTP_BASE origin must not shadow split origin"
        );
        assert!(
            images.http_url("http://evil.example/api/photos/full/abc").is_none(),
            "foreign origin must remain refused"
        );

        // Clearing split base falls back cleanly to AUTO_HTTP_BASE (merged semantics).
        std::env::remove_var(CHECKED_BACK_SPLIT_ENV);
        let merged = PackageImages::new(None);
        let merged_url = merged
            .http_url("/api/photos/thumb/abc")
            .expect("merged falls back to AUTO_HTTP_BASE");
        assert_eq!(merged_url.as_str(), "http://127.0.0.1:9999/api/photos/thumb/abc");
    }
}
