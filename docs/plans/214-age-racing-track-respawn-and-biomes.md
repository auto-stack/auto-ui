---
id: 214
title: "AGE Racing F1.12: General Track Respawn & Biome Stage Meta"
status: pending
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: ../age-examples/docs/plans/072-age-racing-four-new-world-tracks.md
---

# PLAN-214 — 通用赛道高度跌落复位与多地貌元信息

## 目标
支撑《地平线》式的世界巡回多地貌赛道（含高空浮空群岛 `y=30..70` 与 10 车都市赛道）：将硬编码 `y < -1.8` 的出界判定升级为基于赛道采样高度的 `y < track_height(s) - rally.respawn_drop`（默认 `6.0`），并在清单与 HUD 展现赛道地貌标签。

## 检查清单
- [ ] **T1 (`rally.rs` + `race.rs`)**：在 `RallyManifest` 与 `RallyStageEntry` 增加可选 `respawn_drop`（默认 `6.0`）与 `biome` 字段；在有 `RaceTrack` 时采用当前投影高度减去 `respawn_drop` 判定跌落出界（无轨迹时保持旧阈值兼容）；HUD 页眉展示地貌标签。
- [ ] **T2 (`verify` & 协同 `age-examples/PLAN-072`)**：验证 7 条赛道（含 10 车霓虹都市与 `y=30..70` 浮空群岛）全流程 `avg_frame_ms < 16.6`，Easy 全部第 1 且 0 重生，Normal 进前半区，`verify_wave2_gate.py --controls` 零像素差。
- [ ] **T3 (Review & Archive)**：独立复审、归档、合并清理。
