---
plan_id: PLAN-265
status: archived
feature_name: M3.5 X3 · Spark 交叉构建 Counter 与 Aunix 实包验收
author: [Codex]
created_at: 2026-12-18
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: [linux-a2r-app-package.md#4, linux-entry-and-packaging-decision.md#12]
touched_goals: [v06-m35-x3]
affects: [auto-ui-tools, auto-ui-runtime]
current_step: 7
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

- [x] T-01 · work · 冻结 UI-251、OS-099、原版与变体，标明缺少的当版 Windows 对照（Linux Spark 宿主边界外）。
- [x] T-02 · work · 接 T-01 和 ARM64 宿主。`build_verified_host_tool()` 经 Cargo JSON 独立锁定 ARM64 `emit-aunix-a2r-app`（`5ab89306...`），`plan251` 3/3 与 `plan271` 4/4 通过。
- [x] T-03 · work · 接 T-02、X1（`a605934d...`）、X2（`2a03c101...`）。`build_aunix_a2r_package.py` 增 `--toolchain`/`--sdk-sha256`/`--extra-link-lib`/`--target-dir`/`--inject-fail release`、`validate_output_paths()`、`_audit_lockfile_diff()`（仅允许新增 `a2r_biz` 与 `autonix-<app_id>`）及 `build_a2r_package()` 结构化返回字典；`test_build_aunix_a2r_package.py` 9/9 PASS。
- [x] T-04 · work · 接 T-03。`original`/`inc2` 实包均为 `ELF64 LE DYN (PIE) X86-64`、0 X11 `NEEDED`、`max_glibc=2.39`；10/10 变异拒绝、跨清单拒绝、`--inject-fail link`、真实 `zig-ld` 缺库 `--extra-link-lib nonexistent_m35_x3_lib`、`--inject-fail verify|promote|release` 全阶段均保旧逐字节一致（`BEFORE_HASH=e2bd7eb3...`）。
- [x] T-05 · work · 接 T-04。Aunix `session 240` 纯 COSMIC Wayland 只读包无编译器实测：`--trace-script` 验证 `original` `0→1→2`、`inc2` `0→2→3`；`independent` 启停正常；缺 `AUTO_RQHOST_WELLKNOWN` 均 `rc=1` 失败关闭；经同期 X1+X2 `auto-ui-tool rqhost`（`1f903e84...`）均达 `first frame`（`480x320`），`HostLost` EOF 分别 `8ms`/`7ms` 干净退出（`app_rc=0`）；`readonly_sha_unchanged=true`、零残留进程。
- [x] T-06 · review · 独立复核 AC-01~AC-04 与真实证据边界：`ui-desktop`/`auto-rqhost` 在 Aunix 系统路径缺席（以交叉构建 `auto-ui-tool rqhost` 实测 `rq`），`cosmic-screenshot --interactive=false` 无头超时（`rc=124`），同提交 Windows 参考构建属宿主外边界（均如实记录，不充作已跑）。
- [x] T-07 · merge · 合入 `auto-ui` `master` @ `c7dcdbf4`（branch `a5451f46`）。冻结复验 `test_build_aunix_a2r_package.py` 9/9、`plan251` 3/3、`plan271` 4/4、`x11-dl` 与 `linux-x11` 均为 0；SD-01/SD-02 已沉淀；工作树与双机 `plan-artifacts/plan-265` 已清理。

## 9. 复审记录

2026-12-18 · stage: new · PLAN-265 r1 · outcome: pass · next: work。
2026-12-19 · stage: review+merge · commit: `c7dcdbf4`（`plan-265-dev` `a5451f46`）· outcome: pass · 已沉淀 `SD-01`（`docs/specs/runtime/linux-a2r-app-package.md` §4）与 `SD-02`（`docs/specs/runtime/linux-entry-and-packaging-decision.md` §12）。

### 实测摘要

- **X1/X2 输入**：`toolchain_fingerprint=a605934d470ff7bd857a610c0b740f395f6de2e5f99a6e43b0cab7587f53c6c8`；OpenSSL 3.6.5 同 derivation `sdk_manifest_sha256=2a03c101eacbe0e33311b266f5bb737d3fbf628a39463ceafec2da294324f269`。
- **`original/counter`**：`source_sha256=c1f155e256dc26a52322994d558421a71bf7d73378aaad137aeaf8d7b1780470`、`a2r_lib_rs_sha256=3d8dd2bca09dedd1e45eb642a33d738a945d25c989d2959a8dc4c6fe8e01b678`、`elf_sha256=47fc1e6e81f6793eb7a2fceedd60111bc8762a84d44343fe7b859df8bc62aa82`、`manifest_sha256=dbe58c829ff3f391ae3ed30d7f8616339cf7b84d0c97e2f03c1d832bbdfd4005`。
- **`inc2/counter`**（仅改 `src/front/app.at:48` `.Inc -> { .count += 1 }` → `+= 2`，`a2r_biz/src/lib.rs:1176` `a2x_add(..., 1)?` → `2?`）：`source_sha256=fd92f4b56118b27f4af2d785819814b2aa980217a4dc684523a95874baa4787d`、`a2r_lib_rs_sha256=2cc76974d6043e997ee7e45663bf267c8972127fb5b4e7c0c0e8238aaefd79ff`、`elf_sha256=a2178e063317da27eb68b72bdbfb044b1c0b6f1ec133b943addc11fe60f03467`、`manifest_sha256=c6bb7c854a55c3853b10b4502d01faf7f1ae3029c5780e7390feae4a548ce395`。
- **锁审计**：`workspace_lock_sha256=af65e4d8...` → `final_lock_sha256=e1a9e89b...`，`added_packages=['a2r_biz', 'autonix-counter']`（零既有依赖变动）。
- **ELF**：两者均为 `ELF64 LE DYN (PIE) X86-64`、`interp=/lib64/ld-linux-x86-64.so.2`、`NEEDED=[libssl.so.3, libcrypto.so.3, libm.so.6, libc.so.6, ld-linux-x86-64.so.2]`、`max_glibc=2.39`。
- **冻结复验（`master` `c7dcdbf4`）**：`test_build_aunix_a2r_package.py` 9/9（`0.051s`）、`plan251_a2r_linux_package` 3/3（`0.18s`）、`plan271_spark_a2r_package` 4/4（`0.16s`）、`NO_X11_DL=true`、`NO_LINUX_X11_FEATURE=true`。
- **已知边界（未伪造通过）**：① Aunix 系统路径无 `ui-desktop` 与 `auto-rqhost`（`rq` 由同期 X1+X2 `auto-ui-tool rqhost` `1f903e84...` 承担）；② `cosmic-screenshot --interactive=false` 无头 portal 超时（`rc=124`），未采集窗口截图；③ 同提交 Windows 参考包在 Linux Spark 宿主边界外，未重跑双端对照。

## 10. 待澄清事项

若缺能运行的受检发射器、同源 Windows 对照或 Aunix 桌面会话，分别交语言、原制备与 OS 负责人。Windows 发射的 Rust 可以辅助定位目标链接问题，受检 Spark 发射和实机验收继续待办。
