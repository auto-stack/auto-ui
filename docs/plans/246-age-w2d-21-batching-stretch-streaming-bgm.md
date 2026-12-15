# PLAN-246: Phase 5 P1 (`W2D-21`) — Unified `CanvasItem` Auto-Batcher, `StretchMode2d`, `ChunkStreamer2d` & Layered BGM

> **Owner**: `auto-ui` (`crates/autographics-prototype/src/{render2d,audio}` + `crates/autographics-auto-driver/src/window2d`)  
> **Phase / Design**: Phase 5 P1 (`W2D-21`), governed by [age-2d-phase5-p1-batching-studio4-design.md](../design/autographics/age-2d-phase5-p1-batching-studio4-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d21` (`branch: plan-246-w2d21`)  
> **Status**: `IN_PROGRESS`

---

## 1. Objectives

1. **Unified 2D Auto-Batcher (`agp::render2d::canvas_batch`)**:
   - `CanvasItem2d`, `CanvasBatchKey`, `CanvasBatch2d`, `CanvasBatchStats`, `CanvasBatcher2d` with frustum culling, `(layer, z_index, y_sort_key, atlas_id, material_id, blend_mode)` deterministic sort, consecutive key merging, and `10,000`-sprite benchmark unit tests (`draw_calls <= 6`, `batch_savings_ratio >= 0.99`).
2. **Multi-Resolution Stretch & Sub-Pixel Camera (`agp::render2d::camera2d`)**:
   - `StretchMode2d`, `StretchAspect2d`, `StretchViewportResult`, `compute_stretch_viewport`, and `Camera2d::snapped_subpixel_origin`.
3. **Chunk Streaming (`agp::render2d::chunk_stream`)**:
   - `ChunkCoord`, `ChunkStreamConfig`, `ChunkStreamDelta`, `ChunkStreamer2d` with distance-prioritized per-frame load budget and far-chunk eviction.
4. **Interactive Layered BGM (`agp::audio::layered_bgm`)**:
   - `BgmLayerSpec`, `LayeredBgmState`, `LayeredBgmMixer` attached to `AudioEngine::layered_bgm`, plus smooth multi-track crossfade unit tests.
5. **`Window2dSession` Integration (`window2d/{schema,mod,script,render,tests}.rs`)**:
   - Load project config (`stretch_mode`, `stretch_aspect`, `base_viewport`, `chunk_stream`, `layered_bgm`), handle `SetStretchMode`, `SetBgmLayers`, `StepBgm`, `RunBatchBenchmark`, render pillarbox/letterbox/expand viewports cleanly, and verify via GPU test `test_w2d21_batcher_stretch_chunk_stream_and_layered_bgm`.

## 2. Acceptance Checklist

- [ ] `cargo test -p agp --lib -- --test-threads=1` passes (`>= 182 passed; 0 failed`), **0 warnings** in `agp`.
- [ ] `cargo test -p autographics-auto-driver --lib window2d -- --test-threads=1` passes (`>= 19 passed; 0 failed`), **0 warnings** in `window2d/*`.
- [ ] Plain `cargo build --release --bin age-2d-window --bin age-2d-studio` exits 0 & binaries synced.
- [ ] Archived & merged `--no-ff` onto `master`, worktree cleaned up.
