---
plan_id: PLAN-156
status: done
feature_name: AGE 3/4 斜俯视角 Y-Sort 四通道渲染器与精灵帧动画公共模块（oblique2d）
author: [Antigravity]
created_at: 2026-12-08
updated_at: 2026-12-08
---

# PLAN-156：AGE `agp::render2d::oblique2d` 引擎模块

## 1. 目标

将 3/4 斜俯视角游戏所需的**四通道 Y-Sort 渲染管线**（`Ground → Overlays → Y-Sorted Entities → Atmosphere`）与**多帧精灵动画采样器**（`SpriteAnimClip`）沉淀为 AGE 公共引擎模块 `agp::render2d::oblique2d`，支持最大 `2048×2048` RGBA8 图集与最多 `4096` 实例合批绘制。

## 2. 执行任务

- [x] T-01：实现 `experimental/autographics-prototype/src/render2d/oblique2d.rs` 并在 `render2d/mod.rs` 导出公共接口
- [x] T-02：补齐单元测试与离屏 wgpu 渲染测试（`sprite_anim_clip_cycles_frames`、`ysort_orders_back_to_front`、`oblique2d_renderer_draws_offscreen_frame`）
- [x] T-03：由 `age-examples/games/fengqi-haven`（PLAN-032）实际消费并通过全量回归
- [x] T-04：新增 `experimental/autographics-prototype/src/audio/mod.rs`（`agp::audio::AudioEngine`，基于 `kira 0.9` 支持循环 BGM、One-Shot SFX、对话语音轨与 BGM 自动压低 ducking、静音与无声卡安全降级）
