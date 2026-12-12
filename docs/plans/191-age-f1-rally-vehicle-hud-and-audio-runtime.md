---
plan_id: PLAN-191
status: drafting
feature_name: AGE F1 赛车可玩化引擎底座（漂移物理 + 2D Rally HUD + 多通道音频 + Wave3 直启宿主）
author: [Antigravity]
created_at: 2026-12-12
updated_at: 2026-12-12
plan_revision: 1
current_step: 0
total_steps: 8
depends_on: [auto-ui/PLAN-176, auto-ui/PLAN-178, auto-ui/PLAN-190]
paired_with: [age-examples/PLAN-049]
design_doc: docs/design/autographics/age-3d-flagship-playability-overhaul.md
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-008]
---

# PLAN-191: AGE F1 赛车可玩化引擎底座（`arcade_rally_3d` 配套）

> **状态**：`drafting 0/8`。按 [AGE 3D 旗舰示例可玩化攻坚路线图（Route A）](../design/autographics/age-3d-flagship-playability-overhaul.md) 作为里程碑 **F1** 的引擎/桌面宿主侧合同，与 [age-examples/PLAN-049](../../../age-examples/docs/plans/049-age-f1-prism-coast-rally-playable-overhaul.md) 协同推进。实施前须在 `.wt/plan-191`（或 `.worktree/plan-191`）工作树执行。

---

## 目标与范围

将 `autographics-prototype` 载具物理与 `age-3d-window` 桌面交互播放器升级到商业切片标准，消除旧 `arcade_rally_3d` 用 21 个 3D 方块拼七段数码管、缺少手刹漂移/氮气、缺少多声道赛车反馈及 HUD 仅硬编码服务 `neon_tunnel_runner` 的问题，同时前瞻打通 `SceneProfile::Wave3` 以便后续 F3/F4 直接复用。

---

## 实施任务（0/8）

- [ ] **T1 — 载具漂移/氮气物理与复位能力** (`crates/autographics-prototype/src/physics3d/vehicle.rs`, `crates/autographics-auto-driver/src/lighting_env_scene/physics.rs`)
  - 扩展 `VehicleInput`：新增 `handbrake: bool` 与 `boost: f32`（`0.0..=1.0`），在手刹漂移期间动态调节后轮侧向摩擦（`friction_slip`）并提供防侧翻阻尼稳定；氮气开启时施加受限前向加速与更高极速曲线。
  - 扩展 `VehicleState` / `VehicleWitness` 遥测输出：`speed`、`lateral_speed`、`drift_ratio`、`grounded_wheels`、`position`、`yaw`。
  - 新增 `PhysicsCommand::ResetVehicle { body, position, yaw }`（用于发车归位、出界 1.5s 自动回正赛道及 `R` 重开），并在 `PhysicsScene` 中落地对应物理/事件同步。

- [ ] **T2 — `age-3d-window` Wave3 Profile 与可扩展 `GameManifest`** (`crates/autographics-auto-driver/src/bin/age-3d-window.rs`)
  - 在 `SceneProfile` 中新增 `Wave3` 选项并接入 `game.json` 的 `"profile": "wave3"` 解析，为后续 F3 (`xianxia_cloud_realm`) / F4 (`voxel_sunlit_sandbox`) 零参数 `.exe` 启动铺平道路。
  - 扩展 `GameManifest` 支持 `"hud": "none" | "tunnel" | "rally" | "fps" | "action" | "voxel"`（向下兼容旧 `game: "neon_tunnel_runner"` 默认行为）与可选 `"rally"` 配置段（目标圈数、赛道/车辆节点映射）。

- [ ] **T3 — 模块化 `IcedSurface` 2D 游戏 HUD 与 Rally 全套面板** (`crates/autographics-auto-driver/src/bin/age-3d-window.rs`)
  - 拆分硬编码的 `NeonTunnelRunner` 专用 HUD，抽离清晰的 `GameHudKind` 渲染分派与状态模型，不影响现有 `neon_tunnel_runner` 回归行为。
  - 实现 **Rally 2D HUD**：
    - 左上/右上：圈数（`LAP 1/3`）、实时名次（`1st / 4`）、当前圈速与历史最佳圈速（`MM:SS.cc`）；
    - 右下：数字速度表（`km/h`）+ 挡位 + 漂移蓄力条（Tier 1 蓝 / Tier 2 橙）+ 氮气储量槽；
    - 中央浮层：`3 - 2 - 1 - GO!` 起步倒计时提示、迷你赛道小地图雷达（标出玩家与 3 台 AI 车位置）、`P` / `Esc` 暂停菜单、以及完赛颁奖台结算卡（总用时、最佳单圈、`[R] Play Again`）。

- [ ] **T4 — 多通道 `kira` 游戏音频扩展** (`crates/autographics-auto-driver/src/bin/age_3d_window/audio.rs`)
  - 扩展 `SceneAudioManifest` 与 `SceneAudio`：在保留 `primary` / `secondary` / `drive_loop` 的同时新增 `drift_loop`（随 `drift_ratio` 动态调控音量）、`boost`、`checkpoint`、`collision`、`countdown`、`finish`。
  - 严格沿用工程根目录规范化路径校验（防路径逃逸）及无音频设备时的安全降级逻辑。

- [ ] **T5 — 载具操控手感与相机动态桥接** (`crates/autographics-auto-driver/src/bin/age-3d-window.rs`)
  - 完善键盘驾驶映射：`W/S`（或 `Up/Down`）油门/倒车、`A/D`（或 `Left/Right`）线性平滑转向、`Space`/`Shift` 手刹漂移、`E`/`Ctrl` 手动喷射氮气、`R` 快速重开/复位、`P`/`Esc` 暂停；倒计时结束前锁定发车，支持精准起步瞬时加速。
  - `Follow` 相机叠加过弯侧倾角（Dynamic Roll）、氮气加速动态 FOV 拉扯、以及碰撞瞬时高频微震反馈。

- [ ] **T6 — 单元测试与无头烟雾验证** (`autographics-prototype`, `autographics-auto-driver`)
  - 新增测试覆盖：`VehicleInput` 漂移摩擦力与氮气速度边界、`ResetVehicle` 复位确定性、`SceneAudioManifest` 路径安全校验，以及 `age-3d-window --smoke-frames` 在 `"hud": "rally"` 下的无头渲染与 HUD 合成零 panic 验证。

- [ ] **T7 — 回归门禁验证**
  - 运行受影响 crate 全量 `cargo test`（`autographics-prototype`、`autographics-auto-driver`）；
  - 联动 `age-examples/PLAN-049` 验证 `verify_wave2_gate.py --controls` 与新 `verify_f1_rally_playable.py` 全部通过且无回归告警。

- [ ] **T8 — 独立复审、归档、合并与工作树清理**
  - 完成独立复审清单（零临时 hack、零残留告警、全部单测与集成测试通过）；
  - 将本 Plan 归档至 `docs/plans/archive/`，更新 `docs/plans/README.md`，合并至 `master` 并清理工作树与临时分支。
