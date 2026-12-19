---
plan_id: PLAN-265
status: drafting
feature_name: M3.5 X3 · Spark 交叉构建 Counter 与 Aunix 实包验收
author: [Codex]
created_at: 2026-12-18
updated_at: 2026-12-18
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-tools, auto-ui-runtime]
current_step: 0
total_steps: 7
---

# [PLAN-265] M3.5 X3 · Spark 交叉构建 Counter 与 Aunix 实包验收

## 0. 变更摘要

把 UI-251 的 Counter 实包生产路径移到 Spark 试运行。先由 ARM64 原生发射器生成受检 Rust，再用 X1 和 X2 交叉编译。对两种窗口、同源变体、错误包与失败回退取得可复核结果。保留 Windows 制备入口。

## 1. 目标

让同版输入在两种构建宿主上都产出 OS-099 可消费的 x86-64 GNU 包。Aunix 在包只读且没有编译工具时可独立启动、经 RQHost 启动并正确响应键鼠。向 X4 提供单包函数、清单与回退方法。

## 2. 架构方案

以 `scripts/build_aunix_a2r_package.py` 为单一 CLI，保留 emit、编译和 finalize，在提交前验包，提交后再独立核对。主机构建与目标构建分开。新增 Spark 参数采用 X1 工具描述、X2 验证后的 SDK 与独立摘要。包内清单和包外发布记录保持 OS-099 可读。扩展构建信息放在构建侧。

## 3. 技术栈

Python 3、Rust、auto-ui-tools、受检 A2R、Zig、Cargo JSON、COSMIC/Wayland 和独立 RQHost。 [执行指南](../../../auto-lang/docs/guides/m35-spark-execution.md#cross)给出两机交接与命令约定。所有拟增入口在完成对应任务前保持未执行。

## 4. 需求分析与背景调查

依据 [v0.6 总路线](../../../auto-lang/docs/roadmap-v0.6.md#v06-m35)、[Design 83](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#cross)、[X3 排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#x3)、[UI 设计](../design/autoui/m3-linux-runtime-and-delivery.md#m35-cross)和[UI-251 包规范](../specs/runtime/linux-a2r-app-package.md)、[OS-099 入口](../../../auto-os/docs/specs/release/linux-app-launch.md)、[X1](../../../auto-lang/docs/plans/archive/1386-m35-spark-cross-toolchain.md)与[X2](archive/264-m35-aunix-sdk-sysroot.md)。规划基面 auto-ui `58e9dc58` 和 auto-lang `a335a06856`，采用时重新核对。

从 `crates/auto-ui-tools/src/a2r_linux_pkg.rs` 查规范源清单、受检编译、Rust 工程、路径改写、验包和提交。旧脚本 `run_host_tool` 只因 debug 文件存在就可能直接调用，`cargo_build_linux_bin` 目前用 offline。UI-251 的合成 ELF 测试验证规则，旧实包摘要仅作历史证据。需另验新 ELF、实际启动和行为。

**接手条件**　立即准备样本、参考记录与脚本隔离。实包接 1379、X1、X2 和能在 ARM64 实跑的受检发射器。若宿主依赖失败，交 1381、1382 或 1383 的实际负责模块。无需等整套 AV、AC ARM64、S2c 或 S4d。UI-263 负责桌面特性。本案不改系统启动器。 按[共享文件分工](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#writers)交接。用户已批准规划，实施分派后仅改 auto-ui 本案范围。外仓依赖按实际采用提交只读核对，需改动时交责任仓。

## 5. 详细设计

### 5.1 锁定对照

- 使用 `examples/ui/002-counter`，入口 `src/front/app.at`。选同一提交、锁、依赖仓和主题。原版保持不动。变体复制完整工程到本轮材料区，只把活动代码中 `.Inc -> { .count += 1 }` 改为加 2。文件末尾另有注释示例，先排除注释再断言活动处理器匹配唯一。内联按钮、键盘绑定和其它单元保持原样。保存规范相对路径、单文件差异和源摘要。
- 两份均使用 app_id `counter`，不同输出根、工作目录、发布记录和测试用户数据。按同一改动在 Windows 只制备参考包，或复用输入、参数、实际 ELF 及 Aunix 行为完全可核对的收据。不能直接比不同 id、不同源或旧锁。逐项对照事件、依赖、目标、ABI、清单与拒绝语义，分别绑定实际 ELF 哈希。

### 5.2 最小改动顺序

1. 保持 Windows 参数兼容。拟在 Spark 增 `--toolchain`、`--sdk-sha256`，保留显式 `--zig`、`--sysroot`。按[交接约定](../../../auto-lang/docs/guides/m35-spark-execution.md#cross)重验两份输入。目标环境取 X1 模块并叠加 X2 的目标库，不能复制 .cmd 路径或将目标环境传给发射器。
2. 在本机以原特性、锁和隔离目录构建 `emit-aunix-a2r-app`。从本轮 Cargo JSON 锁定唯一 host bin，核 ARM64、来源和摘要，emit 与 finalize 使用同一份。旧预编译文件证据不足时重建。检查 `collect_canonical_source_manifest`、`compile_checked_project_to_a2r`、`emit_checked_a2r_linux_crate` 和 `rewrite_workspace_patches` 的实际输入、生成的 a2r_biz、Cargo.toml、依赖锁、路径与 build-record。不能跳过受检前端或把 Windows 发射件充作 Spark 生成。
3. 目标构建用 `--release --target x86_64-unknown-linux-gnu --bin autonix-counter --message-format=json`。记录原锁、生成锁和最终锁。若复制工作区锁需补生成工程节点，显式离线解析，逐项核新增/变动来源，冻结后用 locked 再构建。拒绝无法说明的变更、重复 bin、过期文件或错架构。保持纯 Wayland 特性闭包并核真实动态依赖。
4. 在隔离目录验 `bin/autonix-counter`、桌面入口、资源、服务、`package-manifest.json` 与外部 `counter.release.json`。按原验证器和 OS-099 字段绑定。候选完整后才允许切换，包和外部清单按同一代发布。模拟失败只操作自建可恢复测试根。现有脚本会清理同名工程，先拒绝输出交叠、根目录复用及链接越界。

### 5.3 真实错误与真实窗口

- 原 `--emit-mutations` 生成 UI-251 变异集合，按名称逐件核拒绝点。保留 `--inject-fail link` 兼容测试，当前实现注入 `compile_error!`，只计编译失败。另在隔离工程的最终 bin 链接指定不存在的目标库，证明实际调用 linker 且返回失败。再验 verify、promote、包与外部清单更新之间出错。逐次核旧目录和独立清单哈希、可启动及恢复。不得覆盖真实发布。
- 在 Aunix 用当前受信任的 OS-099 入口，独立根放一个 counter。普通用户、干净 HOME、只读包、PATH 不提供 Cargo/rustc，保留真实 Wayland 会话。先按 ArrowUp 再点内联 +，原版 0→1→2，变体 0→2→3，关闭重开为 0。两种模式都做。RQ 单独核宿主、实际进程和失联退出。不能回落到独立窗。记录无现场编译、无包内写入和退出回收。

**下游交接**　向 UI-266 交调用接口、输入指纹、单包与外部凭据的验证、拒绝明细和恢复步骤。与 S2c 明确本案只验 x86-64。系统包装和默认切换另归 S4e。 合入后同步[联合排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#x3)的状态、提交和归档入口，跨仓引用交语言路线负责人同步。

### 规范增量

下列是拟沉淀内容。review 核实交付范围后才填写前置元数据。仅补实测而未改变合同的部分记原因，不用规划结果替代当前事实。

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/linux-a2r-app-package.md` | Windows 单包制备 → 同源双宿主与真实失败阶段 | 保留整包和独立发布关系 | AC-01、AC-02 |
| SD-02 | modify | `docs/specs/runtime/linux-entry-and-packaging-decision.md` | 旧制备路径 → 增 Spark 候选的 Aunix 接收条件 | 防止误用开发后端或运行期编译 | AC-02、AC-03 |

## 6. 测试设计

**全部待执行。** work 逐项给出正反控和原始结果，review 独立核对，merge 验冻结输入与实际影响并集。所有计量都注明平台、准备、发现、运行和清理范围。

| ID | 输入与路径 | 预期及能识别的错误 | 验收 |
|---|---|---|---|
| V-01 | 同源原版和 inc2，Windows 参考及 ARM64 原生生成 | 只改一处事件，源和生成业务发生预期变化。旧 host 工具被识别 | AC-01 |
| V-02 | UI-251 三项原测试及新增脚本负控 | 保留事件、依赖和发布测试，错误工具/SDK/锁均具名拒绝 | AC-01 |
| V-03 | 两份真实交叉包和独立发布记录 | Cargo 唯一产物，GNU x86-64，目标 ABI 和纯 Wayland 可核查，原版与变体不会串包 | AC-02 |
| V-04 | 全部生成变异、旧 link 注入、实际缺库、verify 及 promote 失败 | 阶段可区分。验包错误启动前拦截，失败后旧包与旧发布记录一致并能重开 | AC-02 |
| V-05 | Aunix 原版和变体各跑 independent 与 rq | 四格均核键鼠、重开、只读、真实入口、无编译。RQ 失联退出 | AC-03 |
| V-06 | 同输入对比 Windows 参考，故意错配外部凭据再恢复 | 业务与拒绝语义一致，错件零启动，恢复后旧版和新候选分别可重放 | AC-03 |

### 操作顺序

在获准的 Spark 原生 Bash 会话、本案专树根目录，先按[指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md)设置已登记的 `M35_SCOPE`、`PLAN_NO=265` 与新一轮 `RUN_ID`，执行初始化段定义 `P` 和 `run_m35`。先核实际采用的 UI、语言仓和依赖。以下单包命令的两个新增参数须 T-03 落地。TC、SDK_ROOT、SDK_SHA256、ZIG 按指南准备。所有副本和变异在新目录。

```bash
run_m35 existing cargo test --locked -p auto-ui-tools --test plan251_a2r_linux_package -- --nocapture
run_m35 host cargo build --locked -p auto-ui-tools --bin emit-aunix-a2r-app --message-format=json
run_m35 tests python3 -B -m unittest discover -s scripts -p 'test_build_aunix_a2r_package.py' -v
run_m35 counter python3 -B scripts/build_aunix_a2r_package.py \
  --project examples/ui/002-counter --app-id counter --out "$P/original/counter" \
  --work "$P/work-base" --toolchain "$TC" --zig "$ZIG" \
  --sysroot "$SDK_ROOT" --sdk-sha256 "$SDK_SHA256" --emit-mutations "$P/mutations"
run_m35 elf readelf -hW -lW -dW --version-info "$P/original/counter/bin/autonix-counter"
run_m35 variant python3 -B scripts/build_aunix_a2r_package.py \
  --project "$INC2_PROJECT" --app-id counter --out "$P/inc2/counter" \
  --work "$P/work-inc2" --toolchain "$TC" --zig "$ZIG" \
  --sysroot "$SDK_ROOT" --sdk-sha256 "$SDK_SHA256"
```

在 Aunix 重新初始化每轮，PACKAGES 指本次只读应用目录的父级，RELEASE 指经过独立核验的本版外部清单。先核实入口支持的路径和本案独占会话。两个命令分别在完成交互并关闭前一窗口后运行。RQHost 由本次验收会话提供。

```bash
run_m35 independent ui-desktop --launch-installed counter --render-mode independent \
  --packages-root "$PACKAGES" --release-manifest "$RELEASE"
run_m35 rq ui-desktop --launch-installed counter --render-mode rq \
  --packages-root "$PACKAGES" --release-manifest "$RELEASE"
```

另起轮次验变体、Windows 同源候选和失败保旧。先校验原测试的实际发现数，拒绝仅因无依赖跳过的绿色。新增脚本测试需覆盖工作目录安全、输入身份和各阶段失败。

按 UI 本仓受影响用例复验，图形交互独占窗口。 Windows 只验自身与获准交叉制备，不在 Windows 或 WSL 执行 Linux 用例。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | V-01、V-02 证明 ARM64 实际受检生成、变体差异和原测试保留。 |
| AC-02 | work | V-03、V-04 有真 ELF、独立发布校验、真实链接失败、拒绝与保旧。 |
| AC-03 | work | V-05、V-06 两种宿主输入可比，Aunix 四格和回退实证完整，未替换正式安装。 |
| AC-04 | review | 复核是否误用旧 host、合成 ELF、默认特性、假链接失败或自行改写的发布预期，逐项核实键鼠结果。 |
| AC-05 | merge | 冻结版本核单包正负控、两端输入与实际消费者，交 X4 可重复的入口，旧 Windows 路径仍可用。 |

## 8. 执行步骤

一案一树，预定 `plan-265-dev`。分组参考 `D:/autostack/.wt/ui-265/auto-ui` 或宿主已关联的本案专树，Spark 采用经核实的对应原生检出。已有实施树不重复创建。主检出维护本文件。登记 `D:/autostack/plan-artifacts/plan-265/` 与远端实际路径，区分仓名，沿用下列任务 ID。

- [ ] T-01 · work · 冻结 UI-251、OS-099、原版与变体，用 V-01 固定 Windows 参考条件，标明缺少的当版证据。
- [ ] T-02 · work · 接 T-01 和 ARM64 宿主。独立重建发射器，核真实业务与路径，执行 V-01、V-02 原测试，记录首个依赖失败。
- [ ] T-03 · work · 接 T-02、X1、X2。改脚本接两份描述和目标环境，写隔离与锁测试，完成 V-02、V-03、AC-01，向 X4 先交接口。
- [ ] T-04 · work · 接 T-03。验发布身份、原变异和真实缺库，故障后核原包，完成 V-04、AC-02。
- [ ] T-05 · work · 接 T-04。预约 Aunix 窗口，验原版、变体、Windows 参考和断连恢复，完成 V-05、V-06、AC-03。
- [ ] T-06 · review · 接 T-01～T-05。独立复核 AC-01、AC-02、AC-03、AC-04、从输入到真实消费者的证据、反控、平台排除、警告与遗漏。失败退回对应工作项，记录复审提交和 SD 结论。
- [ ] T-07 · merge · 接 T-06。按 AC-05 验冻结并集、核合入身份及下游接收，沉淀规范、修归档链接、对账材料和受保护工作树，按本仓守卫与批量台账办理。

## 9. 复审记录

2026-12-18 · stage: new · PLAN-265 r1 · outcome: pass · next: work（先做 T-01 和脚本路径调查，接到宿主后跑发射器）。已核对计划结构、任务和验收对应关系、跨仓引用与 Bash 示例语法。未连接 Spark，未执行产品测试。按[指南 §4](../../../auto-lang/docs/guides/m35-spark-execution.md)记录后续任务和未验项。

## 10. 待澄清事项

若缺能运行的受检发射器、同源 Windows 对照或 Aunix 桌面会话，分别交语言、原制备与 OS 负责人。Windows 发射的 Rust 可以辅助定位目标链接问题，受检 Spark 发射和实机验收继续待办。
