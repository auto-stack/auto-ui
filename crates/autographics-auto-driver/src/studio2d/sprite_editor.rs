//! Native `age-2d-studio` Sprite Animation Editor (`age.sprite/1`).
//!
//! Manages sprite sheet frames, named animation clips (`AnimClipDef`), frame
//! notifies, socket/anchor metadata, undo/redo history, and CPU onion-skin
//! preview composition for `IcedSurface` / PNG capture.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use agp::assets::{encode_png_rgba, ImageData};
use agp::render2d::anim2d::{AnimClipDef, AnimNotifyDef};
use agp::render2d::autobump::BumpShape;
use agp::render2d::tileset::{is_safe_relative, resolve_safe_relative};
use agp::renderer::capture::sha256_hex;
use serde::{Deserialize, Serialize};

pub const SPRITE_SHEET_SCHEMA: &str = "age.sprite/1";

/// Per-frame geometric and collision metadata inside a sprite sheet.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpriteFrameMeta {
    pub index: usize,
    pub rect: [u32; 4],
    pub pivot: [f32; 2],
    pub foot_y_px: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bump: Option<BumpShape>,
}

/// Complete serializable sprite-sheet authoring document (`age.sprite/1`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpriteSheetDoc {
    pub schema: String,
    pub name: String,
    pub atlas: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub frame_size: [u32; 2],
    pub frames: Vec<SpriteFrameMeta>,
    pub clips: BTreeMap<String, AnimClipDef>,
    #[serde(default)]
    pub anchors: BTreeMap<String, [f32; 2]>,
    #[serde(default)]
    pub sockets: BTreeMap<String, [f32; 2]>,
    pub max_foot_jitter_px: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

impl SpriteSheetDoc {
    pub fn empty(name: impl Into<String>, atlas: impl Into<String>, frame_size: [u32; 2]) -> Self {
        Self {
            schema: SPRITE_SHEET_SCHEMA.into(),
            name: name.into(),
            atlas: atlas.into(),
            sha256: None,
            frame_size,
            frames: Vec::new(),
            clips: BTreeMap::new(),
            anchors: BTreeMap::new(),
            sockets: BTreeMap::new(),
            max_foot_jitter_px: 0.0,
            prompt: None,
            provider: None,
        }
    }

    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.schema != SPRITE_SHEET_SCHEMA {
            issues.push(format!(
                "sprite.schema expected {SPRITE_SHEET_SCHEMA}, got {}",
                self.schema
            ));
        }
        if !is_safe_relative(&self.atlas) {
            issues.push(format!("sprite.atlas unsafe path: {}", self.atlas));
        }
        if self.frames.is_empty() {
            issues.push("sprite sheet has no frames".into());
        }
        if self.clips.is_empty() {
            issues.push("sprite sheet has no animation clips".into());
        }
        for (clip_name, clip) in &self.clips {
            if clip.frames.is_empty() {
                issues.push(format!("clip {clip_name:?} has no frames"));
            }
            for n in &clip.notifies {
                if n.frame >= clip.frames.len() {
                    issues.push(format!(
                        "clip {clip_name:?} notify {:?} frame {} out of bounds ({})",
                        n.event,
                        n.frame,
                        clip.frames.len()
                    ));
                }
            }
        }
        issues
    }
}

/// Stateful editor for [`SpriteSheetDoc`] with bounded undo/redo history.
pub struct SpriteAnimEditor {
    pub doc: SpriteSheetDoc,
    undo_stack: Vec<SpriteSheetDoc>,
    redo_stack: Vec<SpriteSheetDoc>,
}

impl SpriteAnimEditor {
    pub fn new(doc: SpriteSheetDoc) -> Self {
        Self {
            doc,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    fn snapshot(&mut self) {
        if self.undo_stack.len() >= 64 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.doc.clone());
        self.redo_stack.clear();
    }

    pub fn set_doc(&mut self, doc: SpriteSheetDoc) {
        self.snapshot();
        self.doc = doc;
    }

    pub fn add_notify(
        &mut self,
        clip_name: &str,
        frame: usize,
        event: impl Into<String>,
    ) -> Result<(), String> {
        let Some(clip) = self.doc.clips.get(clip_name) else {
            return Err(format!("sprite_editor: unknown clip {clip_name:?}"));
        };
        if frame >= clip.frames.len() {
            return Err(format!(
                "sprite_editor: notify frame {frame} out of range for clip {clip_name:?} ({})",
                clip.frames.len()
            ));
        }
        let event = event.into();
        self.snapshot();
        if let Some(clip_mut) = self.doc.clips.get_mut(clip_name) {
            if let Some(existing) = clip_mut.notifies.iter_mut().find(|n| n.frame == frame && n.event == event) {
                existing.event = event;
            } else {
                clip_mut.notifies.push(AnimNotifyDef { frame, event });
            }
        }
        Ok(())
    }

    pub fn set_anchor(&mut self, name: impl Into<String>, offset: [f32; 2]) {
        self.snapshot();
        self.doc.anchors.insert(name.into(), offset);
    }

    pub fn set_socket(&mut self, name: impl Into<String>, offset: [f32; 2]) {
        self.snapshot();
        self.doc.sockets.insert(name.into(), offset);
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.doc.clone());
            self.doc = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.doc.clone());
            self.doc = next;
            true
        } else {
            false
        }
    }

    /// Composite a zoomed preview image showing previous frame (cool blue onion skin),
    /// next frame (warm coral onion skin), current frame, and registered sockets/pivot.
    pub fn render_onion_skin_preview(
        &self,
        sheet_img: &ImageData,
        clip_name: &str,
        frame_idx: usize,
    ) -> Result<ImageData, String> {
        let clip = self
            .doc
            .clips
            .get(clip_name)
            .ok_or_else(|| format!("onion_skin: unknown clip {clip_name:?}"))?;
        if clip.frames.is_empty() {
            return Err(format!("onion_skin: clip {clip_name:?} is empty"));
        }
        let idx = frame_idx.min(clip.frames.len() - 1);
        let cur_rect = clip.frames[idx];
        let fw = cur_rect[2].max(1);
        let fh = cur_rect[3].max(1);
        let scale = 4u32;
        let out_w = fw * scale;
        let out_h = fh * scale;

        let mut rgba = vec![0u8; (out_w * out_h * 4) as usize];
        // Subtle checkerboard editor backdrop
        for y in 0..out_h {
            for x in 0..out_w {
                let dark = ((x / 8) + (y / 8)) % 2 == 0;
                let v = if dark { 28u8 } else { 36u8 };
                let p = ((y * out_w + x) * 4) as usize;
                rgba[p..p + 4].copy_from_slice(&[v, v + 2, v + 6, 255]);
            }
        }

        if idx > 0 {
            blit_scaled_tinted(
                sheet_img,
                clip.frames[idx - 1],
                &mut rgba,
                out_w,
                scale,
                [110, 185, 255],
                0.35,
            );
        }
        if idx + 1 < clip.frames.len() {
            blit_scaled_tinted(
                sheet_img,
                clip.frames[idx + 1],
                &mut rgba,
                out_w,
                scale,
                [255, 130, 120],
                0.28,
            );
        }
        blit_scaled_tinted(
            sheet_img,
            cur_rect,
            &mut rgba,
            out_w,
            scale,
            [255, 255, 255],
            1.0,
        );

        // Draw registered socket markers so authoring overlays are visually inspectable.
        for offset in self.doc.sockets.values() {
            let sx = ((offset[0].clamp(0.0, 1.0) * fw as f32) as u32).min(fw - 1) * scale;
            let sy = ((offset[1].clamp(0.0, 1.0) * fh as f32) as u32).min(fh - 1) * scale;
            draw_cross(&mut rgba, out_w, out_h, sx + scale / 2, sy + scale / 2, [64, 245, 220, 255]);
        }

        let png = encode_png_rgba(out_w, out_h, &rgba)?;
        Ok(ImageData {
            width: out_w,
            height: out_h,
            rgba,
            source_sha256: sha256_hex(&png),
        })
    }

    pub fn save(
        &mut self,
        work_dir: &Path,
        json_rel: &str,
        sheet_img: Option<&ImageData>,
    ) -> Result<Vec<String>, String> {
        let mut saved = Vec::new();
        if let Some(img) = sheet_img {
            let png_path = resolve_safe_relative(work_dir, &self.doc.atlas)?;
            if let Some(parent) = png_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("sprite.mkdir: {e}"))?;
            }
            let png = encode_png_rgba(img.width, img.height, &img.rgba)?;
            self.doc.sha256 = Some(sha256_hex(&png));
            fs::write(&png_path, &png)
                .map_err(|e| format!("sprite.write png {}: {e}", png_path.display()))?;
            saved.push(png_path.to_string_lossy().into_owned());
        }

        let json_path = resolve_safe_relative(work_dir, json_rel)?;
        if let Some(parent) = json_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("sprite.mkdir: {e}"))?;
        }
        let bytes = serde_json::to_vec_pretty(&self.doc)
            .map_err(|e| format!("sprite.serialize: {e}"))?;
        fs::write(&json_path, &bytes)
            .map_err(|e| format!("sprite.write json {}: {e}", json_path.display()))?;
        saved.push(json_path.to_string_lossy().into_owned());
        Ok(saved)
    }

    pub fn load(work_dir: &Path, json_rel: &str) -> Result<Self, String> {
        let p = resolve_safe_relative(work_dir, json_rel)?;
        let raw = fs::read_to_string(&p)
            .map_err(|e| format!("sprite.read {}: {e}", p.display()))?;
        let doc: SpriteSheetDoc = serde_json::from_str(&raw)
            .map_err(|e| format!("sprite.parse {}: {e}", p.display()))?;
        Ok(Self::new(doc))
    }
}

fn blit_scaled_tinted(
    src: &ImageData,
    rect: [u32; 4],
    dst: &mut [u8],
    dst_w: u32,
    scale: u32,
    tint: [u8; 3],
    opacity: f32,
) {
    for sy in 0..rect[3] {
        let ay = rect[1] + sy;
        if ay >= src.height {
            continue;
        }
        for sx in 0..rect[2] {
            let ax = rect[0] + sx;
            if ax >= src.width {
                continue;
            }
            let sp = ((ay * src.width + ax) * 4) as usize;
            let sa = src.rgba[sp + 3] as f32 / 255.0;
            if sa <= 0.01 {
                continue;
            }
            let sr = if tint == [255, 255, 255] {
                src.rgba[sp] as f32
            } else {
                (src.rgba[sp] as f32 * 0.35) + (tint[0] as f32 * 0.65)
            };
            let sg = if tint == [255, 255, 255] {
                src.rgba[sp + 1] as f32
            } else {
                (src.rgba[sp + 1] as f32 * 0.35) + (tint[1] as f32 * 0.65)
            };
            let sb = if tint == [255, 255, 255] {
                src.rgba[sp + 2] as f32
            } else {
                (src.rgba[sp + 2] as f32 * 0.35) + (tint[2] as f32 * 0.65)
            };
            let eff_a = (sa * opacity).clamp(0.0, 1.0);
            for oy in 0..scale {
                for ox in 0..scale {
                    let dx = sx * scale + ox;
                    let dy = sy * scale + oy;
                    let dp = ((dy * dst_w + dx) * 4) as usize;
                    let dr = dst[dp] as f32;
                    let dg = dst[dp + 1] as f32;
                    let db = dst[dp + 2] as f32;
                    dst[dp] = (sr * eff_a + dr * (1.0 - eff_a)).round().clamp(0.0, 255.0) as u8;
                    dst[dp + 1] = (sg * eff_a + dg * (1.0 - eff_a)).round().clamp(0.0, 255.0) as u8;
                    dst[dp + 2] = (sb * eff_a + db * (1.0 - eff_a)).round().clamp(0.0, 255.0) as u8;
                    dst[dp + 3] = 255;
                }
            }
        }
    }
}

fn draw_cross(rgba: &mut [u8], w: u32, h: u32, cx: u32, cy: u32, color: [u8; 4]) {
    for d in -2i32..=2 {
        let px = cx as i32 + d;
        if px >= 0 && (px as u32) < w {
            let i = ((cy * w + px as u32) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&color);
        }
        let py = cy as i32 + d;
        if py >= 0 && (py as u32) < h {
            let i = (((py as u32) * w + cx) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&color);
        }
    }
}
