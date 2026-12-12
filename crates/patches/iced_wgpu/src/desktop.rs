//! Single-output desktop lifecycle. The broker and Iced draw on the
//! same event-loop thread. Never retain application handles for tracing.
use crate::{Renderer, core, graphics::mesh, text};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicUsize, Ordering};

thread_local! {
    static RETIRE: Cell<bool> = const { Cell::new(false) };
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static SLOT: Cell<Option<u64>> = const { Cell::new(None) };
    static OWNERS: RefCell<FxHashMap<u64, Owner>> = RefCell::default();
}

#[derive(Default)]
struct Owner {
    meshes: FxHashSet<mesh::Id>,
    text: FxHashSet<text::Id>,
    images: FxHashSet<core::image::Id>,
    drawn: FxHashSet<core::image::Id>,
    retiring: bool,
}

pub(crate) fn active() -> bool {
    ACTIVE.get()
}

pub(crate) fn tiled() -> bool {
    static DISABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    active()
        && !*DISABLE.get_or_init(|| {
            std::env::var_os("AUTO_OS_RQ_METRICS").is_some()
                && std::env::var_os("AUTO_OS_RQ_FULL_MSAA").is_some()
        })
}

pub(crate) fn reset_draws() {
    if active() {
        OWNERS.with_borrow_mut(|owners| {
            for owner in owners.values_mut() {
                owner.drawn.clear();
            }
        });
    }
}

pub(crate) fn activate() {
    ACTIVE.set(true);
}

// Draw scopes only run in diagnostic mode.
pub fn trace_slot(slot: u64, draw: impl FnOnce()) {
    struct Reset(Option<u64>);
    impl Drop for Reset {
        fn drop(&mut self) {
            SLOT.set(self.0);
        }
    }
    let _reset = Reset(SLOT.replace(Some(slot)));
    draw();
}

#[cfg(feature = "geometry")]
pub(crate) fn observe(cache: &crate::geometry::Cache) {
    let Some(slot) = SLOT.get() else { return };
    OWNERS.with_borrow_mut(|owners| {
        let owner = owners.entry(slot).or_default();
        if let Some(mesh) = &cache.meshes {
            let _ = owner.meshes.insert(mesh.id());
        }
        if let Some(text) = &cache.text {
            let _ = owner.text.insert(text.id);
        }
    });
}

pub(crate) fn observe_image(id: core::image::Id) {
    let Some(slot) = SLOT.get() else { return };
    OWNERS.with_borrow_mut(|owners| {
        let owner = owners.entry(slot).or_default();
        let _ = owner.images.insert(id);
        let _ = owner.drawn.insert(id);
    });
}

pub(crate) fn needs_retirement() -> bool {
    RETIRE.get()
}

pub(crate) fn end_session() {
    ACTIVE.set(false);
    RETIRE.set(false);
    OWNERS.with_borrow_mut(|owners| owners.clear());
}

pub fn retire(slot: u64, trace: bool) {
    RETIRE.set(true);
    if !trace {
        return;
    }
    OWNERS.with_borrow_mut(|owners| {
        let owner = owners.entry(slot).or_default();
        owner.retiring = true;
        eprintln!(
            "[rq-retire] slot={slot} meshes={} text={} images={}",
            owner.meshes.len(),
            owner.text.len(),
            owner.images.len()
        );
    });
}

static PENDING: AtomicUsize = AtomicUsize::new(0);

// Also poll in ordinary (non-tracing) sessions. Closing the last active
// window may otherwise leave the device idle with the last frame in flight.
pub(crate) fn finish_frame(renderer: &Renderer) {
    if RETIRE.take() {
        let _ = PENDING.fetch_add(1, Ordering::Relaxed);
        renderer.engine.queue.on_submitted_work_done(|| {
            let _ = PENDING.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

// Called after trim and submit. Cache absence proves the renderer relinquished
// its references. Queue completion bounds the lifetime of in-flight commands.
// A shared atlas may still be resident and reusable after this point.
pub(crate) fn submitted(renderer: &Renderer, seq: u64) {
    OWNERS.with_borrow_mut(|owners| {
        // Glyph masks are shared between applications. A live reference
        // must come from an actual draw in this frame, not an old cache hit.
        let mut shared = FxHashSet::default();
        for owner in owners.values_mut() {
            if owner.retiring {
                owner.drawn.clear();
            } else {
                shared.extend(owner.drawn.drain());
            }
        }
        owners.retain(|&slot, owner| {
            owner.meshes.retain(|id| renderer.triangle.contains(id));
            owner.text.retain(|id| renderer.text.contains(id));
            #[cfg(feature = "image")]
            owner
                .images
                .retain(|id| renderer.image_cache.borrow().contains(id));
            if !owner.retiring {
                return true;
            }
            let reused = owner.images.intersection(&shared).count();
            let live =
                owner.meshes.len() + owner.text.len() + owner.images.len()
                    - reused;
            if live != 0 {
                eprintln!("[rq-pending] slot={slot} seq={seq} live={live}");
                return true;
            }
            let _ = PENDING.fetch_add(1, Ordering::Relaxed);
            renderer.engine.queue.on_submitted_work_done(move || {
                eprintln!(
                    "[rq-retired] slot={slot} seq={seq} live=0 shared={reused}"
                );
                let _ = PENDING.fetch_sub(1, Ordering::Relaxed);
            });
            false
        });
    });
}

pub(crate) fn poll(renderer: &Renderer) {
    if PENDING.load(Ordering::Relaxed) > 0 {
        let _ = renderer.engine.device.poll(wgpu::PollType::Poll);
    }
}
