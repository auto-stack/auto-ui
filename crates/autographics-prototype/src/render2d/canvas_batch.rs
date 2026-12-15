//! Unified 2D `CanvasItem` frustum culler, deterministic depth/material sorter,
//! and consecutive state-key auto-batcher (`W2D-21`).

use super::sprite_fx::SpriteBlendMode;

/// Renderable 2D sprite/item submitted into [`CanvasBatcher2d`].
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasItem2d {
    pub layer: i32,
    pub z_index: i32,
    pub y_sort_key: f32,
    pub atlas_id: String,
    pub material_id: u32,
    pub blend_mode: SpriteBlendMode,
    /// Destination rect `[x, y, w, h]` in world or canvas space.
    pub rect: [f32; 4],
    /// Normalized source UV `[u0, v0, u1, v1]`.
    pub uv: [f32; 4],
    pub tint: [f32; 4],
    pub rotation: f32,
}

/// GPU pipeline/state key shared across consecutive merged draw items.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CanvasBatchKey {
    pub layer: i32,
    pub atlas_id: String,
    pub material_id: u32,
    pub blend_mode: SpriteBlendMode,
}

/// Merged draw batch sharing one [`CanvasBatchKey`].
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasBatch2d {
    pub key: CanvasBatchKey,
    pub items: Vec<CanvasItem2d>,
}

/// Telemetry from [`CanvasBatcher2d::flush_sorted`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanvasBatchStats {
    pub submitted_items: usize,
    pub culled_items: usize,
    pub draw_calls: usize,
    pub batch_savings_ratio: f32,
}

fn blend_rank(mode: SpriteBlendMode) -> u8 {
    match mode {
        SpriteBlendMode::Alpha => 0,
        SpriteBlendMode::Additive => 1,
        SpriteBlendMode::Multiply => 2,
    }
}

fn rects_intersect(a: [f32; 4], b: [f32; 4]) -> bool {
    let a_x1 = a[0] + a[2].max(0.0);
    let a_y1 = a[1] + a[3].max(0.0);
    let b_x1 = b[0] + b[2].max(0.0);
    let b_y1 = b[1] + b[3].max(0.0);
    a[0] <= b_x1 && a_x1 >= b[0] && a[1] <= b_y1 && a_y1 >= b[1]
}

/// Accumulates arbitrary 2D canvas items, culls against viewport, sorts cleanly,
/// and coalesces consecutive matching state keys into minimal draw batches.
#[derive(Clone, Debug, Default)]
pub struct CanvasBatcher2d {
    queue: Vec<CanvasItem2d>,
}

impl CanvasBatcher2d {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            queue: Vec::with_capacity(cap),
        }
    }

    pub fn submit(&mut self, item: CanvasItem2d) {
        self.queue.push(item);
    }

    pub fn clear(&mut self) {
        self.queue.clear();
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Frustum-culls queued items against optional `view_rect = [left, top, w, h]`,
    /// sorts by `(layer, z_index, y_sort_key, atlas_id, material_id, blend_mode)`,
    /// and merges consecutive items sharing identical [`CanvasBatchKey`].
    pub fn flush_sorted(&mut self, view_rect: Option<[f32; 4]>) -> (Vec<CanvasBatch2d>, CanvasBatchStats) {
        let submitted_items = self.queue.len();
        let mut visible: Vec<CanvasItem2d> = match view_rect {
            Some(vr) => self
                .queue
                .drain(..)
                .filter(|item| rects_intersect(item.rect, vr))
                .collect(),
            None => self.queue.drain(..).collect(),
        };
        let visible_count = visible.len();
        let culled_items = submitted_items.saturating_sub(visible_count);

        visible.sort_by(|a, b| {
            a.layer
                .cmp(&b.layer)
                .then_with(|| a.z_index.cmp(&b.z_index))
                .then_with(|| a.y_sort_key.total_cmp(&b.y_sort_key))
                .then_with(|| a.atlas_id.cmp(&b.atlas_id))
                .then_with(|| a.material_id.cmp(&b.material_id))
                .then_with(|| blend_rank(a.blend_mode).cmp(&blend_rank(b.blend_mode)))
        });

        let mut batches: Vec<CanvasBatch2d> = Vec::new();
        for item in visible {
            let key = CanvasBatchKey {
                layer: item.layer,
                atlas_id: item.atlas_id.clone(),
                material_id: item.material_id,
                blend_mode: item.blend_mode,
            };
            if let Some(last) = batches.last_mut() {
                if last.key == key {
                    last.items.push(item);
                    continue;
                }
            }
            batches.push(CanvasBatch2d {
                key,
                items: vec![item],
            });
        }

        let draw_calls = batches.len();
        let batch_savings_ratio = if visible_count > 0 {
            1.0 - (draw_calls as f32 / visible_count as f32)
        } else {
            0.0
        };
        (
            batches,
            CanvasBatchStats {
                submitted_items,
                culled_items,
                draw_calls,
                batch_savings_ratio,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_batcher_merges_10000_sprites_across_3_atlases_into_minimal_draws() {
        let mut batcher = CanvasBatcher2d::with_capacity(10_000);
        let atlases = ["terrain", "characters", "props"];
        for i in 0..10_000usize {
            batcher.submit(CanvasItem2d {
                layer: 0,
                z_index: 0,
                y_sort_key: 0.0,
                atlas_id: atlases[i % 3].to_string(),
                material_id: 0,
                blend_mode: SpriteBlendMode::Alpha,
                rect: [(i % 100) as f32 * 0.5, (i / 100) as f32 * 0.5, 0.5, 0.5],
                uv: [0.0, 0.0, 1.0, 1.0],
                tint: [1.0, 1.0, 1.0, 1.0],
                rotation: 0.0,
            });
        }
        let (batches, stats) = batcher.flush_sorted(None);
        assert_eq!(stats.submitted_items, 10_000);
        assert_eq!(stats.culled_items, 0);
        assert_eq!(batches.len(), 3);
        assert!(stats.draw_calls <= 6);
        assert!(stats.batch_savings_ratio >= 0.99);
    }

    #[test]
    fn canvas_batcher_respects_layer_z_ysort_and_frustum_culling() {
        let mut batcher = CanvasBatcher2d::new();
        // Outside frustum -> culled
        batcher.submit(CanvasItem2d {
            layer: 0,
            z_index: 0,
            y_sort_key: 1.0,
            atlas_id: "a".into(),
            material_id: 0,
            blend_mode: SpriteBlendMode::Alpha,
            rect: [50.0, 50.0, 1.0, 1.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            tint: [1.0; 4],
            rotation: 0.0,
        });
        // Higher y_sort_key in same layer
        batcher.submit(CanvasItem2d {
            layer: 1,
            z_index: 0,
            y_sort_key: 8.0,
            atlas_id: "b".into(),
            material_id: 0,
            blend_mode: SpriteBlendMode::Alpha,
            rect: [2.0, 2.0, 1.0, 1.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            tint: [1.0; 4],
            rotation: 0.0,
        });
        // Lower y_sort_key in same layer
        batcher.submit(CanvasItem2d {
            layer: 1,
            z_index: 0,
            y_sort_key: 3.0,
            atlas_id: "b".into(),
            material_id: 0,
            blend_mode: SpriteBlendMode::Alpha,
            rect: [4.0, 2.0, 1.0, 1.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            tint: [1.0; 4],
            rotation: 0.0,
        });
        let (batches, stats) = batcher.flush_sorted(Some([0.0, 0.0, 20.0, 12.0]));
        assert_eq!(stats.submitted_items, 3);
        assert_eq!(stats.culled_items, 1);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].items[0].y_sort_key, 3.0);
        assert_eq!(batches[0].items[1].y_sort_key, 8.0);
    }
}
