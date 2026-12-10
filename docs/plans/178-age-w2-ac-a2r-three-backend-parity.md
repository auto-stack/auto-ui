---
plan_id: PLAN-178
status: drafting
feature_name: AGE Wave 2 收口门（一）：W2-1..W2-3 AC / A2R 三端对齐与会话输入扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 0
total_steps: 10
depends_on: [auto-ui/PLAN-175, auto-ui/PLAN-176, auto-ui/PLAN-177, age-examples/PLAN-040, age-examples/PLAN-041, age-examples/PLAN-042]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/w2-three-backend-parity.md, auto-lang/docs/specs/ace-migration/age-w2-ac-a2r-parity.md]
touched_goals: [GOAL-008]
---

# PLAN-178：AGE Wave 2 收口门（一）：W2-1..W2-3 AC / A2R 三端对齐与会话输入扩展

## 0. 变更摘要

2026-12-10 首版执行合同，`drafting` / `0/10`。本计划仅规划，尚未创建工作树、修改源码或运行编译。

参照 Wave 1 已交付归档的 [PLAN-170](archive/170-age-w1-ac-a2r-three-backend-parity.md) 成功模式，作为 Wave 2 收口门的上半程（引擎与编译器同源三端补齐），承接 `PLAN-175`（`W2-1`）、`PLAN-176`（`W2-2`）、`PLAN-177`（`W2-3`）以及轨道 A 内容包 `PLAN-040..042`，采用协同 Plan 模式由 `auto-ui` 同组统筹 `auto-lang` + `auto-ui` 完成 Wave 2 全部能力的 **AV / AC / A2R 同源三端对齐**；配套轨道 B 社区 AI 3D 游戏复刻与三端像素/交互总验收由 [age-examples/PLAN-043](../../../age-examples/docs/plans/043-age-w2-closing-gate-track-b-and-three-backend.md) 承接。

## 1. 目标

1. **`auto-lang` Wave 2 核心事件程序与批/控制导出**：
   * 在 `crates/core/src/source/{age_package,age_component,pbr}.rs` 打通 `W2-1..W2-3` 全部属性与命令载荷（`cameraController3d`、`pickable`/射线结果、`physicsWorld3d`/`rigidBody3d`/`collider3d`/`characterController3d`/`vehicleController3d` 触发器载荷、`particleEmitter3d`、`model3d` 骨骼 Clip 混合参数）向共同事件模块与批函数的投影。
2. **`auto-lang` AC（`ace-native`）与 A2R（`ace-a2x-rust`）编译导出 + `ace-av` 共享投影**：
   * 扩展 `acmod_state.rs` / `acmod_load.rs` / `acmod.rs`（`acmod.w2.*` 元数据与 C-ABI 包装器，保持旧 `acmod` 档案向后兼容）与 `ace-a2x-rust` `module.rs`（`a2r.w2.*` 原生模块导出）。
   * 在 `ace-av` 抽出共享 `W2` 场景/物理/粒子/蒙皮投影结构，保证 AV / AC / A2R 解析与校验同一套语义规则。
3. **`auto-ui` 驱动三端会话、`age-scene-player` 与 `age-3d-window` 全开**：
   * 扩展 `ac_asset.rs` 与 `a2r_asset.rs` 解析并加载预编译 `W2` 模块与静态物理/粒子/蒙皮描述。
   * 扩展 `LightingEnvSession`（或 W2 统一会话 `Age3dSession`）支持 `prepare_ac` / `load_ac` / `prepare_a2r` / `load_a2r` 下完整驱动指针拾取、相机控制器、`rapier3d` 步进、粒子发射与骨骼混合。
   * 对 `age-scene-player`（含 `--ac-modules` / `--ac-load` / `--a2r-modules` / `--a2r-load` / 脚本输入回放）与 `age-3d-window`（三后端同源运行与零参数 `.exe` 启动）全开 Wave 2 能力，重建 Release 可执行产物解锁 `PLAN-043`。

## 2. 架构方案

单一 Auto 源工程（含 Wave 1 + Wave 2 全部声明） → `auto-lang` 共同前门与共享 W2 投影 → 三路并列产出：
1. **AV**（`ace-av` 解释执行 + `autographics-auto-driver`）
2. **AC**（`ace-native` 编译 `.acmod` + COFF 静态/JIT 模块，`--ac-modules` / `--ac-load`）
3. **A2R**（`ace-a2x-rust` 生成原生 Rust 模块 + Cargo 预编译动态/静态库，`--a2r-modules` / `--a2r-load`）
三端输出喂入完全同一套 `autographics-prototype` 渲染/物理/拾取引擎，确保同输入序列在三端产生 `max_channel_diff <= 2` 与一致交互/物理 witness JSON。

## 3. 技术栈与 Owner 边界

* **`auto-lang`**：`crates/core`、`crates/av`、`crates/native`、`crates/a2x-rust`、`crates/ac-core`（若涉及符号加载）。
* **`auto-ui`**：`crates/autographics-auto-driver/src/{ac_asset.rs,a2r_asset.rs,lighting_env_scene.rs,bin/age-scene-player.rs,bin/age-3d-window.rs}` 与 `crates/age-ace-session/`。

## 4. 需求分析与前置依赖

* **三仓起点身份（2026-12-10）**：基于 `auto-ui@d50a3ac3`、`auto-lang@d6aa2f1bdf`、`age-examples@2153756`。
* **严格前置门**：必须待 `PLAN-175/176/177` 全部合入 `master`、且 `age-examples/PLAN-040/041/042` 在 AV 端跑通全部 13 个轨道 A r187 示例后再启动本计划，确保三端对齐对象已稳定收敛，不追移动靶。

## 5. 详细设计

### 5.1 三端同构对齐面

* **数学与随机数一致性**：`math3d.at` 新增 `smoothstep`/`damp`/`hash_u32`/`fbm2` 全采用 pure Auto `f32` 与确定性整数算术，保证 AC COFF 与 A2R 生成 Rust 与 AV 解释器产出一致结果。
* **事件回调与状态消息扩展**：支持指针拾取回调参数、角色/载具持续输入消息与粒子/蒙皮控制字段在 AV/AC/A2R 三端具备完全一致的事件派发签名；发现字节码/原生ABI与预期偏差时优先补齐导出表，严禁静默降级回 AV。
* **预编译复加载与防篡改**：沿用 `PLAN-170` 机制，允许 `--ac-load DIR` 与 `--a2r-load DIR` 直接离线复用已编译制品，并对模块签名、符号版本号、布局校验做篡改负控拦截。

### 5.2 规范增量

| delta_id | add/modify/retire | target | before/after rule | rationale | AC |
|---|---|---|---|---|---|
| SD-W2-PAR-01 | add（拟议） | `docs/specs/auto-graphics/w2-three-backend-parity.md` | 记录 W2-1..W2-3 在 AV/AC/A2R 三端驱动会话、预编译载荷、`max_channel_diff <= 2` 与防篡改协议 | 冻结 Wave 2 引擎三端对齐合同 | AC-01..06 |
| SD-W2-PAR-02 | add（拟议） | `auto-lang/docs/specs/ace-migration/age-w2-ac-a2r-parity.md` | 记录 `acmod.w2.*` 与 `a2r.w2.*` ABI 符号规范、事件输入载荷映射及向后兼容规则 | 冻结编译器与运行时三端契约 | AC-01..03 |

## 6. 测试设计

* **`auto-lang` 一致性测试**：`cargo test --offline --locked -p ace-av --test conformance plan178_` 与 `cargo test --offline --locked -p ace-a2x-rust --test plan178_w2_parity` — 验证 AV/AC/A2R 对 `math3d` 噪声、拾取响应、物理状态同步与粒子/蒙皮参数求值一致，并回归 `plan163..177`。
* **`auto-ui` 三端测试**（`crates/autographics-auto-driver/tests/plan178_w2_three_backend_parity.rs`）：
  * `V-W2-PARITY-RAYCAM`：拾取与相机场景在 AV/AC/A2R + `--ac-load`/`--a2r-load` 下渲染 `max_channel_diff <= 2` 且命中 `instance_id` 一致。
  * `V-W2-PARITY-PHYS`：`rapier3d` 下落与角色移动场景在三端 `witness` 位置与像素 `max_channel_diff <= 2`。
  * `V-W2-PARITY-PART-SKIN`：粒子爆发与骨骼蒙皮混合在三端渲染 `max_channel_diff <= 2`。
  * `V-W2-TAMPER`：篡改 AC/A2R W2 符号版本或缺失 `--ac-load` 目录精准拒绝并保错；回归 `plan170_w1_three_backend_parity` 零退化。

## 7. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `auto-lang` 核心与 AC/A2R 导出支持全部 W2-1..W2-3 能力，且兼容 Wave 1 `acmod`/`a2r` 制品 | T-01..T-03 |
| AC-02 | work | `autographics-auto-driver` 会话、`age-scene-player` 与 `age-3d-window` 在 AV/AC/A2R 及 `--ac-load`/`--a2r-load` 下全开可用 | T-04 |
| AC-03 | work | `plan178_w2_three_backend_parity` 验证 W2-1/2/3 三端 `max_channel_diff <= 2`、防篡改拒止及 `plan100..177` 零回归 | T-05 |
| AC-04 | work | 产出两份三端规范并干净提交工作树 | T-06 |
| AC-05 | review | 独立只读 `research` 子代理复审 `PASS` | T-07 |
| AC-06 | merge | `--ff-only` 合入双仓 `master`、主仓复测、重建 `release/age-scene-player.exe` 与 `release/age-3d-window.exe` 并清理归档 | T-08..T-10 |

## 8. 实施步骤

| T | owner_stage | 前置 | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|---|
| T-01 | work | `PLAN-175..177` 与 `PLAN-040..042` 均已归档 | 建立 `D:\autostack\.wt\ui-178\{auto-lang,auto-ui}`，盘点 W2 三端缺口清单 | AC-01 | [ ] |
| T-02 | work | T-01 | 扩展 `auto-lang/crates/core` 与 `ace-av` 共享 W2 投影结构 | AC-01 | [ ] |
| T-03 | work | T-02 | 扩展 `ace-native`（`acmod.w2.*`）与 `ace-a2x-rust`（`a2r.w2.*`）编译导出及一致性单测 | AC-01 | [ ] |
| T-04 | work | T-03 | 扩展 `auto-ui` `ac_asset`/`a2r_asset`/会话/`age-scene-player`/`age-3d-window` 三端入口 | AC-02 | [ ] |
| T-05 | work | T-04 | 运行 `plan178_w2_three_backend_parity` 及 `plan100..177` 全回归 | AC-03 | [ ] |
| T-06 | work | T-05 | 撰写两份 Spec 草案、清理 warning/格式并提交候选提交 | AC-04 | [ ] |
| T-07 | review | T-06 | 独立只读 `research` 子代理复审并闭环全部发现 | AC-05 | [ ] |
| T-08 | merge | T-07 pass | `--ff-only` 合入 `auto-lang`/`auto-ui` `master` 并在主仓直接复测 | AC-06 | [ ] |
| T-09 | merge | T-08 | 主仓重建 `release/age-scene-player.exe` 与 `release/age-3d-window.exe`（解锁 `PLAN-043`） | AC-06 | [ ] |
| T-10 | merge | T-09 | 归档 `PLAN-178`、更新索引与路线图并清理工作树/分支 | AC-06 | [ ] |

预定同组工作树：`D:\autostack\.wt\ui-178\{auto-lang,auto-ui}`（分支 `plan-ui-178-dev`，尚未创建）。
