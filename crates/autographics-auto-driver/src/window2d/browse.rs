//! Optional presentation-only zone camera. The fixed controller uses the same
//! camera math, but owns its construction strokes and simulation separately.
use super::{TileMapV2Camera, Window2dSession, WorldPointer};

pub(super) fn clamp(
    cam: &mut TileMapV2Camera,
    visible: [f32; 4],
    [left, top, right, bottom]: [f32; 4],
) {
    let fit = |v: f32, span: f32, min: f32, max: f32| {
        if span >= max - min {
            (min + max - span) * 0.5
        } else {
            v.clamp(min, max - span)
        }
    };
    // The map fills the physical target. Only its unobscured portion
    // must fit: clamping the entire target strands cells behind black bars.
    let [x, y, w, h] = visible;
    let dx = x * cam.width;
    let dy = y * cam.height;
    cam.left = fit(cam.left + dx, w * cam.width, left, right) - dx;
    cam.top = fit(cam.top + dy, h * cam.height, top, bottom) - dy;
}

pub(super) fn pan(cam: &mut TileMapV2Camera, [w, h]: [f32; 2], before: [f32; 2], px: [f32; 2]) {
    cam.left += (before[0] - px[0]) / w * cam.width;
    cam.top += (before[1] - px[1]) / h * cam.height;
}

pub(super) fn zoom_at(
    cam: &mut TileMapV2Camera,
    uv: [f32; 2],
    zoom: &mut f32,
    lines: f32,
    [min, max]: [f32; 2],
) -> Result<bool, String> {
    if !lines.is_finite() {
        return Err("invalid wheel delta".into());
    }
    let next = (*zoom * 1.25f32.powf(lines.clamp(-32.0, 32.0))).clamp(min, max);
    if next == *zoom {
        return Ok(false);
    }
    let point = [cam.left + uv[0] * cam.width, cam.top + uv[1] * cam.height];
    let ratio = *zoom / next;
    cam.width *= ratio;
    cam.height *= ratio;
    cam.left = point[0] - uv[0] * cam.width;
    cam.top = point[1] - uv[1] * cam.height;
    *zoom = next;
    Ok(true)
}

pub(super) struct BrowseCamera {
    initial: [f32; 2],
    bounds: Option<[f32; 4]>,
    zoom: f32,
    pointer: Option<[f32; 2]>,
    drag: Option<[f32; 2]>,
}

impl BrowseCamera {
    pub(super) fn new(initial: [f32; 2]) -> Self {
        Self {
            initial,
            bounds: None,
            zoom: 1.0,
            pointer: None,
            drag: None,
        }
    }
}

impl Window2dSession {
    pub fn has_browse_camera(&self) -> bool {
        self.browse.bounds.is_some()
    }

    pub(super) fn reset_browse_camera(&mut self, center: [f32; 2]) {
        let next = self
            .zone_docs
            .get(&self.current_map)
            .filter(|zone| zone.browse_camera)
            .and_then(|zone| zone.camera_bounds);
        if !self.has_browse_camera() && next.is_none() {
            return;
        }
        let initial = self.browse.initial;
        self.browse = BrowseCamera::new(initial);
        self.browse.bounds = next;
        // Restore baseline dimensions even when leaving a zoomed zone for
        // an ordinary one. The normal warp path has already set its spawn.
        self.cam.width = initial[0];
        self.cam.height = initial[1];
        self.cam.left = center[0] - initial[0] * 0.5;
        self.cam.top = center[1] - initial[1] * 0.5;
        if next.is_some() {
            self.resize_browse_camera(self.viewport);
        }
    }

    pub(super) fn resize_browse_camera(&mut self, size: [u32; 2]) {
        self.browse.pointer = None;
        self.browse.drag = None;
        let Some(bounds) = self.browse.bounds else {
            return;
        };
        if size.contains(&0) {
            return;
        }
        self.viewport = size;
        let visible = self.world_visible_fraction();
        let [w, h] = size.map(|n| n as f32);
        let [iw, ih] = self.browse.initial;
        // Preserve the initial framing across aspect ratios without stretching
        // the grid. Letterbox bars are in physical pixels, above the world.
        let pixels_per_unit = (w * visible[2] / iw).min(h * visible[3] / ih) * self.browse.zoom;
        if pixels_per_unit > 0.0 {
            let new_w = w / pixels_per_unit;
            let new_h = h / pixels_per_unit;
            self.cam.left += (self.cam.width - new_w) * 0.5;
            self.cam.top += (self.cam.height - new_h) * 0.5;
            self.cam.width = new_w;
            self.cam.height = new_h;
            clamp(&mut self.cam, visible, bounds);
        }
    }

    pub(super) fn browse_pointer(&mut self, event: WorldPointer) -> Result<(), String> {
        use WorldPointer::*;
        let Some(bounds) = self.browse.bounds else {
            return Ok(());
        };
        match event {
            Cancel | Leave => {
                self.browse.drag = None;
                if matches!(event, Leave) {
                    self.browse.pointer = None;
                }
                return Ok(());
            }
            Move { position } => {
                if !position.into_iter().all(f32::is_finite) {
                    self.browse.drag = None;
                    self.browse.pointer = None;
                    return Err("invalid pointer position".into());
                }
                self.browse.pointer = Some(position);
            }
            _ => {}
        }
        let Some(px) = self.browse.pointer else {
            return Ok(());
        };
        let size = self.viewport.map(|v| v.max(1) as f32);
        let uv = [px[0] / size[0], px[1] / size[1]];
        let visible = self.world_visible_fraction();
        let [x, y, w, h] = visible;
        if !(x..x + w).contains(&uv[0]) || !(y..y + h).contains(&uv[1]) {
            self.browse.drag = None;
            return Ok(());
        }
        if matches!(event, LeftDown) {
            self.browse.drag = None;
            self.ui_click(px)?;
            return Ok(());
        }
        if self.world_ui_hit(px, self.browse.drag) {
            self.browse.drag = None;
            if let Wheel { lines } = event {
                self.ui_scroll(px, lines);
            }
            return Ok(());
        }
        match event {
            MiddleDown => self.browse.drag = Some(px),
            MiddleUp => self.browse.drag = None,
            Move { .. } if self.browse.drag.is_some() => {
                let from = self.browse.drag.replace(px).unwrap();
                pan(&mut self.cam, size, from, px);
                clamp(&mut self.cam, visible, bounds);
            }
            Wheel { lines } if self.browse.drag.is_none() => {
                if zoom_at(&mut self.cam, uv, &mut self.browse.zoom, lines, [0.5, 4.0])? {
                    clamp(&mut self.cam, visible, bounds);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
