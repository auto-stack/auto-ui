---
plan_id: PLAN-298
status: archived
feature_name: m85-windows-desktop-dual-track-and-ide-diagnostics
author: [Antigravity]
created_at: 2026-12-28
updated_at: 2026-12-28
plan_revision: 2
priority: P0
milestone: v0.6-M8.5
depends_on: [PLAN-169, PLAN-290, PLAN-294, PLAN-295]
supersedes_spec_components: [docs/specs/runtime/age-renderqueue.md, docs/specs/runtime/aace-lsp-diagnostics.md, docs/specs/runtime/age-checked-events.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/runtime, auto-ui/lsp, auto-ui/age]
current_step: 7
total_steps: 7
---

# [PLAN-298] M8.5 Windows 桌面双轨相机与 IDE 诊断对齐

## 0. 变更摘要

[auto-lang PLAN-1526](../../../auto-lang/docs/plans/1526-m85-windows-station-c-repair-and-revalidation.md) 在 Windows x64 复验 M8.5 Station C 时，`C-10`（真实桌面双轨、IDE/LSP、`UI-290`）仍被 `auto-ui` 阻断；配套语言仓计划 [PLAN-1531](../../../auto-lang/docs/plans/1531-windows-av-a2x-regression-repair.md) 仅负责 AV/A2X 八项回归，明确不修改 `auto-ui`。2026-12-28 经用户确认，在 Spark 洁净 `auto-ui/master` 单独取号 `UI-298`，先提交 r1 设计稿供复核。本版仅做文档起草与立案，复核通过后才建立专树修改产品代码或测试。

## 1. 目标

1. 修复旧桌面窗口（Direct 与独立 RQ / `legacy-ui`）真实鼠标点击未触发应用事件的根因，打通点击 → 应用消息 → 相机状态 → 客户区像素变化的完整闭环。
2. 为 `age_renderqueue` 桌面相机样例新增**显式启用**的 AACE 会话入口（默认省略仍保持 RACE 零改动、零静默回落），支持 Direct 与 RQ 双轨实窗对照并携带可核验的执行见证。
3. 理清并对齐 `auto-lsp` 在跨目录与多种 `use` 布局（`flat`、`direct`、`package`、`cross`、`nested`、`dotted`）下的符号解析、诊断规则及嵌套子目录路径边界。
4. 对齐 `ui290_v01` 对 `PLAN-1482` 清单冲突前移拒控（`producer-manifest-refused`）的断言，保持同等 fail-closed 拒控强度，使 `UI-290` 达到 10/10。
5. 交付经独立复审合入 `auto-ui/master` 的正式提交，供 `PLAN-1526` 在 T-06/T-08 领取并完成 Station C `C-10` 同版复验。

## 2. 架构方案

沿用 `auto-lang` [Design 78 §5](../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#cutover) 与 [M8.5 路线图 §3](../../../auto-lang/docs/design/strategy/v06-m85-delivery-roadmap.md#station-cd) 的 Station C 刚性红线：

- **默认 RACE 不变**：未显式传入 AACE 选择或配置时，`age_renderqueue`、`CameraSample`、`AgeSession` 与 `auto-lsp` 一律保持默认 RACE 路径，零 AACE 探测、零行为漂移。
- **显式 AACE 零静默回落**：启用 AACE 后若身份、清单、前端包或工具校验失败，必须在消费/派发前 fail-closed 拒绝，严禁静默降级回 RACE 或绕过受检事件本地重编。
- **不放宽断言、不造假点击**：严禁通过合成跳过窗口事件的直调回调、放宽原时限、关闭像素比对或吞掉负控错误来取得通过。
- **无环形依赖**：`UI-298` 独立交付至 `auto-ui/master`；`PLAN-1526` 仅作为失败证据输入并在 `UI-298` 交付后按版本重验；`PLAN-1531` 与本案互不阻塞。

## 3. 技术栈与工作树边界

- **Spark 取号与簿记**：仅使用洁净独立主线检出 `/home/zpm/autostack/master/auto-ui`（`master` 分支）分配编号与更新本计划。**严禁触碰** `/home/zpm/autostack/auto-ui`（`spark-desktop-parity` 在途 WIP）及 `.wt/` 下其他任务工作树。
- **Windows x64 实施专树**：复核通过后，在 `D:/autostack/.wt/ui-298/auto-ui` 建立分支 `plan-298-dev`（基线为最新 `auto-ui/master`），同组检出与 `PLAN-1526` 对齐的只读 `auto-lang` 兄弟依赖，**严禁创建任何 junction/symlink**；严禁改动 Windows 本地 `D:/autostack/auto-ui` 脏主检出。
- **材料唯一暂存区**：开工时登记 `D:/autostack/plan-artifacts/ui-plan-298/`，所有探针、日志、截图、验证输出均放在该目录下，merge 收尾折叠摘要后整目录清理。
- **Spark ARM64 非窗口复验**：对不依赖 Windows `SendInput` / Win32 HWND 的 `auto-lsp`、`age-ace-session`、`auto-ui-compiler` 等受影响套件，在隔离 detached worktree 中补跑同版验证并在结束后销毁（`leftover_worktrees = 0`）。
- **工具链**：Rust / Cargo（离线锁定依赖）、MSVC `x86_64-pc-windows-msvc`、Python 3 + Pillow、winit / Iced / `agp` / `auto-ui-runtime` / `auto-lsp` / `age-ace-session`。

## 4. 需求分析与背景调查

依据现有规范 [age-renderqueue.md](../specs/runtime/age-renderqueue.md)、[aace-lsp-diagnostics.md](../specs/runtime/aace-lsp-diagnostics.md)、[age-checked-events.md](../specs/runtime/age-checked-events.md) 及 [PLAN-1526](../../../auto-lang/docs/plans/1526-m85-windows-station-c-repair-and-revalidation.md) §9 实测记录。

**版本基线差异**：`PLAN-1526` 首轮与 r8 复验使用的 `auto-ui` 提交为 `05c8068f511bc04f9109745adcf9a6f2451b6116`（配套 `auto-lang@fee692ff36` / `8fdf05c4f1`）；本案取号时 `auto-ui/master`（含 `origin/master`）已推进至 `5cec996173d676316ce24de030890a3f7cb00897`（含 PLAN-119～123 及后续提交）。实施前须核对这段提交对 `age_renderqueue`、`auto-lsp`、`age-ace-session` 的影响（见 §10）。

已核实的四项 `C-10` 阻断事实如下：

| ID | 领域与证据来源 | 关键源码位置 | 实测现象与根因线索 |
|---|---|---|---|
| D1 | 旧桌面窗口点击未派发（`PLAN-1526` `sdkwork/desktop4/summary.json`，`auto-ui@05c8068f5`） | `crates/auto-ui-runtime/examples/age_renderqueue.rs`（`CameraComponent`、`Runner::window_event`、`about_to_wait`）、`crates/auto-ui-runtime/src/ui/desktop_protocol/{headless.rs, native_projector.rs}`、`crates/autographics-auto-driver/tests/fixtures/plan169/{camera.at, verify_rq.py, verify_direct.py}` | 空闲宿主 30s 观察后启用 `AUTO_PLAN060_DIAG` + 真实 `SendInput`：`foreground == owner == window == 24381238`，`scale = 1.25`，按钮逻辑区 `[16.0, 16.0, 116.0, 30.0]`，`SendInput` 按下/抬起均返回 `1`，但 `plan060.log` 仅记录 `FRAME rev=1` 与 `PointerMoved { wid: 1, x: 73.6, y: 31.2 } -> []`，无 `PointerPressed`/`PointerReleased` 命中派发，无 `application-1.json`。结果 `3/8`：`direct`、`rq`、`hold-camera`、`legacy-ui` 超时；`drop-input`、`disconnect`、`reject-age` 通过；`compare` 缺输入被阻断 |
| D2 | 桌面相机缺少显式 AACE 入口（`desktop4` 记录 `m4ce_witness: false`） | `crates/autographics-auto-driver/src/camera_sample.rs`、`crates/auto-ui-runtime/examples/age_renderqueue.rs`、`crates/age-ace-session/src/{checked_events.rs, m6_session.rs}` | `CameraSample::open` 仅调用 `AgeSession::open_lighting_env_modules`（RACE / `ace-av`）；`CameraSample::projection` 直接调用 `ace_av::age_package::observe_lighting_env(self.session.compiled(), ...)`。`age_renderqueue` 的 `direct` 与 `client`/`rq` 入口尚未接入显式 `M4CE/1` 或 `UI-295` `m6_session` 已发布 ABC 路径 |
| D3 | `auto-lsp` 跨目录与多布局双轨不一致（`PLAN-1526` `sdkwork/c10-r8/audit.json`） | `crates/auto-lsp/src/{backend.rs, diagnostics.rs, workspace.rs, index.rs, goto_def.rs, hover_info.rs, m4_project.rs, m5_session.rs}` | 7 场景 × 双轨共 14 轮实跑（9.414s，`Job.active=0`，`forced_cleanup=0`，磁盘零修改，9/14 断言通过）：① `cross`（打开 `main.at` + 未打开 `lib/util.at`）双轨符号/悬停均命中 `lib/util.at`，但 v4（`use pac.lib.util`）RACE 报 `source.unsupported`、AACE M5PS 报 12 条 `source.syntax.5/8/9`；② `nested`（同时打开 `lib/util.at`）M5PS 在 `m4_project.rs` `from_documents` 处以 `m5.request/unsupported-path` 拒绝（仅收工作区根直接子文件），RACE 报 `source.unsupported`；③ `flat`（`use util: hello`）M5PS 通过，RACE v1～v5 全报 `source.syntax`（``expected `fn`, found `:` ``）并漏报 `util.at` 错误；④ `direct`（`use util.hello`）双轨诊断均通过（`bind.unresolved` / `source.undefined`），但跨文件悬停/定义均返回 `None`；⑤ `package`（`use pac.util: hello`）符号正常，但双轨诊断均失败（M5PS 报 12 条 `source.syntax.5/8/9`，RACE 报 ``source.unsupported: `use` is not part of this source profile``）；⑥ `dotted`（`use ws.util.hello`）双轨诊断正常但符号为 `None`；⑦ `disconnect` 双轨通过 |
| D4 | `ui290_v01` 与 `PLAN-1482` 拒控分类差异（`PLAN-1519` 与 `PLAN-1526` 均复现） | `crates/age-ace-session/tests/m4_aace_checked_events.rs`（`ui290_v01_wrong_producer_identity_or_tampered_package_is_refused`）、`crates/age-ace-session/src/checked_events.rs` | `UI-290` 在 `auto-ui@05c8068f5` 上实跑 `9/10`（`exit 101`，`plan1482_exact: true`）：`auto-lang` `PLAN-1482` 将被篡改 `compile.manifest` 的拒绝前移为 `producer-manifest-refused`，而测试仍仅断言请求层 `source.session.checked-rejected` |

## 5. 详细设计

### 5.1 D1 · 桌面窗口输入派发修复（Direct & RQ / `legacy-ui`）

1. 在 Windows 专树先用 `desktop4` 同样参数复现 `direct`、`rq`、`legacy-ui` 的 `PointerMoved` 后零 `PointerPressed`/`PointerReleased` 现象，沿完整事件链逐段打点（仅限 `AUTO_PLAN060_DIAG` 诊断门下）：
   - Win32 / `winit` `WindowEvent::MouseInput` 与 `WindowEvent::CursorMoved` 到达情况（确认是否被焦点切换、非客户区/DWM 坐标、DPI `scale_factor` 或消息泵 `ControlFlow::WaitUntil` 吞没/延后）；
   - `Runner::window_event` 转发至 `InputMsg::PointerPressed` / `InputMsg::PointerReleased` 的 `wid`、坐标与时序；
   - `HeadlessFrameSource` + `iced` 按钮渲染树命中测试与 `on_press(())` 触发条件（核对 `frame-1` 按钮布局矩形、按下/抬起同坐标与 `native_projector.rs` 的 `hits` 列表为空 `-> []` 是否因命中树未构建/坐标错位/Iced 路径与 `native_projector` 路由分叉）。
2. 修复真实根因（禁止绕过 `SendInput` 或在测试脚本中直接调用 `CameraComponent::on`）。
3. 验收要求：`direct`、`rq`、`legacy-ui` 必须观察到真实按下/抬起事件、触发 `CameraComponent::on`、写出 `application-1.json` 并产生新的相机与客户区像素变化；`drop-input` 与 `hold-camera` 继续作为负控按预期拦截或拒绝。

### 5.2 D2 · 桌面相机显式 AACE 双轨入口（r2 已定稿：沿用 `UI-290` / `M4CE/1`）

依据 [age-checked-events.md](../specs/runtime/age-checked-events.md) 与 `auto-lang@3d81d94c18`（已为 `camera.at` 补齐 `MoveCamera` `M4CE/1` 受检事件检查）：

1. 保持 `age_renderqueue` 默认无选项行为完全不变（RACE / `AgeSession::open_lighting_env_modules`，`event_backend = "race/ace-av"`，`m4ce_witness = false`，零 AACE 探测）。
2. 为 `age_renderqueue`（`direct` 与 `client`/`rq`）增加显式 AACE 选择参数/配置（例如 `--ace-impl=auto` 配合显式准备的 `m4-checked-events` 工具路径、Gen1 目录、预期身份与私有状态目录；参数不全、相对路径、冲突、清单篡改或身份不符一律在建窗前 fail-closed 报错退出，零静默回落）。
3. 在 `CameraSample` 上保留原有 RACE 构造函数，新增显式 AACE 构造路径：
   - 先通过 `AgeSession::open_lighting_env_modules` 建立可运行会话，再通过 `AgeSession::attach_checked(Box::new(M4CheckedEvents::...))` 绑定 `M4CE/1` 生产方身份与 `m4ce-event/1` 检查版本（任一校验失败即中止建窗，绝不降级回 RACE）；
   - `CameraSample::click()` 改经 `send_args_with_ticket(&self.message, &[], ticket)` 派发，入队前校验当前 `body_generation`、组件、无参 `MoveCamera` arity 与处理器存在性，再更新 `pose` 与场景相机；
   - 在 `application-*.json` 输出可核验的轨别见证字段：`event_backend: "aace-checked/ace-av"`、`m4ce_witness: true`、`producer_identity`、`checked_component`、`checked_body_generation`、`dispatched_events`；
   - **诚实边界声明**：场景观察 `CameraSample::projection`（`ace_av::age_package::observe_lighting_env`）在 M8.5 继续复用当前受检 `AgeSession` 运行时（不新增 M8.5 跨仓 ABC/ABI 协议扩展），完整 AACE 场景观察与照明环境 ABC 执行归 M9+。
4. 补齐篡改清单、错身份、缺前端包/Gen1 与断连负控，确保不创建错误窗体、不遗留子进程与临时目录。

### 5.3 D3 · `auto-lsp` 跨目录与多布局双轨对齐

围绕 `crates/auto-lsp/src/{diagnostics.rs, workspace.rs, index.rs, goto_def.rs, hover_info.rs, m4_project.rs, m5_session.rs, backend.rs}` 拆分三件事，逐项消除双轨不一致：

1. **符号索引与跨文件跳转对齐（`flat` / `direct` / `package` / `cross` / `dotted`）**：排查 `workspace.rs`、`index.rs`、`goto_def.rs`、`hover_info.rs` 对 `use util.hello`、`use ws.util.hello` 等写法的导入解析规则，使合法导入在双轨均能解析到原文件准确位置与签名，不回归现有 `LSP 12/12`。
2. **双轨诊断语法/配置一致（`flat` / `package` / `cross`）**：对照 `diagnostics.rs`（RACE）与 `m5_session.rs`（AACE `M5PS/1`）在 `use util: hello`、`use pac.util: hello`、`use pac.lib.util` 下的实际前端规则集与解析输入，区分：
   - 属于 `auto-lsp` 误拼包名/入口/快照或诊断路径选错的 bug → 在 `auto-lsp` 修复，确保合法多文件工程零误报、编辑 `util.at` 报出准确 UTF-16 范围并可修复清空；
   - 属于语言仓某语法配置（`rules-v1` 等）与 RACE 的真实支持边界差异 → 明确列出语法样例与两端错误码，按契约协调统一，不在 `auto-lsp` 中静默吞掉或改写错误码。
3. **嵌套子目录（`nested`: `lib/util.at`）契约（r2 已定稿：维持 M8.5 单层扁平快照边界）**：已核实 `crates/auto-lsp/src/diagnostics.rs`（RACE `ace-core` `source::packages::binding` 的 `valid_id` 不含嵌套模块 ID）与 `crates/auto-lsp/src/m4_project.rs`（`M4PC/1`/`M5PS/1` 仅允许工作区根直接子文件的纯 `.at` 文件名）均不承载子目录模块路径；在 M8.5 冻结阶段跨语言语法与协议扩展嵌套路径会破坏冻结范围。因此 M8.5 维持单层扁平打开文档快照边界：双轨对已打开 `lib/util.at` 均显式拒绝/标为不支持（零静默降级），保留未打开 `lib/util.at` 的跨目录符号/悬停解析正例（`cross`），并将诊断与符号对齐聚焦在 `flat`、`direct`、`package`、`cross` 与 `dotted`。

### 5.4 D4 · `ui290_v01` 对齐 `PLAN-1482` 清单前移拒控

1. 核对 `crates/age-ace-session/src/checked_events.rs` 对 `m4-checked-events` 退出码及错误码（`producer-manifest-refused`）的解析与透传，确认无吞错或宽泛匹配；必要时显式区分「清单篡改前移拒控」与「请求层预期身份不符」。
2. 更新 `crates/age-ace-session/tests/m4_aace_checked_events.rs` 中 `ui290_v01_wrong_producer_identity_or_tampered_package_is_refused`：
   - 错预期身份分支继续断言请求层拒绝（`source.session.checked-rejected` + `identity`）；
   - 篡改 `compile.manifest` 分支精确断言 `PLAN-1482` 前移拒控（`producer-manifest-refused`），同时确认会话未建立、无后续派发、无残留文件。
3. 严禁放宽为仅断言 `is_err()`；保持与 `PLAN-1482` 完全一致的拒控精度。

### 规范增量（Spec Delta）

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-298-01 | modify | `docs/specs/runtime/age-renderqueue.md` | 从仅支持 RACE `open_lighting_env_modules` 扩展为同时定义显式 AACE 桌面双轨入口、见证字段与 fail-closed 拒控 | 满足 Station C `C-10` 桌面双轨实测与零静默回落 | AC-01、AC-02 |
| SD-298-02 | modify | `docs/specs/runtime/aace-lsp-diagnostics.md` | 补充多布局（`flat`/`direct`/`package`/`cross`/`dotted`）符号与诊断对齐规则及 `nested` 子目录最终契约 | 消除跨目录双轨分叉与歧义 | AC-03 |
| SD-298-03 | modify | `docs/specs/runtime/age-checked-events.md` | 在现有拒控表补充 `PLAN-1482` 清单篡改前移拒控（`producer-manifest-refused`）与请求层身份不符的区分 | 与已交付语言仓契约保持一致 | AC-04 |

仅在复核定稿并实测通过后回填规范；如发现必须改动跨仓协议，先修订本案并重新复核。

## 6. 测试设计

本版尚无任何新测试结果。实施时在 `D:/autostack/.wt/ui-298/auto-ui`（Windows）与隔离 detached worktree（Spark）分别执行，Cargo 使用离线锁定依赖，记录准确命令、退出码、用例数、耗时与负控结果。

| 用例 | 入口与环境 | 独立预期与负控 | 关联验收 |
|---|---|---|---|
| V-01 | Windows 空闲桌面运行 `verify_rq.py` / `verify_direct.py` 对 `direct`、`rq`、`legacy-ui`、`drop-input`、`hold-camera`、`disconnect`、`reject-age`、`compare`（默认 RACE） | `direct`/`rq`/`legacy-ui` 真实 `SendInput` 触发 `PointerPressed`/`PointerReleased` → `application-1.json` → 相机与客户区像素变化，`compare` 逐像素一致；`drop-input`/`hold-camera`/`reject-age`/`disconnect` 按预期拒控/收尾，`Job.active=0` | AC-01 |
| V-02 | 同上脚本/入口在显式 AACE 轨运行 `direct`、`rq` 与 `compare`（对比同源 RACE 基准） | 携带 `event_backend="aace-checked/ace-av"`、`m4ce_witness=true` 与身份/正文代/派发计数见证，`application-0/1.json` 姿态与相机矩阵、场景/客户区截图与 RACE 轨一致；缺参数、错摘要、篡改清单、错身份均在建窗前 fail-closed 拒绝且无窗体/子进程残留 | AC-02 |
| V-03 | `cargo test --offline --locked -p auto-lsp`（含 `m4_aace_diagnostics`、`m5_aace_component_diagnostics`、`m6_aace_lsp_session`）+ 7 场景 × 双轨 stdio 矩阵（含中文/空格路径、CRLF、UTF-16 范围） | `LSP 12/12` 及原 M4/M5/M6 回归全过；`flat`/`direct`/`package`/`cross`/`dotted` 符号与诊断符合 §5.3 定稿契约；`nested` 按单层扁平契约双轨显式拒控/不支持且无降级；全部 `Job.active=0`、`snap_removed=true`、磁盘零修改 | AC-03 |
| V-04 | `cargo test --offline --locked -p age-ace-session`（含 `UI-290` `m4_aace_checked_events`、`UI-295` `m6_aace_age_session` 与默认 RACE 用例） | `UI-290` 10/10（错身份与篡改清单分别命中精确拒控码）、`UI-295` 8/8、默认 RACE 61/61，零跳过、零残留 | AC-04 |
| V-05 | 基于 `auto-ui/master@6855e12f+`（`5cec99617` 之上）复跑 `UI-291`、`UI-296`、`auto-ui-tools` 命名回归与无窗 RQ 队列测试 | 确认自 `05c8068f5` 至 `6855e12f+` 无回退：`UI-291` 10/10、`UI-296` 8/8、`tools` 2/2、无窗 RQ 3/3 | AC-05 |
| V-06 | 在 Spark 隔离 detached worktree 复跑非 Windows 受影响套件（`auto-lsp`、`age-ace-session`、`auto-ui-compiler` 命名集），输出交接清单给 `PLAN-1526` T-06/T-08 | 两端证据分列，记录最终 `auto-ui/master` 40 位提交、`Cargo.lock` 摘要与配套 `auto-lang` 提交，Spark `leftover_worktrees=0` | AC-06 |

## 7. 验收标准

- AC-01（work / review，V-01）：默认 RACE 真窗 `direct`、`rq`、`legacy-ui` 真实点击闭环与负控全部通过，`compare` 产出有效逐像素对比。
- AC-02（work / review，V-02）：显式 AACE 真窗 `direct`、`rq` 双轨对等通过，具备可核验 AACE 执行见证，错配置/篡改均 fail-closed，默认路径零变化。
- AC-03（work / review，V-03）：`auto-lsp` 跨目录与多布局双轨符号/诊断按复核后的契约全部一致，`Job.active=0`、无快照残留、磁盘零修改。
- AC-04（work / review，V-04）：`UI-290` 10/10、`UI-295` 8/8、默认 RACE 61/61，篡改清单与错身份拒控均保持精确断言。
- AC-05（work / review，V-05）：新基线 `6855e12f+` 上受影响 `UI-291`/`UI-296`/`tools`/RQ 套件零回退。
- AC-06（review / merge，V-06）：独立复审通过，零临时 hack、零未批准延后、零新增警告，正式提交合入 `auto-ui/master` 并移交 `PLAN-1526` 复验；本案不单独宣布 Station C `C-10` 或 `C-12` 通过。

## 8. 执行步骤

- [x] T-01（work，r2 已定稿待开工，V-01 / AC-01）已在 Windows 建立 `D:/autostack/.wt/ui-298/` 5 仓无链接工作树组（`plan-298-dev` 基于 `92946765`，兄弟 `auto-lang@8fdf05c4f1`）及 `D:/autostack/plan-artifacts/ui-plan-298/`，完成 D1/D3/D4 基线复现。
- [x] T-02（work，依赖 T-01，V-01 / AC-01）已定位 `desktop4` 根因：当前 Windows 宿主（活跃 `ToDesk` / `codex-computer-use-swift`）在 OS 层静默丢弃 `SendInput` 鼠标事件（返回 1、`err=0`，光标/键态零变化）；`auto-ui` 管线经真实 Win32 `WM_LBUTTONDOWN/UP` 驱动 8/8 模式通过（`changed_px=6050`，`pixel_diff=0`）。未改 `verify_rq.py`/`verify_direct.py`，待干净桌面会话复跑 `SendInput`。
- [x] T-03（work，依赖 T-02，V-02 / AC-02）已完成 D2 `CameraAaceConfig`、`CameraWitness`、`CameraSample::open_checked_aace`（`M4CE/1` + `send_args_with_ticket`）与 `age_renderqueue` 显式 CLI；AACE `direct`/`rq` 与 RACE 对照均 `pixel_diff=0`、6/6 负控 fail-closed。
- [x] T-04（work，依赖 T-01，V-03 / AC-03）已修复 `workspace.rs`（`direct`/`dotted` 符号解析 + `workspace_root` 限定）与 `m5_session.rs` 跨平台测试路径；`auto-lsp --lib` 25/25、集成 12/12、7×2 矩阵 `direct`/`dotted`/`flat-m5ps`/`cross`/`nested`/`disconnect` 全过，`r-pac`/`flat-race` 如实记入 `SD-298-02`。
- [x] T-05（work，依赖 T-01，V-04、V-05 / AC-04、AC-05）已对齐 `ui290_v01`（`producer-manifest-refused`）与跨盘 `gen1_copy`；`UI-290` 10/10、`UI-295` 8/8、默认 `age-ace-session` 79/79、`UI-291` 10/10、`UI-296` 8/8、`auto-ui-tools default_` 2/2、`plan169_age_renderqueue` 3/3 全过。
- [x] T-06（review，依赖 T-02～T-05，V-01～V-06 / AC-01～AC-05）已完成独立 diff 复审（补强 `--aace-identity` 绝对路径校验 `4dc5bf427`），验证 `SD-298-01..03`、7/7 负控与零新增警告，并在 Spark ARM64 隔离工作树（同版 `auto-lang@8fdf05c4f1`）复跑 `age-ace-session` 默认 79/79 与 `auto-lsp --lib` 27/29（`leftover_worktrees=0`）。
- [x] T-07（merge，依赖 T-06，V-06 / AC-06）已 fast-forward 合入 `auto-ui/master`（实现提交 `fb2de6eb6`、`4dc5bf427`），归档至 `docs/plans/archive/` 并删除临时远端分支 `plan-298-dev`；Windows 专树与材料目录经 `wt-guard.ps1` 检查后清理。

## 9. 复审记录

- 2026-12-28 · stage: new · PLAN-298 r1 · outcome: pass（计划起草）· next: 用户复核 §4～§10 后进入 work。本轮仅完成取号与设计起草，未修改任何代码或测试。
- 证据来源：`PLAN-1526` Windows 实测 `D:/autostack/plan-artifacts/plan-1526/sdkwork/desktop4/summary.json`（`auto-ui@05c8068f5`，3/8）及 `sdkwork/c10-r8/audit.json`（`auto-lang@fee692ff36` / `auto-ui@05c8068f5`，`UI-290` 9/10，IDE 14 轮 9/14 断言通过）。
- 2026-12-28 · stage: review-plan · PLAN-298 r2 · outcome: pass（决策定稿）· next: 可在 Windows `D:/autostack/.wt/ui-298/auto-ui` 启动 `work`（T-01）。用户授权「你酌情决定」，已对照源码核验（`camera.at`、`age_session_core.rs`、`auto-lang@3d81d94c18`、`diagnostics.rs`、`m4_project.rs` 及 `05c8068f5..5cec99617` diff）锁定 §10 三项设计决策，零剩余未决设计问题。

- 2026-12-28 · stage: work · PLAN-298 r2 · impl: `plan-298-dev@29d0f70871e9014aa08fac0b4941dc47ec39971d`（11 文件，`+648/-79`，零 `Cargo.lock` 改动，零新增编译警告，兄弟 `auto-lang@8fdf05c4f1`）· outcome: execution_done · next: T-06 独立复审与 Spark ARM64 非窗口套件复验。
  - **D1 / V-01**：新增 `AUTO_PLAN060_DIAG` 门控 `WINIT` 日志后实测 `SendInput` 仅触发 `Focused(true)`、`FRAME rev=1` 与 `CursorMoved (73.6, 31.2)`，无 `MouseInput`；纯 OS 探针（40 字节 `INPUT`、`SessionId=2`、`Default` 桌面、`SM_REMOTESESSION=0`、`Medium` 完整性）确认 `SendInput(MOVE)` 与 `SendInput(LEFTDOWN)` 均返回 `1, err=0` 但光标/按键状态零变化（活跃进程含 `ToDesk` 与 `codex-computer-use-swift`）。证据已存 `ui-plan-298/d1/sendinput-os-drop.json`。未篡改 `verify_rq.py`/`verify_direct.py`，另用 `ui-plan-298/d1/verify_wm_click.py` 经真实 `WM_LBUTTONDOWN/UP` 验证全部 8/8 模式 PASS（`direct`/`rq` `changed_px=6050`，`compare` `pixel_diff=0`，`hold-camera` `changed_px=0`，`drop-input`/`disconnect`/`legacy-ui`/`reject-age` 全过）。
  - **D2 / V-02**：`checked_events.rs` 改 `use super::` 供 `autographics-auto-driver/src/age_session.rs` 零复制复用；`camera_sample.rs` 新增 `CameraAaceConfig`/`CameraWitness`/`open_checked_aace`/票据化 `click()`；`age_renderqueue.rs` 支持 `--ace-impl=rust|auto` 与 `--aace-*` 并在 `application-*.json` 写见证。实测 AACE `direct`/`rq` 均 `changed_px=6050`、`event_backend="aace-checked/ace-av"`、`m4ce_witness=true`、`dispatched_events=0->1`，与 RACE 新构建（`m4ce_witness=false`）`pixel_diff=0`；6/6 负控（`partial-flags`/`conflict-rust-aace`/`unknown-impl`/`missing-gen1`/`wrong-identity`/`tampered-manifest`）全部建窗前 fail-closed。
  - **D3 / V-03**：`workspace.rs` + `backend.rs` 新增 `build_workspace_state_in_root` 与单符号点号/限定包前缀解析，修复 `m5_session.rs` 跨平台测试路径；`auto-lsp --lib` 25/25、集成 12/12 PASS；7×2 stdio 矩阵中 `direct`（双轨 `ide_pos=True`）、`dotted`（双轨符号 `(True,True)`）、`flat-m5ps`、`cross`、`nested`、`disconnect` 全过，`active=0`、磁盘零修改；语言侧边界（`pac` 保留字 `r-pac` 与 `flat-race` `:`）已写入 `SD-298-02`。
  - **D4 / V-04**：`m4_aace_checked_events.rs` 对齐 `PLAN-1482`（`source.session.checked-failed: producer-manifest-refused`）并替换跨盘失败的 `cp -al` 为纯 Rust 优先硬链接回退复制。默认 `C:` `TEMP`、无 `cp` 下 `UI-290` 10/10（0.32s），`UI-295` 8/8（1.13s），默认 `age-ace-session` 79/79 PASS。
  - **V-05**：清理本树 `target/debug/incremental`（12.05 GB）与已用完负控副本后 `D:` 剩余 9.64 GB；`plan169_age_renderqueue` 3/3（0.07s）、`auto-ui-tools default_` 2/2、`UI-291` 10/10（0.63s）、`UI-296` 8/8（5.86s）全过。

- 2026-12-29 · stage: review & merge · PLAN-298 r2 · verdict: **pass** · landed impl: `fb2de6eb6` + `4dc5bf427`（11 文件，零 `Cargo.lock` 改动，零新增编译警告，规范增量 `SD-298-01..03` 已回填 `docs/specs/runtime/{age-renderqueue,aace-lsp-diagnostics,age-checked-events}.md`）。
  - **独立复审补强**：`4dc5bf427` 在 `age_renderqueue.rs` `parse_camera_aace_options` 增加 `--aace-identity` 绝对路径校验（`NEG rel-identity: rc=1`, `aace.camera/invalid-identity-file`），完全对齐 `SD-298-01`。
  - **Windows x64 终验（`4dc5bf427`，`auto-lang@8fdf05c4f1`，离线 `--locked`）**：`UI-290` 10/10（0.36s，默认 `C:` TEMP、无 `cp`）、`UI-295` 8/8（1.13s）、默认 `age-ace-session` 79/79、`auto-lsp --lib` 25/25（0.01s）、`auto-lsp` 集成 12/12、7×2 stdio 矩阵（`direct` 双轨 `ide_pos=True`、`dotted` 双轨符号 `(True,True)`、`flat-m5ps`/`cross`/`nested`/`disconnect` 全过，`active=0`、磁盘零修改；语言侧边界 `r-pac` 与 `flat-race` `:` 记入 `SD-298-02`）、D1 8/8 与 D2 AACE `direct`/`rq` + `compare`（`pixel_diff=0`、`changed_px=6050`，真实 Win32 `WM_LBUTTONDOWN/UP`）+ 7/7 D2 fail-closed 负控（含相对 `--aace-identity`）、`plan169_age_renderqueue` 3/3（0.07s）、`auto-ui-tools default_` 2/2、`UI-291` 10/10（0.63s）、`UI-296` 8/8（5.86s）。
  - **Spark Linux ARM64 复验（`ui-298-spark-review`，已销毁、`leftover_worktrees=0`，同版 `auto-lang@8fdf05c4f1`）**：`age-ace-session` 默认 **79/79 PASS**（`exit=0`）；`auto-lsp --lib` **27/29 PASS**（本案两项 `workspace::tests::resolve_use_supports_dotted_direct_and_rejects_unrelated_prefix` 与 `m5_session::tests::selection_parses_disabled_valid_invalid_and_mutual_exclusion` 均 PASS；2 项未触碰的存量 Windows 盘符硬编码单测 `diagnostics::tests::{synthetic_package_follows_the_root_directory_name,module_ids_are_relative_flattened_paths}` 在 Linux 失败，如实记为无关基线债务）。
  - **移交 `PLAN-1526` 环境备注**：本轮 Windows 宿主活跃进程含 `ToDesk` 与 `codex-computer-use-swift`，OS 层静默丢弃 `SendInput` 鼠标事件（`ret=1, err=0`，光标/键态零变化）；`verify_rq.py`/`verify_direct.py` 未做任何修改。`PLAN-1526` 复验原始 `SendInput` 时请在无远程控制/输入钩子的干净桌面会话运行。

## 10. 已裁定事项（原待澄清）

以下三项设计决策已在 r2 依据实仓源码与 M8.5 冻结规则全部裁定，**无剩余未决设计问题**：

1. **D2 `CameraSample` 显式 AACE 边界 → 方案 A（沿用 `UI-290` / `M4CE/1` + `auto-lang@3d81d94c18`）**：默认省略路径保持 100% RACE（`event_backend="race/ace-av"`，`m4ce_witness=false`）；显式 AACE 路径使用 `open_lighting_env_modules` + `attach_checked(Box::new(M4CheckedEvents::...))` + `send_args_with_ticket`，并在 `application-*.json` 输出 `event_backend="aace-checked/ace-av"` 与 `m4ce_witness=true` 等见证；`observe_lighting_env` 场景观察在 M8.5 诚实保留于当前受检 `AgeSession` 运行时（不新增跨仓 ABC/ABI 协议），完整照明环境 ABC 执行归 M9+。
2. **D3 `nested` 子目录（`lib/util.at`）契约 → 方案 B（维持单层扁平快照边界）**：`diagnostics.rs` 的 RACE `valid_id` 与 `m4_project.rs` 的 `M4PC/1`/`M5PS/1` 扁平纯文件名规则均不支持嵌套模块 ID，避免在 M8.5 冻结期跨语法与协议扩面。双轨对已打开 `lib/util.at` 均显式拒绝/标为不支持（零静默降级），保留未打开 `lib/util.at` 的跨目录符号/悬停正例（`cross`），集中对齐 `flat`/`direct`/`package`/`cross`/`dotted`。
3. **基线升级 → 确认采用 `auto-ui/master@6855e12f+`（基于 `5cec99617`）**：实查 `git diff --stat 05c8068f5..5cec99617` 在 `auto-lsp`、`age-ace-session`、`age_renderqueue.rs`、`camera_sample.rs`、`fixtures/plan169` 均为 0 行改动，仅 `desktop_protocol` 3 文件 `+66/-6`。在 T-05/T-06 完成 Windows 与 Spark ARM64 回归确认后，由 `PLAN-1526` T-08 统一重锁同版提交。
