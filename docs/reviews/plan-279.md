# UI-279 复审 · Spark 嵌套 Weston

2026-12-19 · r1 · review_scope: final · pass。Codex 在原实施上下文执行独立复验 H02，主 Agent 对 H01 的全部现场结果另行只读交叉核查。此前 OS-101 执行者提出的登录绑定与 RQ 假就绪问题已在本次复审前加反控并修复。

- 基面 `e5df9779214831673e3acb0bbc6b298e5e7b645f`，`~/.codex/worktrees/ui-279/auto-ui`、`plan-279-dev`，reviewed_commit `76e86619ee35de02cb796546a4f1786444bdbaa9`，无未提交变更。计划执行交接版本为 7c61833b，SHA-256 `a486602e4162841f6dbacfe410e82d3a23aedee5355794b5021c2eaff9f5a7bc`。锁、同组只读依赖和二进制按 [计划 §9](../plans/archive/279-m35-spark-nested-weston.md) 复核，独立开发目标及窗口入口均未改变。
- AC-01 · 核 `scripts/spark_weston.py` 的启动与登录复核、Xorg 所属用户与会话、可选 Xephyr 父显示、X11 后端和净化环境。SO_PEERCRED 关联本轮 PID，探针必有四类全局，RQ 监听 inode 对应实际进程。引用同版 28/28 进程测试，发现 0.007408s、含清理总计 9.218783s、最长 1.314168s；逐例时长见计划。C 模块单独预制，无日常隐式编译。
- AC-02 · H01 全部 10 轮 Weston 的 socket 不重复。核独立窗和 RQ 实际表面、缓冲区与协议输入，A 和恢复 9 帧逐像素一致，B 首次点击能区别于 A。RQ 焦点离返、改尺寸重绘与业务轨迹均有实证。先有 close，再有末窗关闭和客户端 EOF，双方均退出 0。未把崩溃或旧锁屏轮计为通过。
- AC-03 · H01 的 22 个 Weston、应用启动或 RQ PID 均无残留，另查客户端和运行目录。原登录 X11 前后可用。显式断开 Weston 返回 3，重开 0；独立错 socket 的客户端 NoCompositor，工具 101、AutoMan 1、启动器 4。父 Agent 首次以启动器 failure 字段查错连接，核实际 client-exit 之后对账通过，独立核查 0.128009s。
- AC-04 · H02 在同一激活、解锁会话复验，6.56s 含环境检查和退出。独立 B 2.907s，状态依次 0,2,3,3,3,2,0,0,0。只读断言初次把 Reset 后的 0 错写为 1，按源代码和独立操作表更正，原始结果不变。故意错 socket 再次返回 4，Weston 整轮至回收 0.526482s。恢复 A 1.188s、原生 X11 A 0.947s，均无继承派发。清理仅跟踪本人受监进程与本轮端点。
- 未发现未批准的范围延后、测试削弱、运行时替换、仓内临时材料或调试输出。仅交付脚本和 [开发说明](../guides/spark-weston.md)，不改发行特性与生产协议，不产生 SD 项。已保留 Pixman、tiny-skia 及外部合成器风险边界。AC-05 由合入阶段核冻结差额、UI 设计 §8、操作表、路线引用及清理。
