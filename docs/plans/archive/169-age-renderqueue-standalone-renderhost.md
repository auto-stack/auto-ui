---
plan_id: PLAN-169
status: archived
completion_kind: delivered
delivery_commit: 39e39cb7761c937a4a6a9a4e04bd7afbc54d4a0e
feature_name: AGE RenderQueue 首版与独立 RenderHost
author: [Codex]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-054, auto-ui/PLAN-062, auto-ui/PLAN-063]
supersedes_spec_components: []
new_spec_components: [docs/specs/runtime/age-renderqueue.md]
touched_goals: []
---

# PLAN-169 · AGE RenderQueue 首版与独立 RenderHost

## 0. 变更摘要

2026-12-10 r1。用户批准按既有 RQ 设计建立一个 AutoUI Plan。共享协议、RenderClient、RenderHost 和端到端验收在同一合同内实施。首验用同一 AGE 应用的 UI 按钮控制 3D 相机，对比 Windows direct 与独立进程 RQ。

## 1. 目标

- AGE 应用以现有 Auto AV 执行业务和消息。RenderClient 复用旧 AutoUI 的 UI 渲染命令生成和传输，增加首验需要的静态 3D 场景、相机与资源引用。
- RenderHost 复用旧 RQHost 的会话、输入路由、帧确认和回收机制，以 AGE `SurfaceRuntime` 重放 UI 与 3D 并呈现到独立窗口。
- 以真实鼠标点击到实际呈现作为共同交付门，验证相机状态、命令、客户区画面、设备和窗口归属，以及资源复用与回收。

交付边界为 Windows x64、同用户本机 IPC、一个 AV 混合样例和独立窗口。其他执行后端、全量控件与 2D/3D 图形能力、AutoOS 桌面嵌入、Linux、Web 与新的着色器能力分别沿原路线验收。

## 2. 架构方案

```text
同一 Auto 源 → AV 应用状态 / 具名 msg → UI DisplayList + AGE CPU 场景投影
    ├─ direct → 本进程 AGE SurfaceRuntime → 本地窗口
    └─ RQ → RenderClient → 既有会话 / 管道 / 共享内存
         → RenderHost 校验并重放 → AGE SurfaceRuntime → 宿主窗口
宿主实际窗口事件 → 原 RQ 输入路由 → 原应用 handler → 下一帧
```

共享协议任务持有线类型、编解码和测试数据。T-02 固定首版字段与测试接口，随后 T-03 和 T-04 可在同一实施树分别修改各自的调用端。命令重放与平台窗口装配分开，后续 AutoOS 可以消费重放接口。

## 3. 技术栈

Rust、现有 `desktop_protocol` 与 Windows 管道／共享内存、ACE AV、Iced UI 命令录制、AGE `agp` 的 `wgpu`、`SurfaceRuntime` 和 `WindowTarget`。沿现有依赖版本及运行入口进行接线。测试使用各 Cargo workspace 的锁文件、Windows 本机 GPU 和实际窗口输入。

## 4. 需求分析与背景调查

- **批准来源。** [RQ 设计 §8.1](../../design/autoui/renderqueue-complete-fidelity.md#81-age-renderqueue) 定义命令、所有权及相机用例，[RQ 路线 §5](../../design/autoui/renderqueue-refactoring-roadmap.md#5-age-renderqueue-迁移) 确定首个交付面及分工。已有 [PLAN-054](../archived/054-age-mixed-regions-components-and-lifecycle.md)、[PLAN-062](../archived/062-rq-lossless-rendering-and-resource-parity.md)、[PLAN-063](../archived/063-rq-vm-rust-runtime-and-input-parity.md) 已归档。现行协议以 [帧和资源](../../specs/runtime/rq-render-packets-and-resources.md) 及 [入口和输入](../../specs/runtime/rq-execution-input-and-host-services.md) 为基线。
- **AutoUI 基面。** 查勘于 `auto-ui@17f39bcf` 和工作区内已定的 RQ 设计。`HeadlessFrameSource::render_frame_v2` 从 Iced 记录生成 `DisplayList`，`FrameSource` 当前返回 `DrawList`／`DisplayList`。`AppEndpoint`、`HostEndpoint` 与 `rqhost::adopt` 有真实传输、身份及输入路径。现有 `rqhost::rq_view` 输出 Iced 元素，AGE 载荷与 AGE 目标纹理重放需要本计划接线。[命令录制](../../../crates/auto-ui-runtime/src/ui/desktop_protocol/headless.rs) · [帧接口](../../../crates/auto-ui-runtime/src/ui/desktop_protocol/endpoint.rs) · [原宿主](../../../crates/auto-ui-runtime/src/ui/desktop_protocol/rqhost.rs)
- **AGE 基面。** `mixed_regions_window`／`MixedRegionsHost` 有 UI、3D 和真实原生窗口路径。现有 `SurfaceContent::Iced` 包含进程内的 UI 业务对象，`Scene3d` 由宿主持有 GPU 资源。`age-scene-player` 本地创建 GPU。现有混合样例和相机场景分别提供可复用的 UI／场景安装与相机投影；首验的具名按钮消息、对照和 RQ 入口由本计划接通。[混合窗口](../../../crates/autographics-auto-driver/src/bin/mixed_regions_window.rs) · [AGE 表面](../../../crates/autographics-prototype/src/host/surface_runtime.rs) · [相机场景](../../../crates/autographics-auto-driver/src/lighting_env_scene.rs) · [综合样例来源](../../../../age-examples/showcases/ui-2d-3d/README.md)
- **依赖与写面。** AutoUI 单仓主责，AutoLang 仅提供已存在的相对路径构建依赖，冻结可复现引擎版本和同组只读依赖来源。`auto-ui-runtime` 位于根 workspace，driver 与 `agp` 分别维护 workspace 和锁文件。T-01 核对 wgpu 类型一致性和依赖方向，给 `SurfaceRuntime`、GPU 目标及 Cargo/锁文件等共享写点登记唯一修改任务，并与在途 [PLAN-165](165-age-w1-3-materials-blending-and-hdr-bloom.md) 核对实际交叉。PLAN-165 的新增材质能力无需进入首验语料。
- **跨仓边界。** Design 10 Track A 持有生产 `AgeViewport`。Track B1 的 AutoOS PLAN-075 负责普通 ACE RQ 共享合成，Track B2 接入 AGE 桌面并复用本计划重放接口。首个独立窗口样例走当前可用的 AGE 混合入口。[跨仓路线](../../../../auto-os/docs/design/10-v0.6-age-autoui-desktop-web-roadmap.md) · [AutoOS PLAN-075](../../../../auto-os/docs/plans/075-ace-age-single-window-desktop-composition.md)

2026-12-10 用户授权执行 T-01～T-06，在 AutoUI 专用实施树完成 Windows direct／RQ 工作验收。

## 5. 详细设计

1. **首验场景。** 优先沿用仓内 `mixed_regions_window` 的 Auto 混合运行入口，新样例包含一个可见的 UI 按钮、具名 `msg`、一个 `view-3d` 和可辨别的静态几何。点击把相机从固定姿态 A 切到固定姿态 B，使 3D 区域产生明确可测的变化。T-01 用现有已发布语法确定消息和场景、收录迁移前 direct 画面及状态，固定源、资源、尺寸、DPI、适配器、按钮命中位置和两次取帧时点。
2. **命令与传输。** 复用 UI 的 `DisplayList` 内容与录制入口和现有协议 envelope、ACK、共享帧槽。首版 AGE 载荷仅覆盖样例的表面／层位置、静态 3D 几何及材质引用和相机。共享协议冻结载荷版本与能力位、会话／表面／资源代次及事务验证。后续帧按稳定 ID 引用已登记资源；设备对象、渲染句柄和闭包留在各自进程。GPU 完成证据用于资源退役，传输 ACK 用于归还槽位。
3. **RenderClient。** 在现有 AV 事件循环和 CPU 场景投影后接入命令生产，复用 UI 布局、命中与录制。direct 和 RQ 共享 CPU 投影与命令语义。RQ 客户端在任何窗口或 GPU 初始化前选路，原 handler 在应用进程接收正式会话输入。宿主缺失、能力不足或会话关闭由现有连接和诊断路径处理。
4. **RenderHost。** 复用 `RqServe`、`adopt_one` 和 `pump_client` 的连接、身份分配、表面路由、输入和断连处理。接收、验证并保持每个表面的完整提交。UI `DisplayList` 绘入 AGE 目标纹理，与 3D 区域走同一 `SurfaceRuntime` 合成。独立宿主创建 GPU、目标与原生窗口，以正常呈现路径显示。旧 `auto rqhost`、旧 UI 载荷与原 direct 行为在兼容范围内继续可用。T-01 确认实际程序入口及 feature 边界。可使用同一已构建 AGE 程序的宿主模式，入口选择以旧端点复用和探针验证的单向依赖为准。
5. **事务和回收。** 在可见提交前检查所需能力、引用身份及代次，检查网格索引和相机数值。无效帧记录诊断，保留上一完整画面；后继合法帧可恢复。关闭或连接 EOF 回收目标、资源与会话，剩余在途 GPU 使用按完成条件退役。旧代次的帧和资源释放不得影响重开后同本地 ID 的新会话。

### 规范增量

以下是交付时拟发布的增量，责任 Spec 为 `docs/specs/runtime/age-renderqueue.md`（新）。

| SD | 交付前 → 拟交付后 | AC |
|---|---|---|
| SD-01 | AGE 首验样例走本地渲染 → 同一 AV 应用有显式 Windows direct 与独立 RQ 入口。明确命令能力、原输入回传链和 App/Host 所有权 | AC-01、AC-02、AC-04 |
| SD-02 | RQ 现有 UI 载荷及资源机制 → 增加首版经协商的静态 AGE 场景、相机、资源代次与 SurfaceRuntime 合成。记录拒绝、恢复、回收和旧 UI 兼容边界 | AC-01、AC-03、AC-04 |

交付时按实际支持面回填 [RQ 设计 §8.1](../../design/autoui/renderqueue-complete-fidelity.md#81-age-renderqueue)、[RQ 路线 §5](../../design/autoui/renderqueue-refactoring-roadmap.md#5-age-renderqueue-迁移) 与计划索引。

## 6. 测试设计

验收进度见 §9。协议测试位于 `auto-ui-runtime` 的 `plan169_age_renderqueue`，Windows 实窗对照使用 `crates/autographics-auto-driver/tests/fixtures/plan169/verify_rq.py`。证据记录程序与源身份、进程、设备、帧、图像和资源数。原始产物放在 `D:/autostack/plan-artifacts/plan-169/auto-ui/`。

| V | 对应 AC | 入口、正反控与证据 |
|---|---|---|
| V-01 | AC-01 | 在现有框架运行旧 `DisplayList` 正控，以及 AGE 能力协商、完整提交、缺少必需能力、旧资源代次及不合法索引／非有限相机数值的端点测试。跨实际编解码验证上一完整帧仍有效、槽信用可归还且随后合法提交成功。 |
| V-02 | AC-02 | Windows 同源 direct 和真实父子或独立双进程 RQ，向实际客户区投递原生鼠标点击。读回相机 A→B、一次 handler 派发、两路规范化命令及初始／点击后窗口截图。按 §7 逐像素比较并单独断言 3D 区域变化。关掉输入转发、丢弃相机重放两个测试控制分别使对应行为或画面断言失败。 |
| V-03 | AC-03 | 同一真实 RQ 路径观察 App／Host 设备和窗口归属。相机更新前后比较主场景静态网格上传计数。关窗、重开同本地资源 ID 及客户端断连后，对照会话／目标／资源、待退役引用回到基线；旧代次命令有代表性负控。 |
| V-04 | AC-04 | 用现有工作入口运行旧 RQ UI 宿主／客户端正控，验证首帧和真实交互。AGE 客户端接只支持原 UI 的宿主时，应具名拒绝且无本地窗口或 GPU 回退；保留旧 direct 基准。 |

在实施树预构建 `cargo build --offline --locked -p auto-ui-runtime --features age-renderqueue --example age_renderqueue --test plan169_age_renderqueue -j 2`。V-01 运行预构建的协议测试二进制。Windows 实窗用 `verify_rq.py run <age_renderqueue.exe> <camera.at> <证据目录> <direct|rq|drop-input|hold-camera|disconnect|legacy-ui|reject-age>` 分别运行，再用 `verify_rq.py compare <direct证据目录> <RQ证据目录>` 对照。根仓旧协议回归按 `desktop_protocol::message::tests` 定向验证。`mixed_regions_lifecycle_flow` 仍绑定已退役的 scalar VM 入口，V-02 采用当前 typed AV 应用真实窗口。诊断证据与真实前台 Windows 输入／画面证据分别记录。

## 7. 验收标准

| AC | owner_stage | 可观察关闭条件 |
|---|---|---|
| AC-01 | work | 复用 RQ 握手、输入、共享槽和帧确认。首版 AGE 数据可往返，旧 UI 载荷兼容，坏帧受控拒绝且可继续提交合法帧。V-01 通过。 |
| AC-02 | work | 同源 direct／独立 RQ 的按钮真实点击各触发一次应用消息，均从相机 A 到 B。命令在归一化会话本地身份后等价。初始与点击后画面以同环境客户区逐像素比较；仅允许事先量明的具名采样差异。3D 区域变化且两种负控可使检查失败。V-02 通过。 |
| AC-03 | work | RQ 应用无渲染设备／窗口，独立 RenderHost 持有设备／窗口并呈现。静态网格仅首次上传，关闭或断连在最后 GPU 使用完成后回收会话资源；重开有效，旧代次不串入。V-03 通过。 |
| AC-04 | work | 原 direct 基准、旧 UI 正控和缺 AGE 能力负控闭合。保留可复跑命令与支持边界，合并所需的 SD 文本与源码行为一致。V-04 及受影响旧回归通过。 |
| AC-05 | review | 绑定实施 commit 独立检查 AC-01～04，复跑真实按钮路径和能区分错误实现的负控，核对版本、截图与归属证据。 |
| AC-06 | merge | 核对落主代码、必要定向复验和正式 Spec，按实际交付回填路线／索引，归档并安全清理本计划工作树。 |

## 8. 执行步骤

拟用 `C:/Users/zhaop/.codex/worktrees/plan-ui-169/auto-ui`，分支 `codex/plan-ui-169-dev`。若需要同组 `auto-lang` 相对路径，工作阶段绑定同级只读依赖 checkout 的版本。共享计划记账留在 AutoUI 主检出。登记以下任务 ID 与依赖，执行与复审使用同一实施树和可核对的 commit。

- [x] **T-01｜owner_stage: work｜AC-01/02**。使用 typed `AgeSession` 完成真实 Windows direct 基准，冻结样例、输入、画面与相机 oracle，并核定传输、GPU 重放和 PLAN-165 写面。收据见 §9（`abbd0b96`）。
- [x] **T-02｜owner_stage: work｜依赖 T-01｜AC-01**。冻结 `age/static-scene/1`、载荷 tag 4／操作 tag 10、表面内单网格代次和 ACK 区分。V-01 两例正负控通过。收据见 §9（`ea3843e8`）。
- [x] **T-03｜owner_stage: work｜依赖 T-02｜AC-01/02**。RenderClient 复用 AutoUI `HeadlessFrameSource`／`ClientPump` 和 typed AV 场景投影。独立应用进程通过 RQ 接收窗口输入并生成相机命令，诊断验证应用／宿主 PID 分离。真实前台 V-02 属 T-05。收据见 §9（`ea3843e8`）。
- [x] **T-04｜owner_stage: work｜依赖 T-02｜AC-01/03**。RenderHost 复用 `RqServe`、协商、会话及指针／焦点路由，接上 AGE SurfaceRuntime 的 UI／3D 重放。诊断验证独立宿主呈现、单次静态网格上传及正常关闭、重开、断连回收。收据见 §9（`ea3843e8`）。
- [x] **T-05｜owner_stage: work｜依赖 T-03/T-04｜AC-01～04**。V-01～04 工作门通过。Windows 前台真实点击、direct／RQ／同管道重开画面对照、输入和相机负控、回收及旧宿主兼容证据见 §9 的 `final-123537`。
- [x] **T-06｜owner_stage: work｜依赖 T-05｜AC-04**。冻结复跑脚本、样本、SD-01/02 正文与验收指纹。工作树提交 `09a841b8`，候选二进制和执行分母见 §9，交独立复审 T-07。
- [x] **T-07｜owner_stage: review｜依赖 T-06｜AC-05**。独立复审通过，绑定 `39e39cb7`，真实 Windows 对照、负控与规范增量复验结果见 §9。
- [x] **T-08｜owner_stage: merge｜依赖 T-07｜AC-06**。主干落位、规范核对、路线与索引更新、归档及受保护的工作树清理完成。收据见 §9。

## 9. 复审记录

2026-12-10 · stage: new · PLAN-169 r1 · outcome: pass · next: work / T-01。合同绑定 [RQ 设计 §8.1](../../design/autoui/renderqueue-complete-fidelity.md#81-age-renderqueue)、[路线 §5](../../design/autoui/renderqueue-refactoring-roadmap.md#5-age-renderqueue-迁移) 与 `auto-ui@17f39bcf` 的调查基面。立项时静态核对本仓及跨仓依赖、入口和测试接缝，V-01～04 随实施执行。

2026-12-10 · stage: work · T-01 开始。AutoUI 实施树 `C:/Users/zhaop/.codex/worktrees/plan-ui-169/auto-ui`，分支 `codex/plan-ui-169-dev`，基线 `b92f8473`。同级 AutoLang 依赖树为只读 `db9d8718e4`。AutoUI 和 AutoLang 主检出存在并行文档／源码改动，实施使用提交基线与独立构建输出。

2026-12-10 · T-01 direct 证据绑定 `abbd0b96`。旧 `MixedRegionsHost` 的 AV 调用在 `Session::new` 命中 `vm-retired`，首验改走现行 typed `AgeSession` 和 AGE `SurfaceRuntime`，保持 AV 实际派发和原生窗口要求。用 driver workspace debug 构建 `age-camera-reference`（最终重建 26.64 s）。`verify_direct.py <exe> <camera.at> <空证据目录>` 两次真实 SendInput 均 PASS（2.742685 s、1.742836 s，含进程和清理），相机 `[0,2.5,8]→[5,2.5,5]`、派发一次、3D 客户区变化 11,766 像素。两次 3D 目标逐像素相同；两张窗口截图的重跑差异均为左下边缘 9 像素，后续按固定 3D／UI 区域和具名系统边缘记录。证据 `direct-run-04`、`direct-run-05`，驱动 SHA `9686b1220525190e5d152d1e13ff0e73b4fb5a8b937d1d3648410c7176c2b2af`、GPU RTX 4060 Ti / Vulkan / DPI 1.75。Root 与独立 driver 均解析 wgpu 27.0.1。旧 `broker_surface` 的内部重放已经泛型化，可为 AGE 的 wgpu surface 复用。新接口由 RQ 协议与宿主任务写入，样例采用既有普通网格管线，PLAN-165 专属光影／后处理文件无需修改。

2026-12-10 · T-02～T-04 实现冻结于 `ea3843e8`，编译依赖 `auto-lang@db9d8718e4`、`auto-web@589326f`、`auto-down@8742af2`。预构建 `rq-build-08.log` 27.302570 s，example SHA `6b9f0c46a5ed04979042da54c98c41670eeb8cf4ffa412ccab6c53cedf101773`。二进制按 `--exact` 分开执行协议测试，两例均通过（含测试进程启动与退出 5.011637 s／0.091054 s）。真实独立 RQ 先出帧，后续在锁屏期间用自有窗口的 posted 消息做定位，观察 direct、RQ、同名管道重开的 AV 状态、命令与整帧 GPU 目标逐像素一致。首轮比较发现独立进程文本不一致，补用已有字体初始化后复跑通过。T-05 仍须用真实鼠标和前台客户区截图验收。

| Windows 定向诊断（debug，`diagnostic-03`） | 实际结果 | 用例总时间（含进程和清理） |
|---|---|---|
| posted direct／RQ／同端点重开 | 各 PASS；相机 A→B、3D 与整帧目标一致，静态网格上传 1 次，关窗目标 0 | 1.492111／1.449004／1.373135 s |
| posted 输入丢失／相机重放丢失 | 各 PASS；输入丢失时 AV 状态保持，重放丢失时画面保持 | 1.654607／1.330807 s |
| 真实 IPC 客户端断连／旧宿主拒 AGE | 各 PASS；断连后目标 0，旧宿主具名拒 `age/static-scene/1` | 1.163660／0.348651 s |
| 旧 Iced 宿主与旧 UI 载荷 posted 正控 | PASS；真实出窗、出帧和事件派发，末窗关闭仍沿旧宿主 EOF 结果 | 0.933121 s |
| 新 direct／RQ 真鼠标及前台客户区 | 暂停；`compare-01`／`compare-02` 无法聚焦自有窗口，系统前台为 Windows 默认锁屏界面。已轮询 45 s 等待可交互桌面 | 待在交互桌面执行 |

旧协议回归使用同一提交准备的 `auto_ui_runtime-420a449371a60dbb.exe`（`legacy-wire-prep.log` 83.177363 s）。下表为选定范围的实跑，各行的运行墙钟包含该二进制的进程清理。

| 旧测试范围 | 通过／失败／过滤 | 发现时间 | 运行墙钟 |
|---|---|---|---|
| `desktop_protocol::message::tests` | 19／0／1051 | 0.374050 s | 0.065884 s |
| `desktop_protocol::shm::tests` | 4／0／1066 | 0.060102 s | 0.061903 s |
| `desktop_protocol::codec::tests` | 5／0／1065 | 0.061581 s | 0.062856 s |
| `desktop_protocol::endpoint::tests` | 15／0／1055 | 已列项，未单独计时 | 0.074397 s |
| `desktop_protocol::rqhost::tests` | 10／0／1060 | 已列项，未单独计时 | 1.232750 s |

立项后的尝试中，旧 pilot 使用 `--locked` 在 0.282305 s 因旧锁失败，临时刷新后构建 227.401371 s，恢复锁文件。旧生成样例最终仍在运行时具名拒绝 `vm-retired`，T-01 的正式证据只使用 typed AV 样例。独立宿主首次 UI 目标在按钮文字区域有字体差异，修复为两进程复用同一字体初始化，`diagnostic-03` 重跑已精确一致。首轮旧宿主仅等待握手超时，修复为采纳阶段立即拒绝必需能力，`diagnostic-03/reject` 已通过。

### 2026-12-10 T-05 Windows 前台验收

用户解锁后在同一 RTX 4060 Ti／Vulkan／DPI 1.75 桌面完成 `final-123537`。direct、独立 RQ 和同名管道重开均用 Windows `SendInput` 真实点击“Move camera”。初始和点击后各比较一次，相机状态、归一化命令、3D 目标、整帧 GPU 目标和 700×560 前台客户区在三路均逐像素一致，差异为 0。每次点击使 3D 客户区变化 11,766 像素，AV 姿态 0→1，静态网格上传数保持 1。主 RQ 的窗口／GPU 所在 PID 为 36000，AV 应用 PID 为 4744，应用无可见原生窗口。点击后和关闭时的实际帧、设备及回收记录与 PID 对得上。

| Windows 例（含设置、进程及清理） | 结果 | 墙钟秒 |
|---|---|---:|
| direct／独立 RQ／同管道重开 | 各 PASS，真实按钮驱动相机并产生新帧，关窗目标归零 | 2.905315／2.786402／2.044440 |
| 丢输入／冻结相机重放 | 各 PASS，前者 AV 状态不变，后者 AV 已变且 3D 画面变化 0 像素 | 2.209182／1.993820 |
| 旧 Iced 宿主／客户端真实按钮 | PASS，旧 UI 窗第一帧和一次真实按钮派发 | 1.321898 |
| 客户端断连／旧宿主拒绝 AGE | 各 PASS，断连后目标归零，旧宿主具名拒绝必需能力 | 1.438440／0.359834 |
| 截图及命令对照，RQ／同管道重开 | 各 PASS，两姿态客户区像素差为 0 | 0.158900／0.173624 |

前台试跑出现过其他窗口抢焦点、旧宿主先报首帧但 HWND 尚未可见，以及一次重跑的独立宿主初帧超时。脚本按宿主 PID 等待可见窗口，仅在必要时用真实鼠标激活该测试窗口的标题栏。`final-123337` 的 42 个差异像素位于右下角 12×12 范围，整帧 GPU 目标仍一致，定位为 DWM 圆角取到窗后桌面。正式复跑仅对采集用测试窗口关闭圆角，比较整个客户区，无掩码或像素容差。失败尝试的日志保留在对应 `final-*` 目录。

### T-06 独立复审交接

2026-12-10 · stage: work · PLAN-169 r1 · outcome: pass · `execution_done`，6/8 · next: review / T-07。实施树为 `C:/Users/zhaop/.codex/worktrees/plan-ui-169/auto-ui`，分支 `codex/plan-ui-169-dev`，冻结提交 `09a841b8ae258a9a2440d3aed620e39edc439140`。运行代码仍与 `ea3843e8` 一致，后续提交只更新前台验收脚本和拟交付规范。复用该运行提交上 2 项专用协议及 53 项旧协议回归的记录。二进制、样本和两姿态 PNG 的 SHA-256 见 `D:/autostack/plan-artifacts/plan-169/auto-ui/acceptance-123537.json`。脚本入口与构建命令见 §6 及实施树中的 `docs/specs/runtime/age-renderqueue.md`。T-07 独立复审与 T-08 合入、归档及清理保持待办。

2026-12-10 · stage: review · PLAN-169 r1 · outcome: needs_fix（首轮）→ pass（终审）· AC-01～05。原候选会把被拒绝的登记 ACK 当成准入，且未知共享载荷 tag 可能耗尽槽位。修复后独立复跑真实命名管道的拒绝、归还、重传和前台保留。候选变基至 `76503825`，原三项补丁经 range-diff 等价。因 PLAN-165 已在基线上，验证使用 AutoLang `0f5dacd52f`、AutoWeb `589326f`、AutoDown `8742af2`。锁定实现 `39e39cb7761c937a4a6a9a4e04bd7afbc54d4a0e` ，规范 blob `372d63b7e35844597c8a338ef801865f1a8da8c7`。下一阶段 T-08。[独立终审](../../reviews/169-age-renderqueue-standalone-renderhost.md)

**终审实跑。** 准备 debug RQ 样例/目标测试 14.375591 s，旧主库测试 148.812509 s。三个 AGE 精确测试（旧 tag 与缺能力、多种坏帧/代次、真实 IPC 槽归还）分别为 0.020591／0.011409／0.169053 s，IPC 独立复跑 0.086077 s。旧协议 `message/shm/codec/endpoint/rqhost` 分别通过 19／4／5／15／10 项，耗时 0.320754／0.073588／0.077129／0.077520／0.875516 s。前台 `landing-132210` 8/8，direct／RQ／同管道重开 1.835041／1.871694／1.993042 s，丢输入／冻结相机／断连 2.157929／1.908664／1.257350 s，旧 UI／拒绝 AGE 1.071810／0.445269 s，两个对照 0.133948／0.135215 s。先前 `landing-132048` 同管道重开丢焦点 2.086695 s、`landing-132111` 冻结相机前台点击未派发 6.946701 s，均回收目标。最终三种呈现路径各精确派发一次，3D 区各变化 11,766 像素，客户区每姿态均为 0 像素差。关窗和断连目标回收至 0，网格上传 1 次。各项以结束退出后的墙钟计时。

**可复跑身份。** 预构建、源码和逐项脚本见 §6 与 [正式规范](../../specs/runtime/age-renderqueue.md)。最终二进制 SHA-256 `49ec88a8ccc19c52931c4f1288d0bd96f9abf3ad479046cbc7116f0c8a51f689`，样本 `a565628dd6b12142c6ddd8c62579ec16072020a7682d5b84b4b6cf9145d9dc27`。客户区 700×560、缩放 1.75。三路点击前 PNG 均为 `67cb1ecbc9bfb0edd49bd500e9bf2f71a64f2fd4991fd78213dc0dec3a35c4fb`，点击后均为 `6c238e03fac80a4fda28b5f495da7e9fa9c52846bbc8793f1b9a5ab88aa9f612`。规范化命令 SHA-256 分别为 `01e03df3b1b8c33e58b2ba9169d52ff48eace27cea3e33e81917b1a5e830e987` 与 `9a8400fcbb0e142488ae15b3c044cc0ffc3dbf1a8c0f5971b23199bf36ea20d0`。

2026-12-10 · stage: merge · PLAN-169 r1 · outcome: cleanup_pending。已核对候选和当前主干、\`git merge --ff-only\` 落位 \`39e39cb7761c937a4a6a9a4e04bd7afbc54d4a0e\`。正式规范回读 blob \`372d63b7e35844597c8a338ef801865f1a8da8c7\`。主检出 \`master-smoke-132422\` 复跑 direct、RQ 和像素对照全部通过，2.244015／2.058452／0.177962 s。两姿态 0 像素差，3D 区各变化 11,766 像素。设计、路线和索引已更新，归档后执行 guard 与暂存清理。[交付报告](../../reports/169-age-renderqueue-standalone-renderhost.md)

2026-12-10 · stage: merge · PLAN-169 r1 · outcome: pass · AC-06。归档提交 `02942e0f270674dfd1b695830f83a78d08418b34` 位于 `master`，交付提交 `39e39cb7` 可从主干到达。对 AutoUI 实施树及 AutoLang、AutoWeb、AutoDown 只读依赖树核对提交、主干祖先、干净工作区、绝对路径和新的 `wt-guard` 结果后，移除四个工作树、实施分支和空组目录，并解除本会话的工作树附件。证据摘要入档后清除 PLAN-169 暂存目录，实测 46,499 个文件、27,741,525,116 字节。注册表与 Git 工作树清单均已核对。主检出其他计划的工作留在各自未提交内容中。[交付报告](../../reports/169-age-renderqueue-standalone-renderhost.md)

## 10. 待澄清事项

| 决策 | owner | 关闭条件 |
|---|---|---|
| 首验源与实际入口、旧 UI 重放接缝、跨 workspace 接入方式 | T-01 | 固定可运行的 AV 样例、direct 基准与一个可消费的重放接缝，记录实际命令和依赖方向，供 T-02 冻结接口。 |
| 首版 AGE 能力名、数字 tag 及包布局 | T-02 | 用现有协议注册表选未占用的身份，以旧／新端点、缺能力、资源代次与坏帧恢复用例冻结。 |
| 像素采样差异 | T-01 / T-05 | 已关闭。Windows 11 验收仅将测试窗口设为方角，校验整个前台客户区的像素精确相等。相机重放负控保持可检出。 |
