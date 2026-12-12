---
id: 205
title: "AGE 2D W2D-3B: age-2d-studio Sprite Animation Editor & AI Prompt-to-Anim Pipeline"
status: drafting
parent_design: docs/design/autographics/age-2d-enhancement-roadmap.md
sibling_plan: ../age-examples/docs/plans/063-age-w2d-3b-prompt-anim-roundtrip-and-windrest-critter.md
---

# PLAN-205 — AGE 2D W2D-3B: `age-2d-studio` Sprite Animation Editor & AI Prompt-to-Animation Pipeline

## Goal
Extend `studio2d` / `age-2d-studio` with a dedicated **Sprite Animation Editor** tab and an **AI Prompt-to-Animation Pipeline** combining pluggable AI providers, deterministic Rust post-processing (chroma keying, foot-centroid alignment, palette quantization, batch AutoBump calibration), animation notifies/anchors/sockets, onion-skin preview rendering, and roundtrip persistence (`age.sprite/1`).

## Tasks
- **T1 (`studio2d/sprite_editor.rs`)**: Implement `SPRITE_SHEET_SCHEMA = "age.sprite/1"`, `SpriteFrameMeta`, `SpriteSheetDoc`, and `SpriteAnimEditor` with undo/redo, clip notifies, anchor/socket editing, `render_onion_skin_preview`, and `save`/`load`.
- **T2 (`studio2d/postprocess.rs`)**: Implement deterministic Rust post-processing: `remove_background_chroma`, `slice_and_align_foot_centroid` (`max_foot_jitter_px <= 1.0`), `extract_palette_from_image`, `quantize_palette`, and `calibrate_sheet_autobump`.
- **T3 (`studio2d/ai_anim.rs`)**: Implement `PromptAnimRequest`, `AiAnimProvider` trait, `CloudProviderConfig` (ArkSeedream / NanoBanana / ComfyUI env/config resolution), `OfflineProceduralProvider` deterministic fallback, and `PromptToAnimPipeline::run`.
- **T4 (`studio2d/studio_ui.rs`)**: Add `StudioUiTab::SpriteAnim`, animation clip/frame/notify/socket state fields, and prompt-generation UI actions to `Studio2dUi`.
- **T5 (`studio2d/session.rs`)**: Add `GeneratePromptAnim`, `EditSpriteNotify`, `SetSpriteSocket`, and `CaptureOnionSkin` ops to `Studio2dAction`, plus report fields (`sprite_sheet_clips`, `sprite_max_foot_jitter_px`, `sprite_notifies`, `sprite_sockets`, `onion_skin_captures`) and session execution.
- **T6 (`studio2d/mod.rs`)**: Export `sprite_editor`, `postprocess`, `ai_anim` and add unit tests `postprocess_chroma_key_and_foot_alignment_eliminates_jitter` and `prompt_to_anim_generates_4way_sheet_notifies_autobump_and_onion_skin`.
- **T7 (Verification Gates)**: Run `cargo test --lib studio2d` (4/4) and `cargo test --lib window2d` (3/3) with `$env:CARGO_INCREMENTAL="0"` and zero warnings across touched files in debug + `--release`.
- **T8 (Archive & Merge)**: Archive `PLAN-205`, merge `--no-ff` into `auto-ui` `master`, remove worktree, build release `age-2d-studio.exe`, and update `age-2d-enhancement-roadmap.md`.
