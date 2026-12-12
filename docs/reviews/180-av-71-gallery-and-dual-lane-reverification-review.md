# PLAN-180 Windows 双轨收据复审

2026-12-13 · r1 · review_scope: final · pass

Codex 在同一会话单独复核冻结树、候选与反例。未另设人工复核人。执行完成版 AutoUI 12abe035 的计划文本 SHA256 为 2bc4edcc3ca85287c55f1a722eae98cfc6892b1c33a7d6fc9cc9b2b964a5b490。核准范围为 AV 窗口、视觉对照和 A2R 入口审计。PLAN-159 原图及计时缺失经用户确认，保留 67 项出窗及 4 项失败逐条对照。

| 冻结树 | 基面 | reviewed_commit |
|---|---|---|
| C:/Users/zhaop/.codex/worktrees/ui-180/auto-ui · codex/plan-180-av-gallery | ae77a0c238afe2dd8d35d8842f89aa52cd27bcb5 | 384826199a0aaeeb2816ed66a1e62f295c525298 |
| 同组 auto-os · codex/plan-180-host-gallery | 4b9448dd11a3f8770720bfa902e373d018bfc1c6 | 5a0adffd56dae5a4e8a8f79dac03f09fa10ed95b |

## 逐项核查

- AC-01。按 inventory.json 回算 v12 原装三工具 SHA256，逐项检查运行命令。有效输入见 input-deltas.json，记录实际哈希和收据 SHA。相册单独验证 c152385 上的 AV 差分，原补丁逆应用检查通过并从试验树撤下。主线相对 API 由 377830b 修复，不把专用协议带给 Vue。AutoOS 工作树相册子检出的不同 HEAD 未暂存，合入范围只有 Widgets 首页路径。
- AC-02。对 125 次尝试保留首次失败、进程残留或内容不符合的记录。逐项核对 71 个有效窗口，实数 40+29+2，HWND、窗口 PID、完成轨迹、退出码、可解码图片与目检 SHA 相符。排除旧首页报错、相册扫描失败和无有效设置数据的尝试。界限包括独立编辑器的未连接提示。A2R 五次按原身份、最后一次有效结论归并，28 个唯一应用通过，排除 AutoScape。V-NEG-AND-BA01 的 5 项均通过。
- AC-03。校验 71 个唯一键、CSV 及 HTML 的链接，核 155 留存的 36 个图像哈希，159 图片和计时留空。核查所有采用行均正常关闭，无遗留或强杀。验证工具为 D:/autostack/plan-artifacts/plan-180/auto-ui/report.py 和 verify-final.py，执行时使用冻结工作树。采用行、首屏及输出内容摘要见计划 §7.3。
- AC-04。交付 1324 的承接者 1336，版本与范围沿用 v12。示例保留原后端和业务方法，三个包仅显式选择桌面 API，Chat 声明流类型，Notes 改按元素持有标签，Reader 转移标题，Database 处理整数解析空值。受影响的 12 示例加载用例复测 1/1，另 12 项按相同输入复用。A2R guest 8 通过，1 个原显式构建档排除。已落主的 f03ccbc7 解决冻结测试源的 3 个重复定义，原源单跑仍编译失败。复核新增行未引入调试输出或无归属告警，两个提交范围 diff --check 通过。

## 额外检查及交付边界

Vue 额外回归 golden-before.log 和 golden-after.log 均失败。去掉唯一目录改名后，实测 87 项及合计完全相同，合计 1837571 字节、bcf98877ac7e8a16，旧样本合计 1802559 字节。实际与旧样本的 32 项差异前后相同，未更新散列，未把该旧失败算作通过。按原范围登记为独立 Vue 债务。本次无新公开契约，规范增量为空。剩余收尾为两仓落主、归档、交接及守卫后清理。
