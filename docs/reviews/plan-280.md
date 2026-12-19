# UI-280 r1 独立复审

2026-12-20 · review_scope: final · pass

独立上下文 Codex ui_review 只读核验代码、测试和实包证据，由实施会话记录。专树 /home/zpm/.codex/worktrees/ui-280/auto-ui，codex/ui-280，基线及授权契约 7d480ad7 §1～8，reviewed_commit 为 1a7dbaed331e82b117d0fe3cb51d20ce31105c14。主检出交接 62b2375b，依赖 auto-lang feeaa232c、auto-down 48cd962、auto-web 10db131，消费者 auto-term ec8812a。专树干净。复审未重复拉起窗口或测试。

- AC-01、SD-01 通过。a2r_linux_pkg.rs 先落 Cargo.toml 后注入模块和依赖，相对路径及各级链接检查、最终 main.rs 与侧车源码摘要成立。核对实际 C8 和 ELF、发行记录、库摘要。5 项测试通过，缺件、越界、发行记录错配及 ELF 变更均有拒绝依据。外置库摘要仍由产品单独核验。
- AC-02、SD-02 通过。frame.rs 与 package_view.rs 以同实例、同键和同动作重验终端消息，保持文本顺序。A2R 生成通知由产品按键排空。核实私有 X11 下 AV 和 A2R 独立窗及 RQ 的真实进程、PTY、输入、复制 1234、调整几何及清场。首次同进程 resize 失败保留，隔离重跑 62 过、1 诊断忽略。时序见[计划 §9](../plans/archive/280-spark-terminal-delivery.md)。
- AC-03 通过。未见阻断 AutoUI 合同的遗漏、绕行或新增未处理告警。规范增量限上述发射与终端控制。AC-04 交本地合入、核验和清理。物理桌面当时锁定，TERM-029 的实机补验、Windows、Aunix、安装及整体里程碑均不在本次裁定内。
