---
plan_id: PLAN-271
status: archived
feature_name: M3.5 S2c · Spark A2R 原生整包与 ARM64 开发启动入口
author: [Codex]
created_at: 2026-12-18
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-tools, auto-ui-runtime]
current_step: 7
total_steps: 7
---

# [PLAN-271] M3.5 S2c · Spark A2R 原生整包与 ARM64 开发启动入口

## 0. 变更摘要

**主开发机为 DGX Spark（Linux AArch64）。** 在 Spark 本机从受检 Counter 生成 Rust、编译 AArch64 ELF、装配只读开发包并通过显式入口验证后启动。保留 Aunix x86-64 安装端的拒绝边界。与 UI-265 的交叉包共用源码、封装和原有验证逻辑。

## 1. 目标

同一个 Counter 可按明确的开发目标制备，在没有现场编译的条件下打开独立窗口和独立 RQ 窗口。错误目标或来源在创建业务进程前拒绝。原 x86 生产者、验证器和 OS-099 不接收 ARM64 开发包。形成 S2d 的 A2R 两格输入。

## 2. 架构方案

沿 UI-251 的 emit、Cargo 构建、finalize 和 verify 透传开发目标，再由发行入口之外的开发启动命令消费。构建身份、外部预期、包内清单与实际文件逐层绑定。优先复用已出现的等价公开入口。不得把 X3 的 x86 包改名为 ARM 包，也不得只给生成器开启 X11 而漏掉生成工程。

## 3. 技术栈

Rust、auto-ui-tools、受检 A2R、Cargo JSON、AArch64 GNU ELF、X11、RQHost 与包外发布记录。 在 Spark 原生检出实施和调试。Windows 只做适用的 Win64 控制、跨机协调与主检出簿记。Aunix 只验 x86-64 回归。禁止在 Windows 或 WSL 运行 Linux 专项。

## 4. 需求分析与背景调查

依据 [v0.6 路线](../../../auto-lang/docs/roadmap-v0.6.md#v06-m35)、[Design 83](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#ui-native)、[S2c 排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2c)、[UI 开发与交付](../design/autoui/m3-linux-runtime-and-delivery.md#m35-native)和[UI-251 包规则](../specs/runtime/linux-a2r-app-package.md)、[Linux 入口](../specs/runtime/linux-entry-and-packaging-decision.md)、[UI-265](265-m35-spark-counter-cross-package.md)及[OS-099](../../../auto-os/docs/specs/release/linux-app-launch.md)。规划依据包括 Windows 的 auto-lang `72fde995d3`、auto-ui `e9ac403a`，另核 Spark 已推的语言仓 `2f8369116f` 和 UI 仓 `8578ada3`。两端尚未在本轮合并。启动前按[第二批交接](../../../auto-lang/docs/guides/m35-spark-execution.md#batch2)核实际采用提交、特性、锁及前置材料，按内容处理差异。

[a2r_linux_pkg.rs](../../crates/auto-ui-tools/src/a2r_linux_pkg.rs) 在 BuildRecord、包清单与验证中使用 `LINUX_X86_64_ARCH` 和 `LINUX_X86_64_ABI`。[rust_ui.rs](../../crates/auto-ui-tools/src/rust_ui.rs) 的 `ElfX86_64` 核机器号，`HostNative` 的 ELF 分支没有限定具体架构。生成工程按路径依赖 runtime 默认特性。UI-263 的开发特性在执行分支叫 `linux-x11`，须核实际采用版本。AutoOS 的 `host/desktop/src/linux_pkg.rs` 仍限定 x86_64 与 GNU.2.42。

**接手与并行**　先核 1383 原生 A2R 和 ARM64 目标身份，T-01 与 UI-272 并行。开发构建接 UI-263 特性，RQ 真机接 UI-272 的可用宿主。无需 1385 的直接 AC 发射、X1/X2 交叉工具或完整 X3。与 UI-265 先约定共享 API 及先后采用提交，UI-271 持有通用目标表示与开发入口，UI-265 持有 Windows/Spark → Aunix 单包脚本。若 UI-265 先改了共享 Rust 入口先采用其提交，再做兼容扩展。 用户已批准制定计划，分派实施后只在 auto-ui 专树修改本案范围。跨仓只读核验，确需外仓改动时把复现、调用方、修复要求和复验条件交相应负责人。按[写入分工](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#writers)协调。

## 5. 详细设计

### 5.1 两个互斥的包目标

| 项目 | Spark 开发 | Aunix 既有发行 |
|---|---|---|
| 构建选择 | 拟增 `--package-target spark-arm64-dev`，显式选择 | 默认沿用原 CLI 与行为 |
| 目标身份 | `aarch64`、`aarch64-unknown-linux-gnu`，开发配置与实际运行库信息分别绑定 | `x86_64`、`x86_64-unknown-linux-gnu.2.42`，原 manifest 和外部预期保持 |
| 图形与产物 | 生成工程显式使用 UI-263 开发特性，ELF64 小端 AArch64 | 纯 Wayland，ELF64 小端 x86-64 |
| 消费 | 本案新增显式开发启动入口，目标准入和独立凭据必需 | 原 B05 / OS-099 验证通过才可安装启动 |

在既有数据结构上新增显式目标选择或带目标的兼容函数，旧无参调用始终保留 x86 语义。逐一核 `BuildRecord`、`PackageManifest`、`ReleaseIdentity`、阶段输出、桌面入口与缓存。区分开发与发行用途，避免让同一 app_id 互相覆盖。只写登记的开发根，禁止写系统目录。开发包禁止投放到原发行目录或让桌面项误用 x86 安装器。不得用运行环境自动改写包的目标字段。

### 5.2 制备与来源核验

1. 冻结 [002-counter](../../examples/ui/002-counter/src/front/app.at) 与依赖。复用 `collect_canonical_source_manifest`、`compile_checked_project_to_a2r`、`emit_checked_a2r_linux_crate` 和 [原命令](../../crates/auto-ui-tools/src/bin/emit_aunix_a2r_app.rs)。保留 `a2r_biz`、处理器和状态映射、主题与资源。记录源摘要、发射器实际身份、生成工程、锁与 Cargo 最终选择。禁止用手写 Rust 模拟业务。
2. 按开发目标给生成工程的 runtime 依赖显式选择 UI-263 特性，不能污染原 x86 模板。核 `rewrite_workspace_patches` 的真实根路径与依赖。工作区锁复制给新工程后若需补解，限定在本案隔离目录，记录差异，核准来源后以 locked 再编译。保持源码仓锁和他人工作树无改动。按 Cargo 实际 compiler-artifact 锁定唯一的 `autonix-counter`。
3. 先验 ELF64、小端、[EM_AARCH64=183](https://github.com/ARM-software/abi-aa/blob/main/aaelf64/aaelf64.rst)、可运行类型、解释器和动态依赖。对 PIE 核实际可执行身份，不能误收同架构普通共享库。明确开发目标的检查路径，不使用 `HostNative` 宽松分支。核源码、入口、相对路径、资源、服务、render_modes 和发布凭据。以独立预期对照已验证内容，不在接收时由可变目录反推可信摘要。
4. 继续用 `stage_package_dir`、`verify_package_dir`、`promote_package_atomic` 所在路径。原 finalize 会单独写 release 文件，测试包切换后该文件写失败的窗口。开发候选先在独立版本根放齐两件，完整校验后交给启动入口。独立测试根中注入编译、验包、发布或凭据写入失败，核原包与外部记录仍匹配且可启动。X3 若已验证同一通用逻辑，复用并补开发目标差异。

### 5.3 开发启动与拒绝

优先采用现有已验证的 ARM64 开发启动接口。若没有，拟在 UI 自有工具 `emit-aunix-a2r-app` 增 `launch-dev` 子命令，使用 §6 形态。仅接受显式开发目标、包根、独立受信 release 和已声明渲染模式。先核宿主 CPU 与 OS、开发身份、凭据和真实文件，再以普通用户启动核定入口。不能执行清单里的 shell 字符串。保留默认发行 verify 入口原行为，开发启动不接受缺失的 release。若后续需要接入 AutoMan 或 AutoOS，移交其负责人按同一合同接线，不修改系统安装白名单。

- 使用只读开发包、隔离数据根和有效的用户图形会话。运行时不提供 Cargo、rustc 或交叉编译器，核进程链和包内文件前后摘要。独立窗和 RQ 各验 0→1→2、重开 0，记录是包内受检 A2R 业务响应 ArrowUp 和 +。复用 UI-272 的独立宿主，核真实 RQ 呈现和断连退出。当前生成模板调用 `ensure_rqhost_ready`，先核 Linux 实际行为，避免缺宿主时递归启动应用或回退独立窗。
- 负控分别覆盖交换包、只换 ELF、改架构与 ABI、缺凭据、入口越界、错误渲染模式和自洽的错架构测试副本。至少一例保持测试摘要一致后仍因机器类型拒绝。记录业务 spawn 计数为零并重跑良品。使用测试副本，不修改正式凭据。普通文件探针只验拒绝，成功正控必须为真实可运行 ARM64 ELF。

**下游交接**　交 S2d、S2e 受检构建、只读启动、错误拒绝和服务边界。交 UI-265/266 默认 x86 路径兼容证明、目标 API 和错件样本生成方式。 采用后同步[本案排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2c)的实际版本、状态与归档入口，语言仓链接由该仓负责人维护。

### 规范增量

以下为拟沉淀内容，review 按实际交付核定前置元数据。没有合同变化时在 §9 写原因。保留原平台已有约束。

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/linux-a2r-app-package.md` | 增加显式 ARM64 开发包与原 x86 包隔离的目标合同 | 绑定生成工程到实际可执行物 | AC-01、AC-02 |
| SD-02 | modify | `docs/specs/runtime/linux-entry-and-packaging-decision.md` | 增加开发入口、独立验证和错误恢复边界 | 保持 OS-099 原发行限制 | AC-02、AC-03 |

## 6. 测试设计

**本案全部待执行。** 现有前置结果只证明已签范围。work 核同源正反控，review 独立抽查，merge 在冻结提交验证受影响并集。按机器和路径分别列发现、执行、忽略、未执行、首败、重放与耗时，不用进程退出码代替业务结果。

| ID | 输入和路径 | 可独立判断的结果 | 验收 |
|---|---|---|---|
| V-01 | 同一源显式选 ARM 开发和原 x86 默认 | 源与处理器可追，特性、缓存、包身份和输出根隔离 | AC-01 |
| V-02 | 真实 ARM 原生生成与编译，另给旧缓存或同架构库 | 唯一 AArch64 可执行文件与依赖正确，错件不能发布 | AC-01 |
| V-03 | 只读开发包独立窗、RQ 真宿主 | 两个模式均响应键鼠并重开，失联按约退出，无现场编译或包内写入 | AC-02 |
| V-04 | 交换目标、篡改入口、凭据、模式和自洽错架构 | 启动前按预期原因拒绝，业务进程为零，恢复正控通过 | AC-02 |
| V-05 | 验包、发布、外部凭据故障 | 原良品身份未变，旧包可重开，重试只接收完整新一代 | AC-03 |
| V-06 | 原 UI-251 测试和 x86 默认入口，独立核 OS-099 限制 | 原正负控及 Aunix 适用路径保留，ARM 包不得混进 x86 发布 | AC-03 |

### 操作顺序

在 auto-ui 本案专树根、原生 Spark Bash 中按[指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md)设 `PLAN_NO=271`、登记的 `M35_SCOPE` 与全新 `RUN_ID`，初始化 `P` 和 `run_m35`。先读 §4 核条件。下列标为拟增的入口仅在相应任务实现后使用。入口名字有变时同步实际命令。一次运行一份输出。

```bash
run_m35 rev git rev-parse HEAD
run_m35 old cargo test --locked -p auto-ui-tools --test plan251_a2r_linux_package -- --nocapture
run_m35 maker cargo build --locked -p auto-ui-tools --features linux-x11 --bin emit-aunix-a2r-app --target-dir "$P/host"
maker="$P/host/debug/emit-aunix-a2r-app"
run_m35 host readelf -hW "$maker"
```

先确认 UI-263 的特性名，再运行相关命令。T-02～04 拟新增以下参数和 `plan271_spark_a2r_package` 测试，按当前 Cargo 测试注册方式接入。采用锁不匹配时先按 §5.2 留痕处理。下例在全新独占目录使用候选，`ELF` 由本轮 Cargo JSON 对应的产物核定。

```bash
dev=(--package-target spark-arm64-dev)
run_m35 emit "$maker" emit "${dev[@]}" --project examples/ui/002-counter --app-id counter --workspace "$PWD" --out-crate "$P/gen"
run_m35 graph cargo tree --manifest-path "$P/gen/Cargo.toml" --locked -e normal,build,features
run_m35 build cargo build --manifest-path "$P/gen/Cargo.toml" --locked --release --target aarch64-unknown-linux-gnu --target-dir "$P/target" --bin autonix-counter --message-format=json
ELF=$(python3 -B - "$P/build.out" "$P/target" <<'PY'
import json, pathlib, sys
root = pathlib.Path(sys.argv[2]).resolve()
rows = [json.loads(line) for line in pathlib.Path(sys.argv[1]).read_text().splitlines() if line.strip()]
bins = [pathlib.Path(row["executable"]).resolve() for row in rows
        if row.get("reason") == "compiler-artifact" and row.get("executable")
        and row["target"]["name"] == "autonix-counter" and "bin" in row["target"]["kind"]]
if len(bins) != 1 or not bins[0].is_file() or not bins[0].is_relative_to(root / "aarch64-unknown-linux-gnu"):
    raise SystemExit("expected a unique ARM64 target bin")
print(bins[0])
PY
)
run_m35 elf readelf -hW -lW -dW --version-info "$ELF"
pkg="$P/candidate/counter"
rel="$P/candidate/counter.release.json"
mkdir "$P/candidate"
run_m35 finalize "$maker" finalize "${dev[@]}" --app-id counter --elf "$ELF" --build-record "$P/gen/build-record.json" --staging "$P/staging" --target-dir "$pkg" --release-out "$rel"
run_m35 verify "$maker" verify "${dev[@]}" --pkg "$pkg" --release "$rel"
run_m35 tests cargo test --locked -p auto-ui-tools --features linux-x11 --test plan271_spark_a2r_package -- --nocapture
```

在独立验收区按可信记录核对并分开保管只读包和凭据，再将 `pkg` 和 `rel` 指向实际路径。使用已核工具绝对路径和不含编译器的运行环境。下面两次需分别操作、关窗，第二次先按 UI-272 准备同一端点的独立宿主。

```bash
run_m35 local_window "$maker" launch-dev "${dev[@]}" --pkg "$pkg" --release "$rel" --render-mode independent
run_m35 rq_window "$maker" launch-dev "${dev[@]}" --pkg "$pkg" --release "$rel" --render-mode rq
```

原 x86 构建按 UI-251/UI-265 对照，系统侧按 B05 实际验包；未改动且身份一致的结果可复用。对真实受影响的原包消费须补 x86 复验。

依 UI 仓按改动核完整受影响入口与适用 Windows 控制。真实桌面安排独占会话，不改登录与锁屏状态，不触碰其他实例。 与 1380 性能计量及其他大编译错峰，不把完整压力套件加入每案。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | V-01、V-02 来源、发射、原生构建和 ARM 开发身份可重建，默认 x86 不变。 |
| AC-02 | work | V-03、V-04 两种窗口真机通过，错件拒绝且零启动。 |
| AC-03 | work | V-05、V-06 发布失败保旧，原 Aunix 合同和回归有据可核。 |
| AC-04 | review | 独立检查真实生成物、宿主与目标特性、错误机器类型、凭据原始来源和一次发布故障。 |
| AC-05 | merge | 冻结后证据、重建方法与两条路径兼容结论交 S2d 和 X3，未代签系统安装。 |

## 8. 执行步骤

一案一树，预定 `plan-271-dev`。在 Spark 使用已关联的本案分组专树，沿用实际同级依赖和原生路径。Windows 分组映射为 `D:/autostack/.wt/ui-271/auto-ui`，不另建并写的第二份实现。主检出维护计划。登记 `D:/autostack/plan-artifacts/plan-271/` 和 Spark 本案材料目录，分仓、机器与轮次留存。禁止在树内建立链接。任务系统沿用下列 ID。

- [x] T-01 · work · 对照 UI-251、263、265 和 1383，登记目标矩阵与共享脚本写入顺序。先跑原测试，准备 V-01、V-06。
- [x] T-02 · work · 接 T-01、开发特性。透传目标、生成真实应用并检查 Cargo 最终产物，完成 V-01、V-02、AC-01。
- [x] T-03 · work · 接 T-02。实现验包和开发启动入口，注册测试，先核 V-04 的零启动与正确包身份。
- [x] T-04 · work · 接 T-03、UI-272 宿主。完成 V-03、V-04 实际窗口、重开和错误恢复，核 AC-02。
- [x] T-05 · work · 接 T-04。复验发布切换、独立凭据和 x86 兼容，完成 V-05、V-06、AC-03。
- [x] T-06 · review · 接 T-01～T-05。独立核对 AC-01～AC-04、实际入口与消费者、负控、未验项、警告和 SD-01、SD-02，失败退回相应工作项，补 §9 记录。
- [x] T-07 · merge · 接 T-06，按 AC-05 在冻结版本核验证并集、主线身份与交接，沉淀规范，更新链接、归档并核两端材料和工作树守卫。按本仓批量台账查覆盖和到期条件。

## 9. 复审记录

2026-12-18 · stage: new · PLAN-271 r1 · outcome: pass · next: work（先核原包与实际发射器，和 UI-265 锁定共享边界）。用户批准 M3.5 第二批四案。规划依据见 §4 及 Design 83 r4。本轮只核文档、入口与依赖，没有执行产品测试或签收前置以外的结果。后续按 T/V/AC 记录采用提交、原始命令、退出、关键观测、未验和下一步。

2026-12-19 · stage: executing (T-01～T-03、T-05 **PASS**；T-04 阻塞于 Spark 会话 `9776` `LockedHint=yes`) · branch: `plan-271-dev` @ `ec0c5fbb4aef7361450a018ed6c2d9707ce43f08` · worktree: `/home/zpm/github/.wt/ui-271/auto-ui` · scope: `/home/zpm/github/plan-artifacts/plan-271/271-r01/`：
- **实现改动（5 文件，`1015` 新增 / `42` 删除，0 symlink）**：
  1. `crates/auto-ui-tools/src/rust_ui.rs`：新增 `PublishableImageFormat::ElfAarch64`，校验 ELF64 小端、`EM_AARCH64=0x00b7`、`e_entry != 0`、`PT_LOAD` 及 `ET_DYN` 必含 `PT_INTERP`（拒绝 `.so` 共享库）；保留原 `ElfX86_64` 与 `HostNative` 不变。
  2. `crates/auto-ui-tools/src/a2r_linux_pkg.rs`：新增 `PackageTarget`（`AunixX86_64` / `SparkArm64Dev`）及 `*_for_target` 系列入口（原无目标参数入口保持 x86 语义）；`SparkArm64Dev` 生成工程显式启用 `features = ["linux-x11"]`，`AunixX86_64` 保持纯 Wayland；在生成 `src/main.rs` 的 `RenderBase::Rq` 为 `ensure_rqhost_ready()` 加 `#[cfg(not(target_os = "linux"))]` 防止 Linux 下递归孵化；新增 `finalize_package_atomic_for_target`（含临时文件写 `release_out` 与 `verify|promote|release` 三阶段故障回滚）。
  3. `crates/auto-ui-tools/src/bin/emit_aunix_a2r_app.rs`：`emit`/`finalize`/`verify` 新增可选 `--package-target`（默认 `aunix-x86_64`），`finalize` 改走 `finalize_package_atomic_for_target`；新增 `launch-dev` 子命令（强校验 `spark-arm64-dev` + `linux/aarch64` 宿主 + 必选 `--release` + 模式白名单 + 零 shell 直启 + `--dry-run` + `--trace-script`）。
  4. `crates/auto-ui-tools/Cargo.toml` & `tests/plan271_spark_a2r_package.rs`：新增 4 项集成测试（目标隔离、PIE/`PT_INTERP` 与 `.so`/x86 拒绝、跨目标与自洽错架构零启动拒绝、三阶段原子回滚）。
- **已通过验证**：
  - 基线与新增测试：`plan251_a2r_linux_package` **3/3 PASS**（`0.16s`）；`plan271_spark_a2r_package` **4/4 PASS**（`0.16s`）。
  - `V-06` 默认发行图：`cargo tree --locked --target x86_64-unknown-linux-gnu -p auto-ui-tools --no-default-features -e normal,build,features` 显示后端 X11 **0 命中**。
  - 宿主工具：`emit-aunix-a2r-app` 与 `auto-ui-tool`（均 `--features linux-x11`）编出 `ELF64 AArch64`。
  - 真实 ARM64 `autonix-counter`（`002-counter`，隔离目录离线重锁 `$P/gen/Cargo.lock` 新增 `a2r_biz`/`autonix-counter`，仓内 `Cargo.lock` 未动，再 `--locked --release --target aarch64-unknown-linux-gnu` 构建）：`63475424B`，`ELF64 LE PIE AArch64`，`interp=/lib/ld-linux-aarch64.so.1`，`NEEDED=[libssl.so.3, libcrypto.so.3, libgcc_s.so.1, libm.so.6, libc.so.6, ld-linux-aarch64.so.1]`；`source_sha256=c1f155e2...`、`a2r_lib_rs_sha256=3d8dd2bc...`、`elf_sha256=efcb3646...`、`manifest_sha256=380ea95a...`。
  - 验包隔离：`verify --package-target spark-arm64-dev` PASS；默认无参 `verify`（`aunix-x86_64`）具名拒绝（`unsupported arch aarch64`）。
  - 只读运行（`chmod -R a-w`，`env -i PATH=/usr/bin:/bin`）：`launch-dev --dry-run` PASS（`spawned: false`）；`--trace-script "key:ArrowUp,button:+"` 实跑 `a2r.init.v1`（`Counter: 0`）→ `a2r.call.2.v1`（`Inc`, `Counter: 1`）→ `a2r.call.10.v1`（`__age_view_lambda_2`, `Counter: 2`）；无宿主 `--render-mode rq` 返回 `rc=1`（`connect m35-271-absent: No such file or directory (os error 2)`，零递归/零本地回退）；包内全部 SHA-256 不变。
  - `T-05` CLI 原子回滚（`rollback-check/` 真实 63MB 包）：`--inject-fail verify|promote|release` 均 `rc=1` 且 `package-manifest.json`（`380ea95a...`）、`bin/autonix-counter`（`efcb3646...`）、`counter.release.json`（`cd6a4780...`）逐字节保留，`verify` 仍通过。
  - `OS-099` 核查：本机磁盘未检出 `auto-os/host/desktop/src/linux_pkg.rs`（本案未改动任何 `auto-os` 文件）。
- **外部阻断项（保持 `executing`，T-04 未勾选）**：
  - Spark X11 `session 9776`（`DISPLAY=:1`）当前为 **`LockedHint=yes`**，按红线不改登录/锁屏状态、不注入 `XTest`。已就绪并经 `py_compile` 校验 `/home/zpm/github/plan-artifacts/plan-271/271-r01/verify_271_live.py`，待人工解锁 `session 9776` 后直接实跑 `independent` 与 `rq`（`auto-ui-tool rqhost --pipe m35-271-r01`）真窗验收并完成 `T-06`/`T-07`。

2026-12-19 · stage: T-04 live Spark X11 & review/merge (T-04 / T-06 / T-07 **PASS**, archived) · merged SHA: `bb2be5ac0fc27443554e18685490fa9ca4609c31` (`--no-ff` from `plan-271-dev@ec0c5fbb4aef7361450a018ed6c2d9707ce43f08`):
- **T-04 解锁实机真窗验收（`session 9776`, `Type=x11`, `Active=yes`, `LockedHint=no`, `DISPLAY=:1`, 只读包 `chmod -R a-w`, `PATH=/usr/bin:/bin`, `ctypes libX11+libXtst`, 全部 8 张 PNG 经 `read_file` 目视核验）**：
  - `independent` 模式（`wid=0x6200002`, `960x1360`, `+`=`(354, 144)`）：`indep_0.png` `Counter: 0` → `ArrowUp` → `indep_up_1.png` `Counter: 1` → 点击 `+` → `indep_plus_2.png` `Counter: 2` → 关窗 `rc=0`；重开 `indep_reopen_0.png` `Counter: 0` → 关窗 `rc=0`。
  - `rq` 模式（独立 `auto-ui-tool rqhost --pipe m35-271-r01`，`480x320` 逻辑 / `960x640` 物理，窗口归属 `rqhost` PID）：
    - Gen 1（`wid=0x6200002`, `+`=`(354, 140)`）：`rq_0.png` `Counter: 0` → `ArrowUp` → `rq_up_1.png` `Counter: 1`（`[rqhost] revision 计数器 1`）→ 点击 `+` → `rq_plus_2.png` `Counter: 2`（`[rqhost] cursor counter -> kind 1`, `[rqhost] revision 计数器 2`）；`SIGTERM` 杀宿主后客户端 `0.008s` 内 `HostLost` `revision=2` / `rc=0` 退出。
    - Gen 2（`wid=0x6400002`）：`rq_reopen_0.png` `Counter: 0` → `WM_DELETE_WINDOW` 末窗关闭，客户端与宿主均 `rc=0` 退出。
  - 包目录只读 SHA-256 前后完全一致（`readonly_sha_unchanged: true`），`pgrep` 确认零残留进程。
- **T-06 独立复审（AC-01～AC-04）**：
  - `git diff --stat $(git merge-base master plan-271-dev)..plan-271-dev` 仅含 5 个 `UI-271` 文件（`1015` 新增 / `42` 删除）；`.wt/ui-271` 0 symlink，4 个兄弟仓 worktree 均 clean。
- **T-07 冻结验证、规范沉淀与清理（AC-05）**：
  - 合入后 `auto-ui` `master@bb2be5ac` 复跑：`plan251_a2r_linux_package` **3/3 PASS**（`0.17s`）、`plan271_spark_a2r_package` **4/4 PASS**（`0.18s`）、`tools-nodefault` `x86_64` `cargo tree` **0 X11 命中**（`38.40s`）。
  - 规范沉淀：`SD-01` → [linux-a2r-app-package.md](../../specs/runtime/linux-a2r-app-package.md)；`SD-02` → [linux-entry-and-packaging-decision.md](../../specs/runtime/linux-entry-and-packaging-decision.md)。
  - 清理记录：已移除 `/home/zpm/github/.wt/ui-271/`（主工作树 + 4 个 clean detached 兄弟仓，0 symlink）、删除分支 `plan-271-dev`、清理 Spark `/home/zpm/github/plan-artifacts/plan-271/`（`chmod -R u+w` 后删除）。

## 10. 待澄清事项

若 OS 或 AutoMan 已提供独立开发启动器，先核其实际校验能力后复用，不增加平行命令。缺 RQHost 时先交独立窗和校验结果，RQ 等 UI-272。正式 x86 包身份变化须交 OS 与发行负责人决定，本案不扩大其可接受目标。
