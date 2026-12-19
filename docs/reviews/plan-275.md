# UI-275 r1 · Counter 组件迭代复审

2026-12-19　**通过**　review_scope: final　reviewed_commit: `e080cbf4784dcd37cdfe5dd153e1e2e88ae0e1c4`

Codex 在实施会话中单独复核提交差异、反例和实机输出。没有另派审查人。Windows 现场由 Windows 端 Codex 执行，Spark 复核 Git 回签和输入身份，未读取 Windows 原始截图。复审文档单独提交。

## 基面和依据

- 实施树 `~/.codex/worktrees/ui-275/auto-ui`，分支 `plan-275-dev`。原始计划在 `89b8491e93b688b7c28d21c3434a90499ca89ed0`，文件 SHA-256 为 `6345c1cc92a240d0187160dc101b8ea89ccc39494333e0165a5f4d2c2f4b7bf6`。与主检出交接记录 `8afd1456` 的 §7 逐字一致。
- 以 `a4716ca24a2f5fd88dfb4631d0a1599a6402c471` 为整合基面，14 个文件。与 Windows 候选 `eda3559a` 比较，两次相对各自基面的 crates 和 scripts 稳定 patch-id 均为 `15cb908ca0ccd79b55e686dc34365442e25ef185`。上游新增 Linux 准入验证，合入另验两目标。
- 核对 Windows 回签 `52902e76` 仅追加计划，父提交是指定候选。auto-lang 2a482ac0、auto-down 48cd962f、auto-web 10db1317、auto-man 80527ac4 三端制备所采用的依赖及三个 Cargo.lock 摘要见计划 §9。试件清单 SHA-256 为 `d2f3dd6a680c27e731c53d392d3df95a99d5a49a9b61910b1a886952791f4833`。未改样本、主题或锁。

## 逐项核验

| 验收 | 可复核结果 |
|---|---|
| AC-01 | [试件生成器](../../scripts/stage_counter_iteration.py)先拒错提交，再取 Git 字节并验证唯一内联 +。检查[命名测试](../../crates/auto-ui-runtime/tests/plan275_component_iteration.rs)从受检源构造桌面桥，按实际绘制文字落点击中，键盘经过同一 surface。B 首击捕获旧预期 1 与实值 2 的差异，↑ 仍加 1。逐步核模型、文本、四种根颜色、关闭和新会话。初始模型正确而画布为 #090e1a 的反例已修复。 |
| AC-02 | 回读 Spark 独立 AV、A2R 各 A/B/A 及两者 RQ 的 B，共 8 条序列与 8 次重开。核 X11 映射、窗口所有者、宿主末窗退出、AV completed 和引擎、A2R 源码及生成业务摘要。64 次有效派发，重开未派发，RGB 随主题变化。两种架构各自的 ELF 只在 B 改变。错架构、错凭据拒绝和恢复原凭据的实测见 §9～10。 |
| AC-03 | [操作表](../guides/counter-iteration.md)由第二端复现，Windows 原生 175%、96 DPI 兼容及 Home 共 15 窗 54 次有效派发。Aunix 复读 wl04 的 xdg_toplevel.close、Wayland 焦点、24 次派发和 30 帧，6 个不同 PID 全部正常退出。按钮走真实控件路径，方向键走 Wayland，未声称物理鼠标覆盖。排除强杀轮次和诊断行干扰的轮次。 |
| AC-04 | 从源、消息到绘制与退出交叉核验。核 [AV 绑定](../../crates/auto-ui-runtime/src/ui/ace_node_desktop/design.rs)仅从依赖取得校验后的目录，先检查字段和模式再一次发布。窗口持有作用域。生成端先注册再初始化，语义根覆盖整窗。带标题的 Iced 入口与另一入口同用 MCP 订阅，未开启时返回空订阅。未引入按计划或样本成功的产品分支。 |

冻结树新测试 test profile 发现 1、执行 1、排除 0。准备与发现 22.77s，执行整命令 1.48s，体内含关闭 1.122716073s。显式离线构建，测试体没有外部编译。实机操作与冷构建单独计时。新 Rust 文件 rustfmt、改动行格式、git diff --check、Python 语法、指南 Bash 语法和链接均通过。原候选 runtime 库告警由 285 降到 284，tools 保持 27，未见新增告警或产品调试输出。

## 范围和交接

[主题作用域和原子发布](../specs/ui/theme-scope-and-publication.md)已有相关约束，[组件与 Store](../specs/runtime/component-and-store-instances.md)的实例与状态归属未变。无需 SD，三项规范元数据保持空。未发现未批准的绕过、延期或新增债务。单根字段与条件明暗的覆盖不扩展到任意设计表达式。保留 AV 与生成窗布局差异、原生 100% 显示器交 W3、独立宿主完整矩阵交 S2d、Notes 交 S2e 的边界。

合入方按 AC-05 核冻结的 UI 定向并集、重新发射和两目标验包。在 [UI 设计 §8](../design/autoui/m3-linux-runtime-and-delivery.md#spark-first-ui) 与计划索引记录已验入口和平台限制，发布报告、修复本仓归档引用，向 D7 提供版本与结果。D 路线规定 UI-275 只写 UI 仓。三机清理各自核账，Windows 需单独确认。
