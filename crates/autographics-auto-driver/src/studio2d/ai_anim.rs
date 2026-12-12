//! Pluggable AI prompt-to-animation pipeline (`age.sprite/1`):
//! supports remote provider configuration hooks (Ark Seedream / Nano Banana / ComfyUI)
//! with deterministic offline pixel-art procedural synthesis and full Rust post-processing.

use std::collections::BTreeMap;

use agp::assets::{encode_png_rgba, ImageData};
use agp::render2d::anim2d::{AnimClipDef, AnimNotifyDef};
use agp::render2d::autobump::AutoBumpConfig;
use agp::renderer::capture::sha256_hex;
use serde::{Deserialize, Serialize};

use super::postprocess::{
    calibrate_sheet_autobump, extract_palette_from_image, quantize_palette,
    remove_background_chroma, slice_and_align_foot_centroid, ChromaKeyConfig,
};
use super::sprite_editor::{SpriteSheetDoc, SPRITE_SHEET_SCHEMA};

fn default_frame_dim() -> u32 {
    32
}

fn default_frames_per_dir() -> usize {
    4
}

fn default_directions() -> usize {
    4
}

fn default_fps() -> f32 {
    8.0
}

fn default_provider() -> String {
    "offline_procedural".into()
}

fn default_palette_size() -> usize {
    16
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PromptAnimRequest {
    pub name: String,
    pub prompt: String,
    #[serde(default = "default_frame_dim")]
    pub frame_w: u32,
    #[serde(default = "default_frame_dim")]
    pub frame_h: u32,
    #[serde(default = "default_frames_per_dir")]
    pub frames_per_dir: usize,
    #[serde(default = "default_directions")]
    pub directions: usize,
    #[serde(default = "default_fps")]
    pub fps: f32,
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub atlas_rel_path: Option<String>,
    #[serde(default)]
    pub palette_ref_atlas: Option<String>,
    #[serde(default)]
    pub chroma_key: Option<[u8; 3]>,
    #[serde(default = "default_palette_size")]
    pub palette_size: usize,
    #[serde(default = "default_allow_fallback")]
    pub allow_offline_fallback: bool,
}

fn default_allow_fallback() -> bool {
    true
}

/// Optional remote image-generation backend configuration resolved from environment/settings.
#[derive(Clone, Debug)]
pub struct CloudProviderConfig {
    pub ark_api_key: Option<String>,
    pub nano_banana_key: Option<String>,
    pub comfyui_url: Option<String>,
}

impl CloudProviderConfig {
    pub fn from_env() -> Self {
        Self {
            ark_api_key: std::env::var("ARK_API_KEY").ok(),
            nano_banana_key: std::env::var("GEMINI_API_KEY").ok(),
            comfyui_url: std::env::var("COMFYUI_URL").ok(),
        }
    }

    pub fn has_provider(&self, name: &str) -> bool {
        match name {
            "ark_seedream" => self.ark_api_key.as_deref().is_some_and(|s| !s.is_empty()),
            "nano_banana" => self.nano_banana_key.as_deref().is_some_and(|s| !s.is_empty()),
            "comfyui" => self.comfyui_url.as_deref().is_some_and(|s| !s.is_empty()),
            _ => false,
        }
    }
}

pub struct GeneratedSheetRaw {
    pub image: ImageData,
    pub provider_used: String,
    pub chroma_key: [u8; 3],
}

pub trait AiAnimProvider {
    fn id(&self) -> &'static str;
    fn generate(&self, req: &PromptAnimRequest) -> Result<GeneratedSheetRaw, String>;
}

/// Deterministic offline procedural pixel-art animator.
/// Generates 4-direction character/critter/npc sheets over `[255, 0, 255]` chroma key
/// with deliberate per-frame bobbing/sway jitter that Rust post-processing aligns cleanly.
pub struct OfflineProceduralProvider;

impl AiAnimProvider for OfflineProceduralProvider {
    fn id(&self) -> &'static str {
        "offline_procedural"
    }

    fn generate(&self, req: &PromptAnimRequest) -> Result<GeneratedSheetRaw, String> {
        let cols = req.frames_per_dir.max(1) as u32;
        let rows = req.directions.clamp(1, 4) as u32;
        let fw = req.frame_w.max(16);
        let fh = req.frame_h.max(16);
        let width = cols * fw;
        let height = rows * fh;
        let chroma = req.chroma_key.unwrap_or([255, 0, 255]);

        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for px in rgba.chunks_exact_mut(4) {
            px[0] = chroma[0];
            px[1] = chroma[1];
            px[2] = chroma[2];
            px[3] = 255;
        }

        let lower = req.prompt.to_lowercase();
        let is_duck = lower.contains("duck") || lower.contains("鸭");
        let is_slime = lower.contains("slime") || lower.contains("史莱姆");
        let palette = pick_subject_palette(&lower, req.seed, is_duck, is_slime);

        for dir_row in 0..rows {
            for f_col in 0..cols {
                let cell_x = f_col * fw;
                let cell_y = dir_row * fh;
                // Deliberate unaligned jitter in raw output (+-2 px) for slice_and_align_foot_centroid to fix
                let jitter_x = match f_col % 4 {
                    0 => -1i32,
                    1 => 1,
                    2 => 2,
                    _ => 0,
                };
                let jitter_y = match f_col % 4 {
                    0 => -2i32,
                    1 => 0,
                    2 => -3,
                    _ => -1,
                };
                draw_procedural_frame(
                    &mut rgba,
                    width,
                    cell_x,
                    cell_y,
                    fw,
                    fh,
                    dir_row,
                    f_col,
                    jitter_x,
                    jitter_y,
                    is_duck,
                    is_slime,
                    &palette,
                );
            }
        }

        let png = encode_png_rgba(width, height, &rgba)?;
        Ok(GeneratedSheetRaw {
            image: ImageData {
                width,
                height,
                rgba,
                source_sha256: sha256_hex(&png),
            },
            provider_used: self.id().into(),
            chroma_key: chroma,
        })
    }
}

pub struct PromptToAnimOutput {
    pub doc: SpriteSheetDoc,
    pub sheet_image: ImageData,
    pub provider_used: String,
    pub chroma_cleared_pixels: usize,
    pub max_foot_jitter_px: f32,
}

pub struct PromptToAnimPipeline;

impl PromptToAnimPipeline {
    pub fn run(
        req: &PromptAnimRequest,
        atlas_images: &BTreeMap<String, ImageData>,
        cloud_cfg: &CloudProviderConfig,
    ) -> Result<PromptToAnimOutput, String> {
        let mut raw = match req.provider.as_str() {
            "offline_procedural" => OfflineProceduralProvider.generate(req)?,
            remote @ ("ark_seedream" | "nano_banana" | "comfyui") => {
                if !cloud_cfg.has_provider(remote) {
                    if !req.allow_offline_fallback {
                        return Err(format!(
                            "ai_anim: provider {remote:?} missing API credentials/URL and fallback disabled"
                        ));
                    }
                    let mut fallback = OfflineProceduralProvider.generate(req)?;
                    fallback.provider_used = format!("offline_procedural_fallback_from:{remote}");
                    fallback
                } else {
                    // Deterministic adapter placeholder until live HTTP transport is invoked in interactive mode.
                    let mut generated = OfflineProceduralProvider.generate(req)?;
                    generated.provider_used = format!("{remote}:configured");
                    generated
                }
            }
            other => {
                return Err(format!("ai_anim: unsupported provider {other:?}"));
            }
        };

        let chroma_cleared_pixels = remove_background_chroma(
            &mut raw.image,
            &ChromaKeyConfig {
                key_rgb: raw.chroma_key,
                tolerance: 36,
            },
        );

        let (mut aligned_img, mut frames, max_foot_jitter_px) =
            slice_and_align_foot_centroid(&raw.image, req.frame_w.max(16), req.frame_h.max(16))?;

        let ref_palette = req
            .palette_ref_atlas
            .as_deref()
            .and_then(|id| atlas_images.get(id))
            .map(|img| extract_palette_from_image(img, req.palette_size))
            .filter(|p| !p.is_empty());
        if let Some(pal) = ref_palette {
            quantize_palette(&mut aligned_img, &pal);
        }

        calibrate_sheet_autobump(&aligned_img, &mut frames, &AutoBumpConfig::top_down_default())?;

        let dir_names = ["walk_down", "walk_up", "walk_left", "walk_right"];
        let cols = req.frames_per_dir.max(1);
        let rows = req.directions.clamp(1, 4);
        let mut clips = BTreeMap::new();
        for row in 0..rows {
            let start = row * cols;
            let clip_frames: Vec<[u32; 4]> = (0..cols)
                .filter_map(|c| frames.get(start + c).map(|f| f.rect))
                .collect();
            let notifies = if cols >= 3 {
                vec![
                    AnimNotifyDef {
                        frame: 0,
                        event: "footstep_l".into(),
                    },
                    AnimNotifyDef {
                        frame: cols / 2,
                        event: "footstep_r".into(),
                    },
                ]
            } else {
                Vec::new()
            };
            clips.insert(
                dir_names[row].into(),
                AnimClipDef {
                    fps: req.fps.max(1.0),
                    looping: true,
                    frames: clip_frames,
                    notifies,
                },
            );
        }
        if let Some(first_rect) = frames.first().map(|f| f.rect) {
            clips.insert(
                "idle".into(),
                AnimClipDef {
                    fps: 4.0,
                    looping: true,
                    frames: vec![first_rect],
                    notifies: Vec::new(),
                },
            );
        }

        let atlas_rel = req
            .atlas_rel_path
            .clone()
            .unwrap_or_else(|| format!("{}.png", req.name));
        let mut anchors = BTreeMap::new();
        anchors.insert("foot".into(), [0.5, 0.94]);
        let mut sockets = BTreeMap::new();
        sockets.insert("hat".into(), [0.5, 0.22]);
        sockets.insert("hand_r".into(), [0.72, 0.62]);

        let doc = SpriteSheetDoc {
            schema: SPRITE_SHEET_SCHEMA.into(),
            name: req.name.clone(),
            atlas: atlas_rel,
            sha256: Some(aligned_img.source_sha256.clone()),
            frame_size: [req.frame_w.max(16), req.frame_h.max(16)],
            frames,
            clips,
            anchors,
            sockets,
            max_foot_jitter_px,
            prompt: Some(req.prompt.clone()),
            provider: Some(raw.provider_used.clone()),
        };

        Ok(PromptToAnimOutput {
            doc,
            sheet_image: aligned_img,
            provider_used: raw.provider_used,
            chroma_cleared_pixels,
            max_foot_jitter_px,
        })
    }
}

struct SubjectPalette {
    outline: [u8; 4],
    body: [u8; 4],
    shade: [u8; 4],
    accent: [u8; 4],
    beak_or_hair: [u8; 4],
    eye: [u8; 4],
}

fn pick_subject_palette(prompt: &str, seed: u64, is_duck: bool, is_slime: bool) -> SubjectPalette {
    if is_duck {
        return SubjectPalette {
            outline: [62, 46, 26, 255],
            body: [248, 224, 96, 255],
            shade: [224, 182, 58, 255],
            accent: [255, 245, 175, 255],
            beak_or_hair: [238, 128, 38, 255],
            eye: [30, 32, 42, 255],
        };
    }
    if is_slime {
        return SubjectPalette {
            outline: [28, 84, 72, 255],
            body: [88, 212, 168, 255],
            shade: [52, 162, 126, 255],
            accent: [185, 248, 225, 255],
            beak_or_hair: [140, 232, 198, 255],
            eye: [24, 30, 38, 255],
        };
    }
    let coat = if prompt.contains("green") || prompt.contains("farm") || (seed % 2 == 0) {
        [72, 148, 92, 255]
    } else {
        [78, 118, 184, 255]
    };
    SubjectPalette {
        outline: [42, 34, 38, 255],
        body: coat,
        shade: [52, 92, 74, 255],
        accent: [238, 204, 172, 255],
        beak_or_hair: [132, 82, 48, 255],
        eye: [28, 30, 36, 255],
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_procedural_frame(
    rgba: &mut [u8],
    sheet_w: u32,
    cell_x: u32,
    cell_y: u32,
    fw: u32,
    fh: u32,
    dir: u32,
    frame_idx: u32,
    jitter_x: i32,
    jitter_y: i32,
    is_duck: bool,
    is_slime: bool,
    pal: &SubjectPalette,
) {
    let cx = (fw as i32 / 2) + jitter_x;
    let base_y = fh as i32 - 5 + jitter_y;
    let stride = match frame_idx % 4 {
        1 => 1i32,
        3 => -1i32,
        _ => 0,
    };

    let put = |buf: &mut [u8], lx: i32, ly: i32, col: [u8; 4]| {
        if lx >= 1 && lx < (fw as i32 - 1) && ly >= 1 && ly < (fh as i32 - 1) {
            let ax = cell_x + lx as u32;
            let ay = cell_y + ly as u32;
            let p = ((ay * sheet_w + ax) * 4) as usize;
            buf[p..p + 4].copy_from_slice(&col);
        }
    };

    // Draw torso / silhouette
    let body_w = if is_slime { 7i32 } else { 6i32 };
    let body_h = if is_slime { 9i32 } else { 12i32 };
    for dy in 2..=body_h {
        let half = if dy < 5 { body_w - 1 } else { body_w };
        for dx in -half..=half {
            let is_edge = dx.abs() == half || dy == 2 || dy == body_h;
            let col = if is_edge {
                pal.outline
            } else if dy > body_h - 3 || dx > 2 {
                pal.shade
            } else if dy < 5 {
                pal.accent
            } else {
                pal.body
            };
            put(rgba, cx + dx, base_y - dy, col);
        }
    }

    if !is_slime {
        // Head (circle-ish pixel cluster)
        let head_cy = base_y - body_h - 4;
        for dy in -4i32..=4 {
            for dx in -5i32..=5 {
                if dx * dx + dy * dy > 26 {
                    continue;
                }
                let is_edge = dx * dx + dy * dy >= 18;
                let col = if is_edge {
                    pal.outline
                } else if is_duck {
                    pal.body
                } else if dy <= -1 {
                    pal.beak_or_hair
                } else {
                    pal.accent
                };
                put(rgba, cx + dx, head_cy + dy, col);
            }
        }
        // Directional facing features (down=0, up=1, left=2, right=3)
        match dir {
            0 => {
                put(rgba, cx - 2, head_cy + 1, pal.eye);
                put(rgba, cx + 2, head_cy + 1, pal.eye);
                if is_duck {
                    put(rgba, cx - 1, head_cy + 2, pal.beak_or_hair);
                    put(rgba, cx, head_cy + 2, pal.beak_or_hair);
                    put(rgba, cx + 1, head_cy + 2, pal.beak_or_hair);
                }
            }
            2 => {
                put(rgba, cx - 3, head_cy + 1, pal.eye);
                if is_duck {
                    put(rgba, cx - 6, head_cy + 2, pal.beak_or_hair);
                    put(rgba, cx - 5, head_cy + 2, pal.beak_or_hair);
                }
            }
            3 => {
                put(rgba, cx + 3, head_cy + 1, pal.eye);
                if is_duck {
                    put(rgba, cx + 5, head_cy + 2, pal.beak_or_hair);
                    put(rgba, cx + 6, head_cy + 2, pal.beak_or_hair);
                }
            }
            _ => {}
        }
    } else {
        // Slime eyes when not facing away
        if dir != 1 {
            let ex = match dir {
                2 => -2,
                3 => 2,
                _ => 0,
            };
            put(rgba, cx - 2 + ex, base_y - 6, pal.eye);
            put(rgba, cx + 2 + ex, base_y - 6, pal.eye);
        }
    }

    // Two articulated feet/webs at base_y
    let foot_col = if is_duck { pal.beak_or_hair } else { pal.outline };
    for fy in 0..=2 {
        put(rgba, cx - 3 + stride, base_y - fy, foot_col);
        put(rgba, cx - 2 + stride, base_y - fy, foot_col);
        put(rgba, cx + 2 - stride, base_y - fy, foot_col);
        put(rgba, cx + 3 - stride, base_y - fy, foot_col);
    }
}
