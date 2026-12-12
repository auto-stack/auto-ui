---
plan_id: PLAN-201
status: drafting
feature_name: AGE W2D-2A Sprite FX、2D 光影、粒子、Pixel-Perfect Camera2D 与纸娃娃帧事件
author: [Antigravity]
created_at: 2026-12-13
updated_at: 2026-12-13
plan_revision: 1
current_step: 0
total_steps: 9
depends_on: [auto-ui/PLAN-198]
paired_with: [age-examples/PLAN-059]
design_doc: docs/design/autographics/age-2d-enhancement-roadmap.md
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-201: AGE W2D-2A `SpriteFX`、2D 光影、粒子、`Camera2D` 与纸娃娃/帧事件

> **状态**：`drafting 0/9`。依据 [AGE 后 M2 2D 能力增强与《风栖桃源》旗舰路线图](../design/autographics/age-2d-enhancement-roadmap.md) 立项，为 Wave 2D-2 第一包（W2D-2A）引擎与桌面宿主合同，与 [age-examples/PLAN-059](../../../age-examples/docs/plans/059-age-w2d-2a-lighting-particles-paperdoll-examples-and-windrest-upgrade.md) 协同推进。

---

## 实施任务（0/9）

- [ ] **T1 — `SpriteFxCmd` 与 `SpriteFxPipeline`** (`crates/autographics-prototype/src/render2d/sprite_fx.rs`：旋转/Pivot/Alpha·Additive·Multiply 混合/受击闪白·描边高亮·风动摇曳·水面波纹 Shader，完全不破坏 M2 `SpritePipeline`)
- [ ] **T2 — `CanvasModulate` 与 `PointLight2d` / `Lighting2dPass`** (`crates/autographics-prototype/src/render2d/lighting2d.rs`：昼夜色温插值、线性光影离屏图、Multiply 合成与渐隐遮罩)
- [ ] **T3 — `ParticleEmitter2d`** (`crates/autographics-prototype/src/render2d/particles2d.rs`：Rain/Snow/Petals/Fireflies/SoilBurst/WaterSplash 确定性粒子预设与并发发射)
- [ ] **T4 — Pixel-Perfect `Camera2d`** (`crates/autographics-prototype/src/render2d/camera2d.rs`：死区平滑跟随、边界钳制、像素网格对齐缩放、Trauma 震屏与过场淡入淡出)
- [ ] **T5 — `SpriteAnimGraph`、`AnimNotify` 与 `PaperDollRig`** (`crates/autographics-prototype/src/render2d/anim2d.rs`：状态机、4/8 向自动镜像、帧事件单次触发与 6 层纸娃娃合成)
- [ ] **T6 — `agp::render2d` 导出与 `age-2d-window` (`window2d.rs`) 集成**
- [ ] **T7 — `agp` 与 `window2d` 全量单元测试与 GPU 离屏像素验证** (`plan201_w2d_2a_fx_lighting_anim` + M2/W2D-1A/W2D-1B 零回退 + 零告警)
- [ ] **T8 — 跨仓联调 `age-examples/PLAN-059`** (`verify_w2d_2a.py` + 《风栖桃源》W2D-2A 升级全绿)
- [ ] **T9 — 独立复审、归档、合并与工作树清理**
