---
plan_id: LOCAL-UI-CALC-STATIC
status: execution_done
feature_name: calc-ac-static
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
# auto-ui · AutoCalc 静态原生桌面试点

> **2026-12-31 交接**　两仓从 `master` [接续](../design/autoui/desktop-release-roadmap.md#spark-handoff)。`codex/spark-desktop-handoff` 保留作历史对照。下文引用的本地工作树和授权范围对应各自验证阶段。

## 0. 变更摘要
本地增量项目。最初仅授权两仓实施和实测。依照 Spark 统一取号规则保留本地标识，不写计数器。

## 1. 目标
Windows x64 原版 AutoCalc 2.1.1 直接 release 编译，消除逐事件全量复制、A2R 视图依赖、启动展开模块。修复对照链运算分组。

## 2. 架构方案
应用逻辑由 AC 编译，AutoUI 只用原始声明绑定原生控件。对象在构建期与宿主链接，保留旧动态路径。静态数据和多实例边界要可验证。两仓协作，A2R 基线须走实际修复版发射器。

## 3. 技术栈
Rust、Cranelift、MSVC、AutoUI/Iced、Python 3。本机 Release SDK。

## 4. 需求分析与背景调查
基线 auto-ui@e59ef5bf9，docs/plans/local-calc-ac-release.md 第 9 节、AutoLang docs/design/63-ac-autoui-native-host-seam.md 及 docs/specs/runtime/native-codegen-semantics.md。上轮宿主每事件读 53 字段、12 键，先生成 A2R 再改装并展开 DLL。上轮 6 例程序员除法丢括号。冻结 auto-calc@e3b63e935c128bd6b15ee12996b0e89b24e71f01。只在独立工作树修改，旧工作树及用户改动保留。

## 5. 详细设计
tools/ac-desktop 从原始视图生成控件、按键、主题、属性绑定。AC 路径不运行 A2R。
接入静态客体和增量状态、持久化。验证应用无临时模块依赖，统计事件成本。
在真实 A2R 生成链修复表达式优先级，验证六项错误与负控。重跑同源对比。

### 规范增量
SD-01 更新 docs/specs/runtime/native-codegen-semantics.md，补入静态构建与增量交接，保留兼容边界。对应 AC-01 至 AC-03。不改路线图或默认发布策略。

## 6. 测试设计
V-01 核对原始 Git 对象和静态产物，禁用 A2R 输入，拒绝错误来源和签名。V-02 核验字段读回次数和完整状态、窗口与重启。V-03 用真实发射器重放 181 场景，独立核对除零和优先级；重复计时构建、大小、启动、内存、交互、求值。工作阶段以目标回归和实物联调为主，单例 10 秒内。显式准备、性能实验另计，合入门禁后置。

## 7. 验收标准
AC-01 原始七模块一致，AC 无需生成 A2R 业务/视图或启动展开原生模块。AC-02 增量同步可验证且 UI/存储正确。AC-03 原六例修复并无新增差异，有可复验比较报告。

## 8. 执行步骤
D:/autostack/.wt/calc-ac-static/auto-ui，local/calc-ac-static。证据 D:/autostack/plan-artifacts/calc-ac-static。
- [x] T-01 work · tools/ac-desktop 从原始视图生成控件、按键、主题、属性绑定。AC 路径不运行 A2R。 V-01 / AC-01
- [x] T-02 work · 接入静态客体和增量状态、持久化。验证应用无临时模块依赖，统计事件成本。 V-02 / AC-02
- [x] T-03 work · 在真实 A2R 生成链修复表达式优先级，验证六项错误与负控。重跑同源对比。 V-03 / AC-03

## 9. 复审记录
stage: new · LOCAL-UI-CALC-STATIC r1 · outcome: pass · next: work。用户本轮授权，待实际验证与后续独立复审。


stage: work · r1 · outcome: execution_done · next: review。工作树 D:/autostack/.wt/calc-ac-static/auto-ui，分支 local/calc-ac-static。AutoLang 73a3637a9c，AutoUI 3b564a742。用户仅授权本地，尚未正式独立复审、分配 Spark 编号、合入或上传。

- T-01 / V-01 · 97bca84d0。tools/ac-desktop/native_view.py 从原始源码解析 239 个按钮、5 个输入框、52 个按键绑定、109 个消息、85 个计算属性。run/build_pair.py 从 PATH 移除 Node、auto、auto-ui-tool，静态构建通过。views-tests.log 9/9，0.019 秒。篡改主题和链接输入、未知字段及签名错误均拒绝。
- T-02 / V-02 · 052d5caa5、97bca84d0。静态宿主以回执位图和存储版本选择读回，缓存按实际值变化失效。host/shipped/test.log 0.01 秒覆盖重启、克隆、独占与存储边界。host/shipped/compare-sfjjchni/stats.json 对照 1,138 次事件，60,314 次全量读回减为 15,498 次，存储读取 13,656 次减为 2,940 次。五组实际截图像素一致。局限于当前 Calc 声明子集及单活动根。SD-01 已写入原生生成规范。
- T-03 / V-03 · 5ce515ca3，在 crates/auto-ui-compiler/src/ui_gen/rust.rs 共享二元操作数分组规则。a2r/unit-before.log 复现失败，a2r/unit-all.log 82/82，1.21 秒。两项冷构建 E2E 未跑，另用产品发射工具全路径。a2r/controls.log 真零除数仍拒绝，原六项独立预期通过。静态成品输入与 Rust 对照 181/181 一致，最长单例 0.305 秒。3b564a742 补入变动表达式，避免把预览缓存命中当作求值。性能结果见报告。

证据根目录 D:/autostack/plan-artifacts/calc-ac-static。报告.md 与 run/all-metrics.json 由原始数据生成。运行 run/validate.py 验证身份和样本，host/replay.ps1 -Mode Run -Build ./shipped 在 host 目录重放已准备的测试。编译准备、重复性能测量和界面取图独立于短例。合入阶段的固定组和全量平台门禁仍待执行。A2R 发射器本轮编译单元使用优化构建，其余工具依赖复用本机调试缓存，两版应用使用相同 Release SDK。高后台负载下的启动数据只适用于本次实验。

## 10. 待澄清事项
正式编号待 Spark 分配。
