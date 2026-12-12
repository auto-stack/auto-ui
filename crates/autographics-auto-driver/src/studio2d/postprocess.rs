//! Deterministic Rust post-processing for AI-generated & imported sprite sheets:
//! chroma background removal, foot-centroid slicing & alignment (`<= 1px` jitter),
//! palette extraction & quantization, and batch AutoBump calibration.

use std::collections::BTreeMap;

use agp::assets::{encode_png_rgba, ImageData};
use agp::render2d::autobump::{autobump_rect, AutoBumpConfig};
use agp::renderer::capture::sha256_hex;

use super::sprite_editor::SpriteFrameMeta;

#[derive(Clone, Debug)]
pub struct ChromaKeyConfig {
    pub key_rgb: [u8; 3],
    pub tolerance: u8,
}

impl Default for ChromaKeyConfig {
    fn default() -> Self {
        Self {
            key_rgb: [255, 0, 255],
            tolerance: 36,
        }
    }
}

/// Remove solid chroma-key background pixels (`key_rgb` within Manhattan `tolerance`),
/// returning how many foreground/background pixels were keyed to transparent `[0,0,0,0]`.
pub fn remove_background_chroma(img: &mut ImageData, cfg: &ChromaKeyConfig) -> usize {
    let tol = cfg.tolerance as i32;
    let mut cleared = 0usize;
    for px in img.rgba.chunks_exact_mut(4) {
        if px[3] == 0 {
            continue;
        }
        let dr = (px[0] as i32 - cfg.key_rgb[0] as i32).abs();
        let dg = (px[1] as i32 - cfg.key_rgb[1] as i32).abs();
        let db = (px[2] as i32 - cfg.key_rgb[2] as i32).abs();
        if dr.max(dg).max(db) <= tol {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            px[3] = 0;
            cleared += 1;
        }
    }
    cleared
}

/// Slice a sheet into `frame_w x frame_h` cells, compute each frame's bottom foot centroid,
/// align every non-empty frame so its horizontal foot centroid sits on `frame_w / 2` and its
/// lowest opaque pixel sits on `frame_h - 2`, and report `(aligned_img, frame_metas, max_foot_jitter_px)`.
pub fn slice_and_align_foot_centroid(
    img: &ImageData,
    frame_w: u32,
    frame_h: u32,
) -> Result<(ImageData, Vec<SpriteFrameMeta>, f32), String> {
    if frame_w == 0 || frame_h == 0 || img.width < frame_w || img.height < frame_h {
        return Err(format!(
            "postprocess.slice: invalid frame size {frame_w}x{frame_h} for {}x{}",
            img.width, img.height
        ));
    }
    let cols = img.width / frame_w;
    let rows = img.height / frame_h;
    let out_w = cols * frame_w;
    let out_h = rows * frame_h;
    let mut out_rgba = vec![0u8; (out_w * out_h * 4) as usize];
    let mut frames = Vec::with_capacity((cols * rows) as usize);

    let target_foot_y = (frame_h as i32 - 2).max(0);
    let target_center_x = frame_w as f32 * 0.5;
    let mut min_foot = f32::INFINITY;
    let mut max_foot = f32::NEG_INFINITY;

    let mut idx = 0usize;
    for r in 0..rows {
        for c in 0..cols {
            let cell_x = c * frame_w;
            let cell_y = r * frame_h;

            let mut top_y = frame_h;
            let mut bottom_y = 0u32;
            let mut has_opaque = false;
            for ly in 0..frame_h {
                for lx in 0..frame_w {
                    let sp = (((cell_y + ly) * img.width + (cell_x + lx)) * 4) as usize;
                    if img.rgba[sp + 3] > 16 {
                        has_opaque = true;
                        top_y = top_y.min(ly);
                        bottom_y = bottom_y.max(ly);
                    }
                }
            }

            let mut foot_y_px = target_foot_y as f32;
            if has_opaque {
                // Measure bottom-band (feet) centroid over the lowest 3 rows of opaque content.
                let band_start = bottom_y.saturating_sub(2).max(top_y);
                let mut sum_x = 0.0f32;
                let mut count = 0.0f32;
                for ly in band_start..=bottom_y {
                    for lx in 0..frame_w {
                        let sp = (((cell_y + ly) * img.width + (cell_x + lx)) * 4) as usize;
                        if img.rgba[sp + 3] > 16 {
                            sum_x += lx as f32 + 0.5;
                            count += 1.0;
                        }
                    }
                }
                let foot_cx = if count > 0.0 {
                    sum_x / count
                } else {
                    target_center_x
                };
                let dx = (target_center_x - foot_cx).round() as i32;
                let mut dy = target_foot_y - bottom_y as i32;
                // Keep head inside cell top boundary
                if (top_y as i32 + dy) < 0 {
                    dy = -(top_y as i32);
                }

                let mut measured_bottom = 0u32;
                for ly in 0..frame_h {
                    let ny = ly as i32 + dy;
                    if ny < 0 || ny >= frame_h as i32 {
                        continue;
                    }
                    for lx in 0..frame_w {
                        let nx = lx as i32 + dx;
                        if nx < 0 || nx >= frame_w as i32 {
                            continue;
                        }
                        let sp = (((cell_y + ly) * img.width + (cell_x + lx)) * 4) as usize;
                        if img.rgba[sp + 3] == 0 {
                            continue;
                        }
                        let dp = (((cell_y + ny as u32) * out_w + (cell_x + nx as u32)) * 4) as usize;
                        out_rgba[dp..dp + 4].copy_from_slice(&img.rgba[sp..sp + 4]);
                        if img.rgba[sp + 3] > 16 {
                            measured_bottom = measured_bottom.max(ny as u32);
                        }
                    }
                }
                foot_y_px = measured_bottom as f32;
                min_foot = min_foot.min(foot_y_px);
                max_foot = max_foot.max(foot_y_px);
            }

            frames.push(SpriteFrameMeta {
                index: idx,
                rect: [cell_x, cell_y, frame_w, frame_h],
                pivot: [0.5, foot_y_px / frame_h as f32],
                foot_y_px,
                bump: None,
            });
            idx += 1;
        }
    }

    let max_foot_jitter_px = if max_foot >= min_foot {
        max_foot - min_foot
    } else {
        0.0
    };
    let png = encode_png_rgba(out_w, out_h, &out_rgba)?;
    let out_img = ImageData {
        width: out_w,
        height: out_h,
        rgba: out_rgba,
        source_sha256: sha256_hex(&png),
    };
    Ok((out_img, frames, max_foot_jitter_px))
}

/// Extract up to `max_colors` representative opaque colors (bucketed cleanly) for palette lock.
pub fn extract_palette_from_image(img: &ImageData, max_colors: usize) -> Vec<[u8; 4]> {
    let mut counts: BTreeMap<[u8; 3], usize> = BTreeMap::new();
    for px in img.rgba.chunks_exact(4) {
        if px[3] <= 16 {
            continue;
        }
        // Bucket at 8-step granularity so distinct art hues cluster deterministically
        let key = [px[0] & 0xF8, px[1] & 0xF8, px[2] & 0xF8];
        *counts.entry(key).or_default() += 1;
    }
    let mut entries: Vec<([u8; 3], usize)> = counts.into_iter().collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    entries
        .into_iter()
        .take(max_colors.max(1))
        .map(|(rgb, _)| [rgb[0], rgb[1], rgb[2], 255])
        .collect()
}

/// Snap every opaque pixel in `img` to its nearest RGB neighbor in `palette`.
pub fn quantize_palette(img: &mut ImageData, palette: &[[u8; 4]]) -> usize {
    if palette.is_empty() {
        return 0;
    }
    let mut changed = 0usize;
    for px in img.rgba.chunks_exact_mut(4) {
        if px[3] <= 16 {
            continue;
        }
        let mut best = palette[0];
        let mut best_dist = i32::MAX;
        for &cand in palette {
            let dr = px[0] as i32 - cand[0] as i32;
            let dg = px[1] as i32 - cand[1] as i32;
            let db = px[2] as i32 - cand[2] as i32;
            let dist = dr * dr + dg * dg + db * db;
            if dist < best_dist {
                best_dist = dist;
                best = cand;
            }
        }
        if px[0] != best[0] || px[1] != best[1] || px[2] != best[2] {
            px[0] = best[0];
            px[1] = best[1];
            px[2] = best[2];
            changed += 1;
        }
    }
    changed
}

/// Run [`autobump_rect`] across all frames in the aligned sprite sheet.
pub fn calibrate_sheet_autobump(
    img: &ImageData,
    frames: &mut [SpriteFrameMeta],
    cfg: &AutoBumpConfig,
) -> Result<usize, String> {
    let mut calibrated = 0usize;
    for frame in frames.iter_mut() {
        if has_opaque_in_rect(img, frame.rect) {
            let res = autobump_rect(img, frame.rect, cfg)?;
            frame.bump = Some(res.shape);
            calibrated += 1;
        }
    }
    Ok(calibrated)
}

fn has_opaque_in_rect(img: &ImageData, rect: [u32; 4]) -> bool {
    for ly in 0..rect[3] {
        let y = rect[1] + ly;
        if y >= img.height {
            continue;
        }
        for lx in 0..rect[2] {
            let x = rect[0] + lx;
            if x >= img.width {
                continue;
            }
            let p = ((y * img.width + x) * 4) as usize;
            if img.rgba[p + 3] > 16 {
                return true;
            }
        }
    }
    false
}
