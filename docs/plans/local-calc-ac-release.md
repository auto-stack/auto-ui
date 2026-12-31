---
plan_id: LOCAL-UI-CALC-AC
status: executed
feature_name: calc-ac-release
author: [Codex]
created_at: 2026-12-28
updated_at: 2026-12-31
plan_revision: 1
current_step: 3
total_steps: 3
depends_on: []
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---
# AC 原生桌面宿主与 Calc 对比验收

> **2026-12-31 交接**　两仓从 `master` [接续](../design/autoui/desktop-release-roadmap.md#spark-handoff)。`codex/spark-desktop-handoff` 保留作历史对照。下文引用的本地工作树和授权范围对应各自验证阶段。

## 0. 变更摘要
本地试点，最初授权范围为实现与实测。未在 Spark 取号，待集中登记，不更新计数器。当时未上传、部署或合入主线。

## 1. 目标
以未修改 AutoCalc 2.1.1 的 Windows x64 原生 release 为验收对象。开发测试留在本机，不替换已安装应用。

## 2. 架构方案
沿用 ac.mod/1、ac.state/1、AutoUI 和 Iced。AC 在构建机编译应用事件与计算。窗口绑定和资源同批预编译，任何不兼容都要显式失败。不得在客户端加载源码、启动编译器、用 AV 执行内置功能或回退 A2R 事件。

## 3. 技术栈
Windows x64 MSVC、Rust、Cranelift、AutoUI、Python 3、PowerShell 7。

## 4. 需求分析与背景调查
基线 auto-ui@2a0200f51，参见 docs/specs/runtime/native-codegen-semantics.md 及 auto-lang 的 Design 63。AutoPacs 发行规范 docs/specs/software/release-build.md。旧实验 D:/autostack/plan-artifacts/calc-ac-a2r/ac/README.md 复现单源拒绝、117 处字符串不匹配、15 处所有权、短路循环和内存表问题。冻结 auto-calc@e3b63e935c128bd6b15ee12996b0e89b24e71f01，不能用上轮改写副本通过验收。

## 5. 详细设计
tools/ac-desktop 对接原生模块，校验调用和释放，生成控件、键盘、状态绑定并隔离本机数据。编译与重复测试分开执行，独立目录运行。

### 规范增量
SD-01 docs/specs/runtime/native-codegen-semantics.md 增加独立原生 AC 窗口合同及失败边界。 对应 AC-01..03，正式发布状态留待复审后登记。

## 6. 测试设计
V-01 对照冻结七个文件的 Git 对象和 SHA256，除正常案例外复现旧版失败。V-02 在真实 Win64 调用路径核验 du_trim("0") 和非零串、2−3、2+3、科学及位运算，核对结果和重启恢复。V-03 缺失、错配或损坏组件拒绝，禁止静默回退。分别核对编译、大小、首帧、工作集、私有内存、运算和系统负载。重型准备、人工性能实验与日常测试分开，新增用例每例不超过 10 秒。复审和汇总固定组由后续合入阶段执行。

## 7. 验收标准
AC-01 原始应用零改动、发行优化有证据。AC-02 原生执行正确、无开发依赖，宿主能保留历史。AC-03 负控与对照测量可重放，清楚说明未覆盖项。

## 8. 执行步骤
D:/autostack/.wt/calc-ac-release/auto-ui，分支 local/calc-ac-release，证据 D:/autostack/plan-artifacts/calc-ac-release。本地两仓协作，合入另行复审。
- [x] T-01 work · 独立加载预编译组件，校验身份、字段与消息签名，管理状态和持久化。 V-01 / AC-01
- [x] T-02 work · 用 AutoUI 预编译窗口、主题与绑定，对接 AC 事件和计算，生成桌面程序。 V-02 / AC-02
- [x] T-03 work · 用隔离配置验证按键、科学/程序员模式、重启、坏模块拒绝，并同机复测性能。 V-03 / AC-03

## 9. 复审记录
stage: new · LOCAL-UI-CALC-AC r1 · outcome: pass · next: work。仅本地立项，用户本轮已授权。未执行正式复审、合并或上传。


stage: work · LOCAL-UI-CALC-AC r1 · outcome: executed · next: review。2026-12-28 本地执行 3/3。尚未独立正式复审、合入、上传或部署。

- T-01 / V-01 已通过。b705a5775 绑定根状态与调用回执。真实模块两项测试通过，支持 UTF-8、错型拒绝、不同映射隔离、释放和重新加载。guest/run-9a2edcc127d64a87b34873bddf4331fd/tests.log 共 0.03 秒。
- T-02 / V-02 已通过。4bf8ebff8 丢弃生成器的 Rust 事件与运算，保留静态窗口并接回 109 个 AC 消息和 85 个 AC 属性，5 个输入框读取实际输入槽。adapter-tests.log 3/3，0.001 秒。current.log 从未改动的工程生成单 EXE，两次测量路径的代码段一致。SD-01 已同步运行时规范。
- T-03 / V-03 已通过。validation.log 核对输入、产物、自检、首帧与按键截图、正常退出清理及跨进程历史。final-guest.log 共 181 个场景、1,138 个事件，175 组全等。另 6 个程序员除法场景 AC 符合独立预期值，A2R 生成的分组条件丢失括号，详见 guest/README.md。对照实现未改动。受测入口支持单根 Calc 及其当前静态生成格式，构建机仍须提供 Rust UI 生成器。

交付与性能证据根目录为 D:/autostack/plan-artifacts/calc-ac-release。详见 报告.md、summary.json 与 validation.log。复核命令为 python -B validate.py。直接重建为 python -B rebuild.py ac。各次编译准备与重复性能实验独立计时，未并入短回归。合入前另行处理正式编号、复审与固定组验证。

## 10. 待澄清事项
正式编号待 Spark 主检出按仓分配。禁止代填。仅验证 Windows x64。
