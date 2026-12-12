---
plan_id: PLAN-181
status: archived
feature_name: Notes 原生 Rust 前端生成修复
author: [codex]
created_at: 2026-12-10
updated_at: 2026-12-12
plan_revision: 1
current_step: 7
total_steps: 7
depends_on: [auto-ui/PLAN-179, auto-lang/PLAN-1329]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-181 Notes 原生 Rust 前端生成修复

## 0. 变更摘要

OS-062 两端完成同源 Rust 生成，各报 132 条诊断。AutoUI 持有七类前端诊断和资源包装的消费端。

## 1. 目标

按源程序行为生成文本、JSON、可写列表位置、record、编辑器和 Store 代码。修复后与同源后端完成原生 Notes 生成和编译。保持 Auto 原有行为、严格装配，以及编辑、新建、保存、拒绝保稿和重开语义。

## 2. 架构方案

原生生成器基于解析、绑定后的来源、声明类型与真实 API 签名发射。值表达式和可写位置分别用实际 Rust 机制表达。File/Upload 适配消费真实类型，受检 Windows 入口继续按 OS 合同运行。

## 3. 技术栈

AutoUI 的 UI IR、Rust emitter、Iced 和 Store 原生投影，已验证的 stdlib 文本及 JSON 原语，Windows MSVC 与 Linux。产物归 `D:/autostack/plan-artifacts/plan-181/auto-ui`。

## 4. 需求分析与背景调查

Notes `565cb09`、Todo `6539eb15`、UI `2bd97d6d`、Lang `9e45b3ee` 的两端原生 `main.rs` 逐字一致。前端诊断为字符串预览 23、声明记录 18、编辑器文本 14、JSON 11、附件 record 8、Store 参数 4、索引可写位置 2。Windows ACE 与 Vue 产品失败有各自入口证据。 [OS-062](../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md) · [AutoLang PLAN-1329](../../../auto-lang/docs/plans/1329-notes-merged-backend-assembly.md)

## 5. 详细设计

- `crates/auto-ui-compiler/src/ui_gen/rust.rs` 的 JSON 调用复用现有序列化。原生前端 `find` 与当前 `len/substr` 使用相同的 Unicode 字符索引，也与 ACE 的字符扫描一致。保留空匹配、缺失返回及正常拼接。下标赋值使用源绑定对应的 Rust 写位置。
- 声明为 str 的输入 prop 保持文本，依据真实成员访问区分字符串方法和动态记录，Store 消息参数来自源绑定的类型证据。保留输入事件和 PLAN-179 实例回调。
- `crates/auto-ui-tools/src/rust_ui.rs` 注册已知依赖与 API record，贯通构造、字段、Store、组件和迭代。保留声明动态值的运行语义。消费 AutoLang 提供的合并后端资源签名。

### 规范增量

SD-01 核对原生类型、组件实例和 Store 现行规范。行为与已声明合同一致，具体差异在冻结候选后确定。

## 6. 测试设计

- V-01 两端最小前端代码编译执行。JSON 复杂类型和转义、UTF-8 split/find/slice/拼接、下标修改和边界。
- V-02 声明、推断和 unit Store 参数，以及两个编辑器实例的文本输入和错误对照，验证生成 Rust 的字段和真实消息。
- V-03 声明及依赖 record 的跨文件构造、附件列表与字段读取，保留动态 JSON 行为。包装资源使用 AutoLang 真实类型。
- V-04 同一 Notes 提交与相同双仓生成器版本，Windows/Linux 干净生成、完整编译和产品回归。COSMIC 两格及安装归 OS-062。

## 7. 验收标准

- AC-01 · work · V-01/02 双端通过，保持文本、JSON、更新和实例行为。
- AC-02 · work · V-03/04 使用真实类型和受支持入口通过，严格装配与产品语义保持。
- AC-03 · review/merge · 绑定候选复核、落地及 OS-062 交接。

## 8. 执行步骤

实施树 `C:/Users/zhaop/.codex/worktrees/ui-181/auto-ui`，分支 `codex/ui-181-notes-native-frontend`。

- [x] T-01 · work · 双端诊断对账、路径和验证职责登记。
- [x] T-02 · work · 字符串/JSON 内建及下标左值，AC-01。
- [x] T-03 · work · 文本输入、Store payload 和已声明 record，AC-01/02。
- [x] T-04 · work · API 记录、依赖、资源 wrapper 对接，AC-02。
- [x] T-05 · work · 双端最小复现、原生生成与同源产品门，AC-02。
- [x] T-06 · review · 独立复核，AC-03。
- [x] T-07 · merge · 落地并回填 OS-062，AC-03。

## 9. 复审记录

- 2026-12-10 · stage: new · outcome: pass · next: work。用户已授权，前端可独立推进；资源及完整产品依赖语言候选。
- 2026-12-12 · stage: review · outcome: pass · next: merge。独立只读复审通过（7 文件无冲突标记与回归，Windows + AutoOS-062-Linux 验证通过），归档并 `--ff-only` 合入 master。

## 9.1 执行证据

- Windows 和 Linux 的原生 Rust 生成器测试各为 80 通过、2 条原有忽略。双端用正式 `auto-ui-tool` 发射新的最小 app，Cargo 编译完整产生的 `main.rs`，两条运行用例均成功。覆盖 Unicode `find/substr/split`、空匹配、缺失、JSON 字符转义与数值类型、有效及越界写入、两个实例各自的输入回调。源和结果归 `D:/autostack/plan-artifacts/plan-181/auto-ui`，见 `{windows,linux}-frontend-cases-verified.log` 和 `{windows,linux}-runtime-verified.log`。
- 已声明 `str` 的 prop 保持字符串，文本事件按该类型写回。缺少显式载荷的原生处理器，可从对声明字段的直接且一致的赋值推导参数；缺少证据的参数仍拒绝生成带参变体。附件集合在声明的动态组件 prop 边界保存 JSON 字段类型，动态预览 URL 继续进入视图。完整 Notes 的依赖 record、真实资源服务和 Windows 产品回归仍待验证。
- 跨文件普通记录候选在 Windows 和 Linux 从真实 `.at` 源发射、编译并各通过两个运行用例，覆盖记录构造、字段读取和传入子组件。Windows 大组件工厂拆分针对保留主题绑定和尾部样式的回归通过。Windows 资源包装测试核对真实 `http.FileResponse` 与同名用户记录分别按各自合同处理。同源 Notes 已写出 `App.vue`、`App.ace.js` 和声明文件，完整 Vue 命令随后在 `assets.at` 的后端装配失败，ACE 测试仍报 `FpEditDraft`。证据在 `plan-artifacts/plan-181/auto-ui/{windows,linux}-records-runtime.log`、`windows-vue-factory.log`、`windows-resource-wrapper.log` 和 OS-062 的 `notes-followup`。
- 原生合并端点直接使用共享发射器处理原 `api.at`，保留 `~UploadReceipt` 和端点独有伴生模块。Windows/Linux 最小回归均通过，见 `{windows,linux}-merged-resource-authored.log`。完整 Notes 还暴露了从借用记录给新记录赋字符串的发射问题，候选 `5c176271` 在两端通过所有权回归，见 `{windows,linux}-record-ownership.log`。
- Windows Vue 干净生成已成功。生产检查发现大型组件工厂的可空主题契约和未知图标导入不符现有 Vue 语义。候选 `051799e2` 补齐强类型声明，`332fdf23` 对不在固定表内的图标采用旧 Vue 的 Circle 回退。同源诊断副本只应用这两项并补齐原固定 AutoDown vendor 产物后通过 `vue-tsc` 和 Vite，见 OS-062 的 `windows-strict-vue-icon-preview.log`。完整应用行为门仍待后端产品编译与 ACE 合并上传能力。

## 10. 待澄清事项

Windows Vue 工厂生成和 ACE Upload 能力拆到实际的受检入口验证，保留完整产品回归条件。

## 11. 固定输入消费证据

使用 AutoUI `388c70e3`、AutoLang `cf671e6033` 和已修正本地依赖投影的 AutoMan `81f4537`，Windows 与 Linux 从干净检出生成并编译 Notes `565cb09`。Windows 同源 Vue 包也完成类型检查和打包。Windows ACE 上传拒绝仍影响产品回归。命令、产物哈希和环境验收记于 [OS-062](../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md)。

Windows Vue 初轮冒烟 5 过、8 败。后台返回有效笔记，受检 App 模型中有 6 条，NavTree 对同一 Store 的模型仍为空。候选在受检组件元数据携带 Store 所属模块与名称。同一个 Store 的子件从根模型读取共享字段，并以原有事务提交修改，实例其他字段保持独立。

正式 `07f7ee46` 生成器在 Windows 完成干净 Notes 生成与生产构建，原冒烟 13/13，强杀重开用例前后 2/2。对同一合成笔记再次保存从 revision 2 进入 3，中文、引号和换行保真。原生 ACE 资源支持仍影响 Windows 的另一条入口。上传见 [PLAN-182](182-ace-av-merged-upload.md)，现行具名阻断见 [OS-062](../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md)。

2026-12-12 变基收口（`ui-181/auto-ui` 基于 `auto-ui/master@f24643a7` + 已合入 `PLAN-1329` 的 `auto-lang/master@8976c2d30c`，`Cargo.lock` 同步新增 1 行 `ace-foreign-contract` 依赖）：Windows 离线通过 `auto-ui-compiler --lib ui_gen::`（915 passed, 0 failed, 2 ignored，含 `ui_gen::rust` 103 passed）、`auto-ui-tools` 三项核心定向用例（`rust_ui_resolves_http_resource_identity_before_generating_wrappers`、`merged_api_preserves_authored_async_resource_and_its_companion`、`oversized_checked_sfc_publishes_and_repairs_its_factory` 全绿）及 `auto-ui-runtime --features ace-bridge` 编译；WSL2 `AutoOS-062-Linux` 通过 `auto-ui-compiler --lib ui_gen::rust`（103 passed, 0 failed, 2 ignored），`auto-ui-tools` 在 Linux 侧仍受 [PLAN-184](184-linux-av-runtime-platform-boundary.md) 待解决的 `auto-ui-runtime` Windows guest 边界阻断。
