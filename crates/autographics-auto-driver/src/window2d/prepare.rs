//! CPU-only project loading. Device creation and script callbacks stay on the window thread.
use super::{AssetSource, Path, Window2dSession};
use std::sync::Mutex;

/// A dormant session. Loading starts without native devices or GPU resources.
/// Only the window thread should call [Self::finish] to activate it.
pub struct PreparedWindow2d {
    session: Box<Window2dSession>,
    remaining: Option<Vec<String>>,
}

impl PreparedWindow2d {
    /// Reports (stage, completed, total) for project, map, atlases and zones.
    /// Repeated counts are cancellation checkpoints, including nested file reads.
    /// The final zones unit covers the remaining CPU setup for the loaded maps.
    pub fn load(
        source: Box<dyn AssetSource>,
        mut progress: impl FnMut(&'static str, usize, usize) -> Result<(), String> + Send,
    ) -> Result<Self, String> {
        Window2dSession::prepare(LoadingSource::new(source, Some(&mut progress)))
    }

    pub(super) fn new(session: Window2dSession) -> Self {
        Self {
            session: Box::new(session),
            remaining: None,
        }
    }

    pub fn atlas_count(&self) -> usize {
        self.session.atlas_images.len()
    }

    /// Optional window-thread preparation. Call on the same device and format
    /// until the returned number of uploaded images reaches atlas_count().
    /// Each batch yields after 8 images or 4 MiB. One large image is indivisible.
    pub fn upload_batch(
        &mut self,
        gpu: &agp::renderer::GpuDevice,
        format: iced_wgpu::wgpu::TextureFormat,
    ) -> Result<usize, String> {
        let session = &mut self.session;
        if self.remaining.is_none() {
            // Validate the actual decoded data before acquiring a project frame.
            // The worker already checked each source digest. The synchronous
            // renderer still reads live files on first use and after reload.
            for atlas in session.map.tileset().atlases() {
                let img = session
                    .atlas_images
                    .get(&atlas.id)
                    .ok_or_else(|| format!("missing prepared atlas {}", atlas.id))?;
                if [img.width, img.height] != [atlas.width, atlas.height] {
                    return Err(format!(
                        "atlas dimensions mismatch for {}: {}x{} != {}x{} ({})",
                        atlas.id, img.width, img.height, atlas.width, atlas.height, atlas.path
                    ));
                }
            }
            session.renderer = Some(session.new_tile_renderer(gpu, format)?);
            self.remaining = Some(session.atlas_images.keys().rev().cloned().collect());
        }
        let ids = self.remaining.as_mut().unwrap();
        let renderer = session.renderer.as_mut().unwrap();
        let mut bytes = 0;
        for _ in 0..8 {
            let Some(id) = ids.last() else { break };
            let img = &session.atlas_images[id];
            if bytes > 0 && bytes + img.rgba.len() > 4 * 1024 * 1024 {
                break;
            }
            renderer.register_atlas_image(gpu, id, img)?;
            bytes += img.rgba.len();
            ids.pop();
        }
        Ok(session.atlas_images.len() - ids.len())
    }

    pub fn finish(self) -> Result<Window2dSession, String> {
        if self.remaining.is_some_and(|ids| !ids.is_empty()) {
            return Err("startup: GPU upload is incomplete".into());
        }
        Window2dSession::activate(*self.session)
    }
}

type Progress<'a> = dyn FnMut(&'static str, usize, usize) -> Result<(), String> + Send + 'a;

// AssetSource requires Send + Sync. The callback is borrowed only during preparation,
// including when TileMapV2 follows a tileset reference or Auto loads another module.
pub(super) struct LoadingSource<'a> {
    pub(super) inner: Box<dyn AssetSource>,
    progress: Option<Mutex<&'a mut Progress<'a>>>,
    stage: &'static str,
    done: usize,
    total: usize,
}

impl<'a> LoadingSource<'a> {
    pub(super) fn new(inner: Box<dyn AssetSource>, progress: Option<&'a mut Progress<'a>>) -> Self {
        Self {
            inner,
            progress: progress.map(Mutex::new),
            stage: "project",
            done: 0,
            total: 1,
        }
    }

    pub(super) fn staged(&self) -> bool {
        self.progress.is_some()
    }

    pub(super) fn context(&self, path: &str, error: String) -> String {
        if self.staged() {
            format!("{path}: {error}")
        } else {
            error
        }
    }

    pub(super) fn start(&mut self, stage: &'static str, total: usize) -> Result<(), String> {
        self.stage = stage;
        self.done = 0;
        self.total = total.max(1);
        self.check()
    }

    pub(super) fn advance(&mut self) -> Result<(), String> {
        self.done += 1;
        self.check()
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if let Some(progress) = &self.progress {
            let mut report = progress.lock().map_err(|_| "loading callback panicked")?;
            report(self.stage, self.done, self.total)?;
        }
        Ok(())
    }

    fn read<T>(&self, path: &str, read: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        if !self.staged() {
            return read();
        }
        self.check()?;
        let result = read();
        self.check()?;
        result.map_err(|e| format!("{path}: {e}"))
    }
}

impl AssetSource for LoadingSource<'_> {
    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        self.read(path, || self.inner.read_bytes(path))
    }
    fn read_to_string(&self, path: &str) -> Result<String, String> {
        self.read(path, || self.inner.read_to_string(path))
    }
    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }
    fn list_files(&self) -> Vec<String> {
        self.inner.list_files()
    }
    fn source_kind(&self) -> &'static str {
        self.inner.source_kind()
    }
    fn root_path(&self) -> Option<&Path> {
        self.inner.root_path()
    }
}

#[test]
fn cancellation_stops_before_next_read() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct Probe(Arc<AtomicUsize>);
    impl AssetSource for Probe {
        fn read_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            match path {
                "project.json" => Ok(serde_json::to_vec(&serde_json::json!({
                    "schema":"age.game2d/2","title":"cancel","tilemap":"map.json",
                    "camera":{"left":0,"top":0,"width":8,"height":6},
                    "player":{"spawn":[4,3],"atlas":"a","rect":[0,0,16,16],
                        "size":[1,1],"radius":0.25,"speed":1,"jump_impulse":1}
                }))
                .unwrap()),
                "map.json" => Ok(serde_json::to_vec(&serde_json::json!({
                    "schema":"age.tilemap/2","tileset":"next.json",
                    "projection":{"layout":"square","tile_w":1,"tile_h":1},
                    "layers":[{"name":"ground","pass":"ground","cells":[]}]
                }))
                .unwrap()),
                _ => Err(format!("unexpected read: {path}")),
            }
        }
        fn exists(&self, _: &str) -> bool {
            true
        }
        fn list_files(&self) -> Vec<String> {
            vec![]
        }
        fn source_kind(&self) -> &'static str {
            "probe"
        }
    }

    // The nested tileset lookup must be suppressed when a cancellation
    // arrives during map I/O, even though no stage counter changed.
    let reads = Arc::new(AtomicUsize::new(0));
    let err = PreparedWindow2d::load(Box::new(Probe(reads.clone())), |stage, _, _| {
        if stage == "map" && reads.load(Ordering::SeqCst) == 2 {
            Err("stop after map".into())
        } else {
            Ok(())
        }
    })
    .err()
    .expect("cancelled");
    assert!(err.contains("stop after map"), "{err}");
    assert_eq!(reads.load(Ordering::SeqCst), 2);
    let err = PreparedWindow2d::load(Box::new(Probe(reads.clone())), |_, _, _| Ok(()))
        .err()
        .expect("missing tileset");
    assert!(err.contains("unexpected read: next.json"), "{err}");
    assert_eq!(reads.load(Ordering::SeqCst), 5);
}
