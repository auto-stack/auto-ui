---
plan_id: PLAN-167
status: drafting
feature_name: rust-component-programmatic-scroll
author: [codex]
created_at: 2026-12-10
updated_at: 2026-12-19
plan_revision: 4
current_step: 0
total_steps: 2
depends_on: []
affects: [auto-ui, auto-pub]
supersedes_spec_components: [docs/specs/runtime/ace-package-widgets.md]
new_spec_components: []
touched_goals: []
---

# PLAN-167 · 接通 Rust 组件宿主的程序化滚动

## 0. 变更摘要

承接 AutoPub G-01。复现、工具版本和截图索引见 [AutoPub 上游复现记录](../../../auto-pub/docs/plans/evidence/upstream-gaps.md)。

**r3 · 2026-12-19 · Spark 主办。** Rust 组件用 Linux ARM64/X11 实测。Aunix 交叉件经 SSH 核验，Wayland 实测交首次采用里程碑的 W3b。AutoPub G-01 的 Windows 复现优先安排早验，按[Windows 集中验收](../../../auto-lang/docs/guides/m35-spark-execution.md#w-handoff)登记到首次采用本案的里程碑 W3（按当前路线为 M4）。如果变更已进入 M3.5 候选，则由 UI-278 先收件。原案不等普通 Windows 回执，不代签 AutoPub 采用或删除绕行。

若本期采用即交 [W3b · OS-102](../../../auto-os/docs/plans/102-m35-aunix-wayland-acceptance.md)，后续采用交对应里程碑新案。两端待验不阻塞原案，真实失败先处理。

| 机器 | T-01 如何开始 | T-02 必须交回 |
|---|---|---|
| Spark | 对照 X11 开发配置，先跑队列和控制器，再跑最小 Rust 组件实窗。无头部分可与 Parser-012～015 并行 | 共享修复、自动断言、X11 真窗两种公开入口及桌面回归。记录视口真实位置和用户输入。桌面被占用或锁屏时窗口项待验 |
| Windows AMD64 · W3a | 在同一基面核 AutoPub G-01，区分原始 `.offset` 调用和 `drive_scroll` 滚轮绕行。核真实消费者、焦点和任务顺序 | 同一候选的原生组件、桌面宿主、AutoPub 消费场景。区分用了公开入口还是兼容绕行，保留真实 Windows 操作。不要在 Windows 跑 Linux 或 WSL 用例 |
| Aunix AMD64 · W3b | 首次改变共享窗口更新、滚动分派、控制器注册或发行特性时预约 Wayland 窗口 | 上述触面任一变化即验纯 Wayland 的目标程序、用户滚动、程序定位、关闭与重开。仅改测试且无发行影响时说明不适用依据。X11、截图或 SSH 退出码不能代签 |

与 [D5 开发安排](archive/275-m35-spark-first-ui-components.md)共享配置和观察方法，独立取证。UI-271、UI-275 与本案真机窗口错峰。无需等待 ARM64 直接 AC 自举或整批应用发布。

## 1. 目标

Rust 组件窗口以公开偏移和控制器入口各发一次滚动请求，实际视口移动并回报位置；第二次命令、超界值和已经移除的视口均有可观测结果。桌面宿主的既有入口回归。

## 2. 架构方案

沿用 Rust 组件、现有 iced 滚动操作与原控制器。先按实际版本追踪视图登记、消息更新、任务发射和测量回报，分别核组件宿主与桌面宿主。保留用户滚动、焦点、退出和多实例隔离。

## 3. 技术栈

Rust、AutoUI Runtime、iced 原生组件入口。

## 4. 需求分析与背景调查

取号时 auto-ui 基线为 `17f39bcf`。AutoPub 001 使用 `.offset((0.0, y))` 时视口保持原位。004 当前用 Windows 滚轮消息闭环绕行。 用户于 2026-12-10 授权 AutoPub 005 复审交付，并为已确认的上游缺口取号。本计划记录上游的执行和验收入口，状态为草案。

### r2 开工前核查

- 先核两端采用提交、实际根目录和在途进度，禁止强制重置。Spark 可直接做 Rust 组件复现。Windows 侧从已核 AutoPub 检出确认 G-01 原例、调用和输入，将实际应用验证登记在 W3。缺原始上下文时按已知最小样本核语义，不凭旧行号直接改码。
- [上游 G-01](../../../auto-pub/docs/plans/evidence/upstream-gaps.md) 中 `host.rs:4733/4795` 是旧版本行号。目前 `crates/auto-ui-runtime/src/ui/iced/renderer/host.rs` 主要负责装配。先追真实调用栈。当前 Windows 端 `auto-pub/crates/auto-pub/src/app.rs` 的 `drive_scroll` 使用滚轮消息与 `on_scroll` 回报。若行为已更改，保留已解决部分，写明具体版本及证据，避免重复实现。
- 先查 [UI-263](archive/263-m35-spark-x11-and-wayland-profiles.md)、[本仓分工](../design/autoui/m3-linux-runtime-and-delivery.md#spark-first-ui)、[跨机指南](../../../auto-lang/docs/guides/m35-spark-execution.md#d-work)。在主检出核最新修订、现有分支、同机窗口预约。检查本案 auto-ui 的 `../auto-lang`、`../auto-down` 及清单列出的其他本地依赖均解析到已登记的同组提交。若使用当前锁有变化先找出原因，勿将其他计划的 Cargo.lock 作为基线。

## 5. 详细设计

1. **跟踪两个请求来源。** 从 `crates/auto-ui-runtime/src/ui/` 下 `iced/renderer/style_widgets.rs` 的 `build_scrollable`、`note_scroll_offset` 追到 `drain_pending_scroll_offsets`。另从 `scroll/controller.rs` 的 `bind_controller`、`enqueue_intent` 追到 `drain_resolved_intents`。记录 widget id、窗口或会话、绑定代、请求值、帧号、布局是否已知和回报位置。区分未预热的测量请求、已解析意图及失效目标。
2. **找准消费时点。** 从 `HostBackend::Iced.run` 进入 `iced/renderer/devtools.rs` 的 `TickWrap::update`，确认实际选用路径。视图构建登记偏移可能晚于本次 update。验证首次构建、下一次调度和布局就绪的顺序，避免需要额外键鼠输入才生效。检查 `ScrollStateReader` 的现有测量通道和 `ace-bridge` 条件编译。Rust 默认组件路径应独立可用。
3. **限制作用范围。** 现有排空函数会取走全表待处理项。先确定谁可以消费，禁止全局取走后丢掉其他宿主记录。沿用稳定 ID、原绑定变化判定、同帧控制器合并和预热规则。未挂载、已移除或重新绑定的目标不得作用于新实例。只处理本实例能解析的请求。若需要调整共享队列，先补两实例交错控制。
4. **合并已有任务。** 复用当前 iced 兼容的滚动操作。逐条核普通返回与 Windows 辅助功能提前返回处的任务组合，保留 focus、viewport、MCP、无障碍与退出行为。只在实际需要时安排下一帧，防止空闲忙循环、回报触发自身重复滚动、同值重绘把用户滚动拉回旧位置。禁用伪造回报、持续轮询或向窗口注入滚轮来实现程序化移动。
5. **核实实际效果。** 以可见行变化和布局读回独立校验。记录真实 `on_scroll` 或控制器状态以及程序写入后的回报时机。若框架未自动发事件，按实际公开合同补真实测量，不直接把请求值当作已到达位置。AutoPub 只做消费验证，本案不删除其绕行、不修改其产品逻辑。

### 规范增量

| delta_id | 操作 | 位置 | 规则 | 验收 |
| --- | --- | --- | --- | --- |
| SD-01 | modify | `docs/specs/runtime/ace-package-widgets.md`、对应组件入口的现行规范 | 记录公开 Rust 组件入口上的行为及失效条件。 | AC-01 |

## 6. 测试设计

下列均待执行。使用一份固定夹具，在两个视口 A/B 里放带序号的多行内容。内容高度至少是窗口可见高度的三倍，固定行高并记录缩放、字体、实际视口和内容边界。先取合法的两个不同偏移，再取超上界和下界。预先约定像素误差与有限观察期限，报告实际帧数和时间，超时留轨迹。对照无命令的同一窗口，真实输入与程序请求分时执行。

| ID | 输入与动作 | AC-01 所需结果 |
|---|---|---|
| V-01 | 原始版本经公开 `.offset((0.0, y))` 控制 A，先不给额外输入，随后手动滚动。独立运行控制器入口 | 分别记请求、消费和实际可见行及回报。原始失败要能区分未登记、未消费、布局未就绪和操作未生效。能复现才归因，未复现时查 API、版本与宿主差异 |
| V-02 | 修复后从顶部移到中部，再移到不同位置，重建同值，再用鼠标滚动 | 两个入口均实际到达并回报，B 不动。无命令不跳动，同值重绘不撤销用户操作，窗口空闲后无循环 |
| V-03 | 请求超界、首次布局前提交、同帧多意图 | 按真实内容范围裁剪。按约定顺序合并，预热后只应用一次或按已有合同拒绝，回报与可见位置一致 |
| V-04 | 移除 A、重用标识、两实例交错提交、关窗重开 | 旧意图不命中新绑定。B 仍能独立定位，重开不回放陈旧请求，退出后无悬挂窗口或持续调度 |
| V-05 | 原桌面宿主、焦点与键盘操作，按影响登记 W3b，在 W3a 登记 Windows AutoPub 原例 | 核 Linux 原宿主滚动、快捷键、焦点和关闭。W3 单列禁用滚轮绕行的公开入口与原工作流 |

在 Spark 专树根执行。下面最初四项是现有检查，`plan167_component_scroll` 是 T-02 拟增的集成目标，保留无头和实窗的明确区分。先列举，若实窗测例按本仓惯例标为 ignored，则在有会话的专属窗口用 `--ignored` 加具体名字单跑，核真实执行数。单测只证登记、绑定与排空，仍须跑实窗。

```bash
cargo tree --locked -p auto-ui-runtime --features linux-x11 -e features
cargo test --locked -p auto-ui-runtime --features linux-x11 --lib p043_scrollable_offset_pending_registry -- --test-threads=1
cargo test --locked -p auto-ui-runtime --features linux-x11 --lib bind_note_enqueue_drain_round_trip -- --test-threads=1
cargo test --locked -p auto-ui-runtime --features linux-x11 --lib unbound_handle_silently_dropped -- --test-threads=1
cargo test --locked -p auto-ui-runtime --features linux-x11 --test plan167_component_scroll -- --list
cargo test --locked -p auto-ui-runtime --features linux-x11 --test plan167_component_scroll -- --test-threads=1 --nocapture
```

- Windows 在 W3 的同版本专属验证树去掉 `--features linux-x11` 执行上述定向用例，保留默认 Rust 组件配置。另验应用实际特性和 `drive_scroll` 的调用计数或消息轨迹，证明公开入口对照没有依赖兼容滚轮。若触及 `ace-bridge`，两机分别补其真实消费入口。
- Aunix 由已验制备路径建 x86-64 GNU、纯 Wayland 的测试程序。按 [C 通道](../../../auto-lang/docs/guides/m35-spark-execution.md#dev-tunnel)经 SSH 核目标、摘要，部署到独立目录。W3b 在真实桌面验 V-02、04、05。缺会话记未执行，不在来宾上编译，不安装或替换系统应用。
- 逐次写入 §9 的摘要包含候选 SHA、锁和特性、主机／目标／协议、窗口与实例、输入和预期、实际视口和事件、退出清理、首次失败及复验。只保留必要摘要，原始材料留在本案登记范围。

## 7. 验收标准

| ID | 可观察的通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | Rust 组件窗口以公开偏移和控制器入口各发一次滚动请求，实际视口移动并回报位置；第二次命令、超界值和已经移除的视口均有可观测结果。桌面宿主的既有入口回归。 | work |

## 8. 执行步骤

如有原生任务工具登记 T-01、T-02。Spark 上 `.wt/ui-167/auto-ui` 为唯一可编辑实施树，分支 `plan-ui-167-dev`，从已核 master 创建。Windows 验证树仅消费冻结 SHA。主检出做计划进度，开工时按仓登记材料根、所有者与轮次，禁止链接、仓内日志和未授权清理。UI-167 与 Parser 四案互不依赖。

- [ ] T-01 · Spark / work，登记 Windows 早验 · V-01、05 → AC-01
  1. 按 §4 核同版来源和实际 Cargo 依赖。确定现行 Rust 组件与桌面宿主入口，跑已有单测和未改版实窗。锁输入、视口 ID、现有操作和回报时序。登记 AutoPub 原例、最小表格和调用位置，W3 按实际采用版本验证。
  2. 列出两个路径的首个差异、期望和失败观察。以手动滚动能移动证明内容确实可滚动。若当前已修复则记录采用提交，T-02 仅补遗漏的保护测试和 W3 登记。环境不具备时保留待验，不凭旧行号写补丁。
- [ ] T-02 · Spark / work，依赖 T-01 · V-01～05 → AC-01
  1. 先补失败控制，再接本实例的偏移与控制器，按 §5 核时序、隔离、回收。重放修复前后同一夹具与受影响入口，列出新增测试真实文件和名字。若修改共享队列，必须增加两个实例交错验证和 Aunix SSH 核验及 W3b 实测清单。
  2. 冻结后核受影响的 Aunix SSH 结果，按 §9 登记 W3a/b 的来源、版本、真实预期、拒绝绕行及回退办法。已确认的共性回归先修复，缺普通 Windows 回签不阻塞本案。
  3. review 独立检查 AC-01、SD-01、绕行关闭对照、首次红和重验、Linux 桌面实测及 W3 交接。merge 仅在通过后记录可供 AutoPub 采用的提交和剩余边界，按仓规归档与清理。不得代签 AutoPub 的绕行删除。

## 9. 复审记录

2026-12-10 取号。stage 为 new，PLAN-167 r1，outcome 为 pass（草案就绪），next 为 T-01。产品实现及测试待执行。

2026-12-19 · stage: new · PLAN-167 r2 · outcome: pass（仅修订）· next: work / T-01。已确认 Spark 主办、Windows 与 Aunix 的分工。真实窗口、代码修复与独立复审均未执行。

2026-12-19 · stage: new · PLAN-167 r3 · outcome: pass · next: work / T-01。保留原场景，Windows 同版对照纳入采用里程碑 W3，实际验证仍待执行。

2026-12-19 · stage: new · PLAN-167 r4 · 用户批准按操作环境拆分 W3。原生 Windows 与适用的来宾现场分别按首次采用里程碑登记。 此处只调整交付与验收范围，未新增实测结论。

## 10. 待澄清事项

T-01 核实当前主检出与历史复现的差异，以当前公开 API 和原生组件程序结果确认接入边界。

若旧 API 或桌面路径已退役，由 UI 负责人核对应替代入口与既有兼容承诺。若需改变公开回调语义或引入新跨窗协议，在 T-01 提出具体差异，获确认前保持原行为。窗口及依赖问题由相应平台负责人交可用时段或同版材料后继续。
