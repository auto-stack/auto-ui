---
id: 214
title: "AGE Racing F1.12: General Track Respawn & Biome Stage Meta"
status: archived
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: ../age-examples/docs/plans/072-age-racing-four-new-world-tracks.md
---

# PLAN-214 — 通用赛道高度跌落复位与多地貌元信息

## 目标
支撑《地平线》式的世界巡回多地貌赛道（含高空浮空群岛 `y=30..70` 与 10 车都市赛道）：将硬编码 `y < -1.8` 的出界判定升级为基于赛道采样高度的 `y < track_height(s) - rally.respawn_drop`（默认 `6.0`），并在清单与 HUD 展现赛道地貌标签。

## 检查清单
- [x] **T1 (`rally.rs` + `race.rs`)**：在 `RallyManifest` 与 `RallyStageEntry` 增加可选 `respawn_drop`（默认 `6.0`）与 `biome` 字段；在有 `RaceTrack` 时采用 `RaceDirector::player_track_height()` 减去 `respawn_drop` 判定跌落出界（无轨迹时保持 `-1.8`/`0.25` 阈值兼容）；HUD 页眉展示 `[BIOME · DIFFICULTY]`，TrackSelect 扩展至 7 赛道、Results 支持 10 车双栏结算表、`Digit1..Digit7` 切赛道、`rally_biome` smoke JSON。
- [x] **T2 (`verify` & 协同 `age-examples/PLAN-072`)**：
  - `cargo test --bin age-3d-window`: `53 passed; 0 failed`（含 `offtrack_drop_uses_track_height_for_high_altitude_tracks`）。
  - `cargo build --release --bin age-3d-window --bin age-scene-player`: 0 warnings in `age-3d-window`。
  - `verify_f1_rally_playable.py`: 7 条赛道全通过（`Easy(1ST)=[53.58s, 81.02s, 127.68s, 70.40s, 70.17s, 65.13s, 73.47s]`, `Normal=[P1/6, P2/6, P1/4, P1/8, P1/10, P1/7, P1/5]`, `FPS=[172.6, 182.6, 233.4, 140.4, 134.8, 140.6, 184.0]`, `AC=484.1fps`）。
  - `verify_wave2_gate.py --controls`: `verify_game_assets()`, 14 paired `av/ac/a2r` states (`rally-idle/boost/crest/brake/lap/missed-gate/restart` + `fps-*` + `raycast-pick` + `vehicle-drive` + `skin-blend`), `game_oracles()`, and `negative/*` 全部通过（注：嵌套 `regressions/verify_wave1_gate` 因主库既有无关 `examples/2d/example.json missing` 退出 1）。
- [x] **T3 (Review & Archive)**：独立复审 `APPROVED`，归档至 `docs/plans/archive/` 并 `--no-ff` 合入 `master`。
