---
plan_id: PLAN-178
status: archived
feature_name: AGE Wave 2 收口门（一）：W2-1..W2-3 AC / A2R 三端对齐与会话输入扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-175, auto-ui/PLAN-176, auto-ui/PLAN-177, age-examples/PLAN-040, age-examples/PLAN-041, age-examples/PLAN-042]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/w2-three-backend-parity.md, auto-lang/docs/specs/ace-migration/age-w2-ac-a2r-parity.md]
touched_goals: [GOAL-008]
---

# PLAN-178：AGE Wave 2 收口门（一）：W2-1..W2-3 AC / A2R 三端对齐与会话输入扩展

## 0. 变更摘要

2026-12-10 首版执行合同，`drafting` / `0/10`。本计划仅规划，尚未创建工作树、修改源码或运行编译。

参照 Wave 1 已交付归档的 [PLAN-170](170-age-w1-ac-a2r-three-backend-parity.md) 成功模式，作为 Wave 2 收口门的上半程（引擎与编译器同源三端补齐），承接 `PLAN-175`（`W2-1`）、`PLAN-176`（`W2-2`）、`PLAN-177`（`W2-3`）以及轨道 A 内容包 `PLAN-040..042`，采用协同 Plan 模式由 `auto-ui` 同组统筹 `auto-lang` + `auto-ui` 完成 Wave 2 全部能力的 **AV / AC / A2R 同源三端对齐**；配套轨道 B 社区 AI 3D 游戏复刻与三端像素/交互总验收由 [age-examples/PLAN-043](../../../../age-examples/docs/plans/043-age-w2-closing-gate-track-b-and-three-backend.md) 承接。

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
| T-01 | work | `PLAN-175..177` 与 `PLAN-040..042` 均已归档 | 建立 `D:\autostack\.wt\ui-178\{auto-lang,auto-ui}`，盘点 W2 三端缺口清单 | AC-01 | [x] |
| T-02 | work | T-01 | 扩展 `auto-lang/crates/core` 与 `ace-av` 共享 W2 投影结构 | AC-01 | [x] |
| T-03 | work | T-02 | 扩展 `ace-native`（`acmod.w2.*`）与 `ace-a2x-rust`（`a2r.w2.*`）编译导出及一致性单测 | AC-01 | [x] |
| T-04 | work | T-03 | 扩展 `auto-ui` `ac_asset`/`a2r_asset`/会话/`age-scene-player`/`age-3d-window` 三端入口 | AC-02 | [x] |
| T-05 | work | T-04 | 运行 `plan178_w2_three_backend_parity` 及 `plan100..177` 全回归 | AC-03 | [x] |
| T-06 | work | T-05 | 撰写两份 Spec 草案、清理 warning/格式并提交候选提交 | AC-04 | [x] |
| T-07 | review | T-06 | 独立只读 `research` 子代理复审并闭环全部发现 | AC-05 | [x] |
| T-08 | merge | T-07 pass | `--ff-only` 合入 `auto-lang`/`auto-ui` `master` 并在主仓直接复测 | AC-06 | [x] |
| T-09 | merge | T-08 | 主仓重建 `release/age-scene-player.exe` 与 `release/age-3d-window.exe`（解锁 `PLAN-043`） | AC-06 | [x] |
| T-10 | merge | T-09 | 归档 `PLAN-178`、更新索引与路线图并清理工作树/分支 | AC-06 | [x] |

预定同组工作树：`D:\autostack\.wt\ui-178\{auto-lang,auto-ui}`（分支 `plan-ui-178-dev`，尚未创建）。

## 9. 执行记录

T-01 六份前置计划均已归档且 13 个轨道 A 示例通过同一主线发行播放器。起点为 auto-ui@c53740ec4cbd20655aaf7b1db07ad4a090dfdbf2、auto-lang@8d5165e00d834bacdec2d62bd20edb002416c572、age-examples@c45aff681b643172099a2dfbd7a58e6301237214。已创建、附加 C:/Users/zhaop/.codex/worktrees/ui-178/{auto-ui,auto-lang}，分支 codex/ui-178-wave2-parity，已登记 D:/autostack/plan-artifacts/plan-178。

起点差距。AV 的三个宿主入口按单能力打开。AC/A2R 已投影 W1 场景读和批求值，尚未启用 W2 的资源描述、Pointer 命中回调、物理触发或特效命令。A2R 旧调用帧最多六个机器字，W2 射线参数需要十一字。现有二进制收据及普通消息调用为兼容前提。

T-02 已共享 Raycast、Collision/Trigger 与粒子控制的逻辑载荷。AV 从相同值派发，AC/A2R 共用有界机器字缓冲区，场景侧继续复用既有投影。AutoLang cargo check 完成。原生制品生成及三端运行验证仍在进行。

T-03/T-04 当前证据。首次原生构建发现事件体中的 math3d 限定调用缺少标准库绑定。修复共同派生后，AC 还需在普通 Auto 降低及 MIR 准入中保留资源宿主导入。两项已修复，保留三轮失败和重试日志。最终两端独立 debug 制品准备耗时 AC 1.090625 秒、A2R 1.331719 秒。预编译三端正例 3.483726 秒，像素最大通道差 0，命中实例 0，物理触发、角色位移、粒子及蒙皮见证一致。错误相机候选保留已提交状态，重启恢复初态。收据版本篡改和缺失目录合计 0.521625 秒。

实际 debug age-scene-player.exe 三端输出同一 PNG SHA256 E3BD8B266BD11EF3104CDF2D86FB66ACF8F7AF54E369B848C900892E421C3E34，三个 JSON 见证也分别字节一致。age-3d-window.exe 三端均完成 20 帧离屏运行，320 × 224 像素、7 次绘制、8 个实例。发布制品重建及旧版回归仍待完成。

AutoLang 定向回归包括 PLAN-100/101/102、163/164/165、170、175/176/177、178，AV conformance 26 项通过、8.03 秒。新增 AV 载荷与投影项 0.189285 秒，新增 A2R 入口与旧 ABI 项 0.175245 秒。首次测试样本未声明拾取目标，修正后整组复跑成功。

`stage: work`，r1，`execution_done`。T-01..T-06 与工作侧 AC-01..AC-04 已收齐。Driver 17 个目标共 52 项通过、0 失败，累计进程时间 132.735615 秒。四项显式构建案例已单独执行。AGP 9 个目标共 38 项通过、0 失败。加上 AutoLang 27 项，常规回归合计 117 项通过。预编译、播放器及窗口运行见证位于 D:/autostack/plan-artifacts/plan-178。

候选为 auto-ui@4bcb03b3031c9d95283003440989d50a351427e9 与 auto-lang@84fa27c246e99a826b9d96924ca85b2c86291580。两份 Spec 的 Git blob 分别为 979876e867993b56e33afedbc947af4ae060bfed 与 916e89aed556a537e643761ee17fb33eeb4aaec8。批准合同快照为 auto-ui 起点的 PLAN-178 r1 Git blob 85aba8d16678a5baf097dde4c17af702086216ce。两工作树干净。下一步由独立 reviewer 核查 T-07 和 SD-W2-PAR-01/02。T-08..T-10 由合并阶段执行。

`stage: review`，r1 final，`needs_fix`。独立复审绑定上列两份候选，核实 117 项复验、三端 PNG 与三个 JSON 完全一致，识别原生回读收据、同旗标 Life.Tick、长期恢复与组合绑定缺口。重新打开 T-03..T-06，保留原有通过证据。[首轮复审](../../reviews/178-age-w2-ac-a2r-three-backend-parity.md)

`stage: work`，r1 第一次修复，`execution_done`。原生端从当前实例捕获状态检查点，512 条已提交消息后的拒绝帧验证了字符串与列表的恢复。A2R 回读逐项匹配受检签名，三端验证 hash_u32、damp 和 fbm2。专项 Life.Tick、缺失物理世界、形变直接绑定及粒子贴图冻结均有对照。保留两次编译未通过及首次 A2R 制品准备日志。后者暴露 Quat 在集合降低中的所有权问题，修复后 AC 和 A2R 显式制品准备分别用时 1.004909 和 1.323264 秒。

实际 Windows debug 播放器三端 PNG 和交互、物理、特效 JSON 字节一致。本轮 PNG SHA-256 为 6febee33ba4cb6363eeffa3b5612edbebb471a0cbfb2b5b9085cfebee35e4b2e。三种后端窗口完成相同的 20 帧离屏运行。专项 `--physics` 原生构建及冷载与 AV 的 PNG 和物理 JSON 字节一致。两端像素通道最大差为 0。新版本六项测试分别用时 1.590634、2.887091、0.843825、4.072764、1.653187、4.279361 秒。AutoLang 27 项、Driver 13 项定向重跑全部通过。原 117 项回归及其排除项的历史仍在前一段执行记录内。

两工作树均干净。修复候选为 auto-ui@65100118879765f1c7c9331f88790fbeb32740df 和 auto-lang@11da053da79989c18252de07d188bb6b5d0e88c9。两份 SD 的 Git blob 分别为 584e755412b62a60725ebd7934486ec13f312099 和 4f0a1fd231707019f88d794a03dbde03ea673219。证据保存在 D:/autostack/plan-artifacts/plan-178，T-07 回到独立复审。

`stage: review`，r1 final 第二轮，`needs_fix`。首轮四处机制已修复并通过实测。复审新增两处一致性发现，AC 回读映射须与受检派生匹配，原生专项入口须先通过相同的专项源码能力检查。再次打开 T-03..T-06。冻结 AutoLang 合并组为 `ace-source ace-av ace-native ace-a2x ace-lowering ace-stdlib`。[独立复审记录](../../reviews/178-age-w2-ac-a2r-three-backend-parity.md)

`stage: work`，r1 第二次修复，`execution_done`。AC 在打开 DLL 前匹配标量与实例批回读映射，AC/A2R 两张表分别有负控。两个原生宿主在专项的编译与加载路径均执行该专项的受检前门。联合输入体仍可通过联合入口，物理和粒子专项均保留能力诊断。显式构建 AC 1.632516 秒、A2R 2.866025 秒，各含联合与专项夹具。常规七项通过，72 秒左右的首跑遇到 PLAN-1334 和 PLAN-1330 编译争用，原始 CPU 与用例日志保留。原组场景回读/贴图、512 条消息后的回滚、联合三端三项分别 13.866087、30.895819、12.072407 秒。大规模编译结束后，同一制品、原断言和输入逐项复跑，含进程启动与收尾分别 3.651989、1.898042、2.891012 秒。其余四项首跑分别 2.872597、6.099086、3.928646、1.433485 秒，全部保留。

两份实际 Windows debug 工具均完成联合及物理专项三端验证，窗口每端 20 帧。联合和专项播放器的三端 PNG 与各自 JSON 字节一致。两工具的三端 `--physics` 混合源码均被 `source.age.effects-capability` 拒绝。实施候选为 auto-ui@f5393d7186958e75771181e6b1100e3bfc819c03 和 auto-lang@8e6743ed513fb91e5fb369d6ab5c9de70929c070，SD blobs 为 0b7d70ee9195cab3728296378ae34e348e8c7dfb 和 c852a6d7df8662eb06b0b8e3faffe8c7b1332029。原始和逐项复测日志位于 D:/autostack/plan-artifacts/plan-178，T-07 待独立复审。

`stage: review`，r1 final，`pass`。复审确认第二轮两处问题闭环，AC-01..AC-05 已验证。正式复审文档提交为 auto-ui@bc7ce280e4e07a8b292cbdae3ece0155bac94f15。后续仅剩合并所有者的 T-08..T-10。[独立终审](../../reviews/178-age-w2-ac-a2r-three-backend-parity.md#最终独立复审)

`stage: merge`，T-08 重基检查。auto-ui 将审定提交及审查文档重基到 302ebb034883328d049e9a6b9d2b710347b7383d，候选 684046b21253cf564ca57a93ce505fb3bff21b97。auto-lang 重基到 e765941a9131a2fbc3283b699778c336ac7bb299，候选 b9cff5ba2176cc7790ca691794a92974ed538e5a。两树的 `range-diff` 逐项等价，规范 blob 和前置内容身份一致。固定组阶段需要在这个包含新主线 HTTP 运行时的语言候选上重新准备并执行。机器先有 PLAN-1334 的 host/session nextest，其后有 PLAN-1327 的 ace-av 逐项回放和 PLAN-1333 编译，等待与正式运行分别记录。

PLAN-1334 合入后，AutoLang 将等价三笔补丁重基至 e2662b4fe38d4d0b20d37648dd3050d9c6b29c37。固定组用 b3db98d65dc31fbd2dde63efaad86c36918279d5 的冻结树。六个 debug 归档及其工具准备 1137.523931 秒，另外显式准备 C、Python、Rust 文本提供方 90.591391 秒。等待机器空闲的记录单列。期间主线的新 APE 扩展与文档更新经 Cargo 依赖图核对在六组及其准备工具的可达集合之外。

六组原始执行 2177.863740 秒，退出 1。ace-source 为 1359 通过、3 项既有诊断。ace-av 为 2097 通过、21 失败及 373 项未出终态，在既有 1800 秒上限结束。26 项 AGE 路线用例全部通过，C/Python 相关三套用例共 21 项通过。ace-native 为 529 通过、1 项捕获闭包边界诊断，ace-a2x 为 672 通过、1 项 Python UDP 接收断言失败，后者的 Wave 2 入口用例通过。ace-lowering 12 项和 ace-stdlib 2 项通过。具名失败及本次超时仍保存在原收据；对定时断言、SQLite 准备、Python UDP 及未出终态项已生成与同一归档绑定的精确补查选择。T-08 继续，合并和主仓发行尚待。

单项重放使用同批归档。Python UDP 在 0.150416 秒通过，AV 定时断言在 6.366611 秒通过。SQLite 使用上游已准备的 debug DLL（SHA-256 `72627EBF6C61115B74D8EF8F8D6802EF13FAB18C1EE59C3038308610F3034C15`），核对提供方及锁文件相同，两项通过，AC PE 一项复现主线已记录的 `pio_sqlite::resolve_sqlite_dll_handle` 缺 `__chkstk`。原生闭包失败涉及的用例、夹具、分割和格式化入口、MIR 类型及发射准入六份源码逐字节同主线，`EnvGet` 的指纹格式化分支也相同。系统盘空间紧张时已清理本计划语言工作树受忽略的普通增量缓存，预编译归档、工具、测试二进制和回执已核对。373 项待补查仍使用原归档及同一工具链。

235 项非 `ace-av::conformance` 缺终态用例补查 59.587854 秒，按完整 ID 逐项匹配，全部通过。剩余 138 项 conformance 分成既有慢用例与普通用例，沿用归档、断言与超时设置。期间 AutoPub PLAN-006 已进入 AutoLang 主线 0aa10bbe96d25d1eac85fccaebea755cc8bc5077。本计划两处相邻文件的合并树预检无冲突，待补查收尾后再重基并刷新受其修改影响的 Wave 2 编译、原生准入及宿主运行对照。

普通 conformance 补查 2071.981340 秒。90 项通过，两项复现主线既有 `A2xCollElem` 缺少 i64 或 f64 的 `E0277` 诊断，42 项再次遇到本组时间上限。四项 A2C/A2TS 旧慢例用原归档、样本和断言单独执行，579.957536 秒全部通过。373 项原缺终态用例已有 329 项通过、2 项基线失败和 42 项保留缺终态。最后 42 项均在 AGE 受影响选区之外，原始完整并集的退出值和缺口继续保留。

AutoLang 重基到 AutoPub PLAN-006 主线后的交付候选为 e45f8b12e36ff46f1db7d62999a7c3757771a0dc，三笔补丁 `range-diff` 等价，两个 SD blob 与终审一致。刷新通过 26 项 AV、1 项 A2R、12 项 lowering 和七项 Driver 检查。联合与物理专项的 Windows 三端播放器 PNG、见证和具名准入结论一致。一次 AC 制品准备被 `ExitProcess` 导入校验拦截，经检查为共享运行时路径被固定组准备写成独立进程版本。用固定组的进程内库复跑，AC 1.556067 秒、A2R 2.141340 秒通过。一次 A2R 物理窗口冒烟达到 10 秒上限，原参数单独复跑 1.007759 秒通过，首跑保留。

T-08 主仓测试构建 465.234421 秒。AC 与 A2R 使用固定组的进程内支持库重新准备，分别 1.060947 和 1.717892 秒。七个主仓冷加载和功能用例全部通过，最长 3.618526 秒，联合场景两条原生路线相对 AV 的像素最大通道差为 0。

主线 review 补充发现联合窗体先将 Space 分派给粒子演示，角色跳跃和车辆刹车因此无法收到输入。修复以场景能力路由，物理场景的空格进入物理，粒子专项保留空格发射，R 继续重置。实测按键分类回归 0.079534 秒通过。补充独立复审 PASS，审定 AutoUI `0d9b4501c495850874ffcba1e2639ed678cb2936` 与规范 blob `d8019dcc831d57628bff27663dc5e2c968ab0617`，AutoLang 内容保持。AutoUI 已再次快进，双工具正式发行构建执行中。

T-09 主仓 Windows 双发行构建 495.387674 秒通过，使用 auto-ui@0d9b4501c495850874ffcba1e2639ed678cb2936 与 auto-lang@e45f8b12e36ff46f1db7d62999a7c3757771a0dc。播放器 SHA-256 0AAEF3405B437F4A97B246E0D45D6C25A3869D16EA7F14850A8AFDD32C084414，窗口 SHA-256 DAB2354AAF73F16FC53FDE54441AF340E6722AC8B8ABDE82C4EF1CC612C7B6EE。联合与物理专项在每端的播放器和 20 帧窗口均成功，播放器截图及对应见证逐字节相同。两个发行入口的六个专项负控均按预期拒绝。三端发行窗口从 `game.json` 零参数实窗进入分别用时 1.291908、1.754607、2.329224 秒，均正常关闭。首次 AV 零参数夹具资源误放到 `src`，保留缺图日志。将资源放到项目根后完成三端复验。已固定下游阶段所需的进程内集合和文本库到主仓忽略目录 `auto-lang/target/age-wave2-inprocess`，SHA-256 与固定组准备回执一致。

T-10 正式报告和归档入库，核对双仓主线包含交付提交与两个审定规范。工程清理与具名旧固定组收据登记随清理回执归档。[交付报告](../../reports/178-age-w2-ac-a2r-three-backend-parity.md) · [独立复审](../../reviews/178-age-w2-ac-a2r-three-backend-parity.md)

T-10 清理回执。双仓工作树经 Guard 验证后删除，从主线核验已合入后删除两条专属分支，空父路径已移除。登记暂存范围清除 847 个文件和 876483931 逻辑字节，回读工作树组和暂存路径均不存在。具名收据 `D:/autostack/plan-artifacts/.retention/receipts/plan-178-fixed-gate-raw.zip`，SHA-256 6e03e696cff19fbb069499682ab658d9aa9df1f2d7d6943b01e68ab2af0cd207。收据由 AutoLang 固定组回归持有，覆盖 42 项未终旧用例的后续回归记录终态及归因后释放。两份主仓发行工具及进程内支持库已交接 PLAN-043。
