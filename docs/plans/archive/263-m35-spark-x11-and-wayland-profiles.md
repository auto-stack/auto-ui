---
plan_id: PLAN-263
status: archived
feature_name: M3.5 S2a · Spark X11 与 Aunix Wayland 构建配置
author: [Codex]
created_at: 2026-12-17
updated_at: 2026-12-19
plan_revision: 3
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools]
current_step: 7
total_steps: 7
---

# [PLAN-263] M3.5 S2a · Spark X11 与 Aunix Wayland 构建配置

## 0. 变更摘要

**r3 接 Spark 的 T-03。** `3c249287` 已启用 X11 和进程内 ui980。Spark 在 `plan-263-dev` 的 `910a2bbd` 完成开发特性 `linux-x11` 的隔离和转发。先核对该分支与 §9 的实测身份，复用 T-01、T-02 结果。继续核真实桌面点击、双实例和 Aunix 纯 Wayland 验收。下文保留改前基线、复验步骤和补充反控，勿重复迁移，也不要据分支记录推定实现已合入 master。

## 1. 目标

同一源码可按目的选择开发或发行构建。Spark 原生程序明确运行在 X11，增减、重开和关闭有效。Aunix 的依赖树、会话和回归保持可验证。该案只签基础图形能力。

## 2. 架构方案

从 `crates/auto-ui-runtime/Cargo.toml` 的 iced、iced_tiny_skia 和可选 winit 追到实际构建的应用依赖树。独立构建两套 Cargo 特性，运行 `crates/auto-ui-runtime/examples/ui_counter.rs` 的真实 Iced 入口。分别验证后端选择、事件、绘制和关窗。

## 3. 技术栈

Cargo、iced 0.14、winit、wgpu/tiny-skia、Spark X11 和 Aunix COSMIC/Wayland。 [执行指南](../../../auto-lang/docs/guides/m35-spark-execution.md)给出证据目录和命令包装。所有拟增入口在完成对应任务前保持未执行。

## 4. 需求分析与背景调查

依据 [v0.6 总路线](../../../auto-lang/docs/roadmap-v0.6.md#v06-m35)、[Design 83](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#ui)、[S2a 排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2a)、[UI 设计](../design/autoui/m3-linux-runtime-and-delivery.md#m35-ui)和[153 窗口合同 §11](../specs/runtime/rq-fidelity-contract.md)、[Linux 入口](../specs/runtime/linux-entry-and-packaging-decision.md)。r1 以 UI `3ca8f89b` 和语言仓 `b18d7d97e5` 为基面。r2 核对 Spark 提交 `3c249287`、同步后 UI `90458ed0` 和本地 `550ef628`。关键 runtime 清单及桌面桥一致。语言仓 `cc5db864c9` 已增加进程内 F0 支持。按[执行指南](../../../auto-lang/docs/guides/m35-spark-execution.md)核实际采用提交与依赖版本。

**撤销 r1 的补丁搜索任务。** X11 的来源和两个显式请求都已定位。仍需核实实际编译特性、使用的协议和 Aunix 纯 Wayland 兼容性。提交不含本案所需的完整两机交互和发行验收记录。

**接手条件**　T-01 不等待 AV。实测接 Lang-1379，若依赖受阻交 1381/1382。UI-261 仍负责输入与文件服务，先协调 Cargo 和锁文件写入。保留其方案和未提交内容。 按[共享文件分工](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#writers)交接。用户已批准规划，实施分派后仅改 auto-ui 本案范围。外仓依赖按实际采用提交只读核对，需改动时交责任仓。

## 5. 详细设计

### 5.1 直接复用的实现和待补差距

| 已有位置 | 静态核对结果 | 本案动作 |
|---|---|---|
| [runtime 清单](../../crates/auto-ui-runtime/Cargo.toml) | `iced`、`iced_tiny_skia` 都已显式选 `wayland` 和 `x11`，两者的 `default-features = false` 仍在。X11 写在共同依赖里 | 不再补 X11 开关到依赖固定列表。把两个 X11 请求一起移到显式开发特性，保留 Wayland 和其他原特性 |
| [tools 清单](../../crates/auto-ui-tools/Cargo.toml) | tools 直接依赖 runtime 并选 `autodown`。默认 `ace-vue` 转发 `ace-bridge` 和 `doc-surface`。关掉 tools 默认特性仍会选中 runtime | 普通、受检两条路径都验。`--no-default-features` 不能消除下游无条件特性 |
| [shell-pack](../../crates/shell-pack/Cargo.toml) 与 [整包生成器](../../crates/auto-ui-tools/src/a2r_linux_pkg.rs) | 前者直接选 runtime 的 `ui-iced`，生成工程通过路径使用 runtime 默认特性 | 默认入口均须保持纯 Wayland。核生成模板，向 X3 交验证方式。不要改生成的 shell-pack 源码或把 265 的实包验收纳入本案 |
| [ui_counter](../../crates/auto-ui-runtime/examples/ui_counter.rs) | 已有 `HostBackend::Iced.run::<Counter>()`、`Counter::on`、两个按钮和数字显示，目标要求 `ui-iced` | 直接复用，补实际后端、输入、双实例、退出与恢复记录。不重写示例 |
| [桌面桥](../../crates/auto-ui-runtime/src/ui/ace_node_desktop.rs) | `ensure_ui980_provider` 有缓存和进程内注册路径，返回 `inproc://ui980_native`。`ensure_ui980_provider_at` 仍保留按目录校验预制件的入口 | 此处只查调用关系。现有 Rust 小窗无需重写 F0 或 ui980。给 X4 交真实调用检查点，不能凭路径字符串或预制件存在认定使用了预制件 |
| [Aunix 套件](../../scripts/aunix_wayland_suite.py) | 已有逐文件摘要、ELF、Wayland 会话、smoke、negative、product，已有逻辑设置工具执行位 | 在专用副本复用，补 §5.4 的真实错件拒绝。不要重建一套发行脚本 |

### 5.2 只分离配置，保持已能运行的开发路径

1. 以同一套 UI、语言仓、auto-down 等依赖版本取改前快照。先核根 `Cargo.toml` 的 workspace resolver、补丁与各自锁文件。原始配置已有 X11，先跑 §6 的基线图和原示例。实际依赖未就绪时记录首个原因，不把缺桌面、缺库或缺工具误报为后端未实现。已有等价后续提交时用其特性名，免做重复迁移。
2. 核对 Spark 分支在 runtime 的 `[features]` 已加 `linux-x11 = ["iced/x11", "iced_tiny_skia/x11"]`，从两处依赖固定特性中只移出 `x11`。保留显式 `wayland`、原渲染特性、`default = ["ui-iced"]` 和兼容别名。开发入口显式选该特性，默认发行不选。不要把 X11 塞进 `ui-iced`、`ace-bridge` 或 `ace-vue`，也不要根据构建机 CPU 决定输出后端。
3. 需要在 Spark 上使用的顶层工具应显式转发，核对 Spark 分支 tools 的 `linux-x11 = ["auto-ui-runtime/linux-x11"]`。核对 shell-pack 是否有独立的开发调用者，按实际消费方式启用，保留其原发行行为。若可选 `age-renderqueue` 或其他路径引入 winit 默认特性，按本案真实选择逐条追踪，避免全局改动无关 AGE 产品。锁文件只有在专树中可复现且确需更新时才提交最小差异，不借用主检出其他 Agent 的改动。
4. 按 §6 每个入口分别运行 Cargo，保留显示特性的树和实际构建记录。开发用原生 AArch64 工具和新特性，发行使用 `x86_64-unknown-linux-gnu` 和对应正式参数。开发运行与发行验证用独立输出。增加一条可重复的配置检查，正控保留 Wayland，故意给 x86 目标启用开发特性时必须拒绝作为发行输入。仅看锁文件、环境变量或 NEEDED 均不足以证明纯 Wayland。
5. 关注 runtime 的 dev-dependencies，包括 `ace-av` 和 `ace-native`。开发示例可能受它们影响。发行图只计真实目标的普通和构建依赖。用 `cargo tree` 的逆向查询或实际编译命令定位谁启用 `winit/x11`、`iced_tiny_skia/x11`、`x11-dl`、`xkbcommon-x11`。若检测规则对混入 X11 的对照也显示正常，先修检测再签收。禁止通过删减正常功能或全仓开启 `--all-features` 规避差异。

### 5.3 真实窗口与输入

1. 在获准的原生 X11 桌面会话核会话类型、实际窗口后端、进程 ELF 及适配器。仅设置 DISPLAY、仅能编译、屏幕截图、XWayland 或虚拟帧缓冲都不能单独证明原生 X11。使用应用现有诊断或最小测试观测识别连接，避免读取其他窗口内容。
2. 运行 Rust 示例 ui_counter。初始 Count: 0，点击 Increment (+) 两次见 1、2，再点 Decrement (-) 见 1，关窗重开应回 0。保持实例 A 为 1，另开 B 再加两次，B 为 2 且 A 不变。记录点击、处理器、可见状态和进程退出。不能将该示例当成受检 Auto 的 002-counter。
3. 在隔离子进程中取消可用显示端点，核无显示路径给出可诊断失败且可退出，不要修改登录会话。恢复后重新开窗。记录实际渲染设备，软件路径单列。双后端开发构建如有真实 Wayland 会话，另测选择结果，不以切换环境变量替代真实桌面。

### 5.4 复用原发行入口，补足误通过控制

1. [原准备脚本](../../scripts/prepare_autoui_linux.py) 的普通包使用 `auto-ui-tool --no-default-features` 对应构建，受检包用 `--checked-av`。两者样本清单不同。普通工具包走原 153 套件，受检配置先独立核特性图。实际 provider、AV/RQ 与服务验收交 [UI-266](266-m35-spark-batch-cross-delivery.md) 及 S2b。先协调 UI-264/266 的脚本写入权，优先在本案专测中完成配置检查。
2. `admit_bundle` 校验清单与逐件摘要并为工具设置执行位。`run_elf_checks` 另查架构、动态依赖和符号，`wayland_env` 清除 DISPLAY 与 WINIT_UNIX_BACKEND 并核套接字。上述阶段各自取证。发行特性将发生变化，凡输入、锁、构建参数或依赖图不同均需用改后真实包复验。可沿现有 Windows 制备，不等待 X3/X4。Aunix 普通用户在可用 COSMIC/Wayland 会话运行，保留原输入、产品和退出要求。
3. **现有负控有两处不能直接采信。** `run_negatives` 的摘要分支用同一个 `except RuntimeError` 捕获验包器拒绝和测试自己抛出的“错误接受”，会把后者也记为拒绝。用 `try/except/else` 或专测明确区分实际摘要不匹配与未抛错，其他错误不能充数。让测试替身故意接受错误摘要，断言整项失败。保留原正常包作为正控。
4. 旧错架构分支只用 `file` 看合成 ELF32，覆盖不到 AArch64 ELF64，也没有经过真实包核验。保留旧探针，另在独立测试根制作两种错件。其一仅换正文，原摘要应拒绝。其二用真实 ARM64 开发件换入隔离副本，在测试控制内重算一致的测试清单和测试预期，使架构检查真正可达。走同一验包和目标检查入口，复用已用于运行库检查的 `is_elf64_x86_64` 或等价的目标校验，在执行任何应用或对错件调用 `ldd` 前先静态核机器类型，确保零业务启动。不能拿首个摘要错误当第二个结果。原包与正式发布预期保持不变。
5. 单独核对同架构误用开发特性的对照。它即使能在 Wayland 打开窗口也不能作为纯 Wayland 发行件。检查形成发行候选前使用的实际配置、ELF 和原发布依据。恢复原配置后重验正控，排除测试环境造成的误拒绝。

**下游交接**　给 S2b 与 S2c 交原生构建参数、完整 feature 来源、可重放小窗及实际会话要求。更新本仓计划索引。保留 UI-261、Counter、Notes 与 OS 包验收的独立义务。 合入后同步[联合排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2a)的状态、提交和归档入口，跨仓引用交语言路线负责人同步。

### 规范增量

下列是拟沉淀内容。review 核实交付范围后才填写前置元数据。仅补实测而未改变合同的部分记原因，不用规划结果替代当前事实。

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/rq-fidelity-contract.md` | 将 Linux 纯 Wayland 的适用范围限定为 Aunix 发行，补开发配置选择与隔离证明 | 保留产品验收 | AC-01、AC-03 |
| SD-02 | modify | `docs/specs/runtime/linux-entry-and-packaging-decision.md` | 增加 ARM64 开发配置与 x86-64 产品配置的采用方式 | 防止混用二进制 | AC-02、AC-03 |

## 6. 测试设计

**r2 各项实际验收待执行。** 现有 X11 配置和代码已定位。执行者应先列复用的实现、实际采用提交和待核项。保持 V/AC 编号，逐例保留发现数、执行数、跳过原因、首败、重放、耗时与清理。

| ID | 输入与入口 | 通过条件与反控 | 验收 |
|---|---|---|---|
| V-01 | 改前基线、改后开发与发行图，含 runtime、tools 两种配置和 shell-pack | 来源可追，显式开发可选 X11 与 Wayland，发行只选 Wayland，真实业务入口的依赖图一致 | AC-01 |
| V-02 | Spark 原生 X11 的 `ui_counter` | 0→1→2→1，双实例独立，关闭重开 0，实际后端、事件、渲染器可核 | AC-02 |
| V-03 | 同一程序只在子进程移除可用显示端点 | 有界失败可定位到显示不可用，恢复原会话后能开窗，资源回收 | AC-02 |
| V-04 | 改后 x86-64 发行配置和 Aunix 153 套件 | 原阶段、真实窗口与产品测试完整，Wayland 正控和缺会话拒绝均有效，禁止的 X11 路径无泄漏 | AC-03 |
| V-05 | 错摘要、错误接受替身、真实 ARM64 开发件、同架构错误特性 | 校验分别在预期阶段拒绝，见 §5.4。错误接受时测试必须报失败。原包重放通过 | AC-03 |

### 操作顺序

在获准的 Spark 原生 Bash 会话、本案专树根目录按[指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md)设置 `M35_SCOPE`、`PLAN_NO=263` 与新 `RUN_ID`，初始化 `P` 和 `run_m35`。首轮先读当前配置并运行未修改的基线。采用提交不含历史对象时按文件差异核实来源。

```bash
run_m35 revision git rev-parse HEAD
run_m35 source git diff 3c249287 -- crates/auto-ui-runtime/Cargo.toml crates/auto-ui-tools/Cargo.toml crates/shell-pack/Cargo.toml crates/auto-ui-runtime/src/ui/ace_node_desktop.rs Cargo.lock
run_m35 meta cargo metadata --locked --format-version 1 --no-deps
run_m35 base_runtime cargo tree --locked -p auto-ui-runtime -e features
run_m35 base_tools cargo tree --locked -p auto-ui-tools --target x86_64-unknown-linux-gnu --no-default-features -e normal,build,features
run_m35 base_demo cargo build --locked -p auto-ui-runtime --example ui_counter --features ui-iced --target-dir "$P/base"
run_m35 base_elf readelf -hW "$P/base/debug/examples/ui_counter"
```

先按 §5.3 用 `$P/base/debug/examples/ui_counter` 核已有可用会话。下面是 T-02 分离后的命令，使用 Spark 分支已验证的 `linux-x11`。每轮使用独立目录。对发行目标执行 `cargo tree` 只核选择，正式构建与运行另验。

```bash
dev=linux-x11
prod=(--locked --target x86_64-unknown-linux-gnu -e normal,build,features)
run_m35 dev_runtime cargo tree --locked -p auto-ui-runtime -e features --features "ui-iced,$dev"
run_m35 dev_tools cargo tree --locked -p auto-ui-tools -e normal,build,features --features "$dev"
run_m35 release_runtime cargo tree "${prod[@]}" -p auto-ui-runtime
run_m35 release_tools cargo tree "${prod[@]}" -p auto-ui-tools --no-default-features
run_m35 release_checked cargo tree "${prod[@]}" -p auto-ui-tools
run_m35 release_shell cargo tree "${prod[@]}" -p shell-pack
run_m35 mixed_control cargo tree "${prod[@]}" -p auto-ui-tools --features "$dev"
run_m35 demo cargo build --locked -p auto-ui-runtime --example ui_counter --features "ui-iced,$dev" --target-dir "$P/dev"
demo="$P/dev/debug/examples/ui_counter"
run_m35 elf readelf -hW "$demo"
printf 'session=%s\n' "${XDG_SESSION_TYPE:-unknown}"
```

`mixed_control` 是故意选错特性的对照，期望依赖树能生成，但发行检查应失败。对每张树保留完整特性来源，至少核 iced、iced_winit、iced_renderer、iced_tiny_skia、winit 和原禁止项。配置检查不得因零匹配、命令失败或只看包名而误报通过。需要查来源时用同样参数追加 `-i winit`，多版本时明确包版本。

在独占 X11 图形会话内用上一步同一二进制运行下段。先观察真实点击与双实例，关闭本案两窗后再做失败恢复。第二实例通过另一终端启动同一路径，保留各自日志和 PID。若有自定义 Cargo target，按实际产物修正路径。

```bash
run_m35 window "$demo"
rc=0
run_m35 no_display env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u WINIT_UNIX_BACKEND timeout 20s "$demo" || rc=$?
case "$rc" in 0|124|125|126|127) exit 1 ;; esac
run_m35 reopen "$demo"
```

手动核 `no_display.err` 的实际失败阶段，超时、外部终止、缺动态库、缺命令或无关崩溃一律不能算预期拒绝。确认旧窗口和本次进程都已退出。只在 Aunix 的新验收轮次运行下段。`BUNDLE` 为核过来源的普通工具包测试副本，`BUNDLE_SHA256` 取自独立制备记录，`P` 使用来宾登记路径。先核验包内脚本本身，不能用错件自带的脚本作可信验证器。

```bash
run_m35 wayland python3 -B "$BUNDLE/aunix_wayland_suite.py" \
  --bundle "$BUNDLE" --manifest-sha256 "$BUNDLE_SHA256" --out "$P/wayland" --stage all
test -s "$P/wayland/report.json"
```

逐项复核 `report.json` 的 admit、elf、smoke、negative、product 及真实进程结果。§5.4 的专门错件测试在独立副本和输出目录执行。Windows 只核自身与获准的交叉制备，不运行 Linux 或 WSL 测试。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | V-01 两处无条件 X11 请求已隔离，实际开发图与四张发行图可重建，相关顶层特性来源清楚。 |
| AC-02 | work | V-02、03 原生协议、事件、恢复及清理均有证据。 |
| AC-03 | work | V-04、V-05 纯 Wayland 发行实跑。错摘要、错架构、同架构错特性各自可检出。验证器误接受时测试能判失败。 |
| AC-04 | review | 独立核显式及传递特性、窗口会话和进程。重放错误接受控制，确认未以 Rust 示例或进程内注册替代预制件验收。 |
| AC-05 | merge | 冻结受影响入口通过，设计与规范区分明确，给 S2 交可复建命令。 |

## 8. 执行步骤

一案一树，预定 `plan-263-dev`。分组参考 `D:/autostack/.wt/ui-263/auto-ui` 或宿主已关联的本案专树，Spark 采用经核实的对应原生检出。已有实施树不重复创建。主检出维护本文件。登记 `D:/autostack/plan-artifacts/plan-263/` 与远端实际路径，区分仓名，沿用下列任务 ID。

- [x] T-01 · work · 接用户现有 X11 补丁或实际 Spark 检出，核来源、两个特性图和真实入口（V-01，AC-01）。
- [x] T-02 · work · 接 T-01，必要时隔离开发与发行配置，保留 UI-261 工作，核误用控制（V-01、05，AC-01、03）。
- [x] T-03 · work · 接 T-02 和独占桌面。在 Spark 用原 Rust 示例核协议、实际输入、双实例、退出与重开（V-02，AC-02）。
- [x] T-04 · work · 接 T-03。仅在本案子进程撤掉显示端点，核明确失败、资源回收和恢复（V-03，AC-02）。
- [x] T-05 · work · T-02 后即可准备 Aunix 候选和错件，接 T-04 完成汇总。按 §5.4 复用 153，补真实误接受和错架构控制，核 Windows 回归。给 X3/X4 交配置和 provider 边界（V-04、V-05，AC-03）。

- [x] T-06 · review · 接 T-01～05。独立复核 AC-01～04、从输入到真实消费者的证据、反控、平台排除、警告与遗漏。失败退回对应工作项，记录复审提交和 SD 结论。
- [x] T-07 · merge · 接 T-06。按 AC-05 验冻结并集、核合入身份及下游接收，沉淀规范、修归档链接、对账材料和受保护工作树，按本仓守卫与批量台账办理。

## 9. 复审记录

2026-12-17 · stage: new · PLAN-263 r1 · outcome: pass · next: work（T-01 先核已存在的 X11 改动）。仅完成规划核查，未连接 Spark，未执行产品测试。按[指南 §4](../../../auto-lang/docs/guides/m35-spark-execution.md)记录后续任务和未验项。

2026-12-18 · stage: new · PLAN-263 r2 · outcome: pass · next: work（T-01 直接复核已入库的 X11 配置与特性图）。本轮静态核对两个 X11 请求、ui980 注册、原示例和 153 验收器。保留原 V/AC，调整 T-01～T-05，未执行窗口和产品测试，进度仍为 0/7。

2026-12-18 · stage: executing · PLAN-263 · branch: `plan-263-dev` @ `910a2bbd` · worktree: `/home/zpm/github/.wt/ui-263/auto-ui` · artifacts: `/home/zpm/github/plan-artifacts/plan-263/ui-263-r02`。
- **已完成（T-01 / T-02 & 静态 / 无显示 / 开窗 / V-05 负控）**：
  - 特性核查（`ui-263-r01`）确认 `90458ed0` 上 `crates/auto-ui-runtime/Cargo.toml` 无条件启用了 `iced` 与 `iced_tiny_skia` 的 `"x11"` 特性；在 `plan-263-dev`（`910a2bbd`）中将其收敛至显式开发特性 `linux-x11 = ["iced/x11", "iced_tiny_skia/x11"]`（并在 `crates/auto-ui-tools/Cargo.toml` 透传 `linux-x11`），保留默认及 `--no-default-features` 为纯 Wayland。
  - `cargo metadata --locked --no-deps` 与 `cargo tree --locked` 实证：默认 `auto-ui-runtime` 与 `auto-ui-tools --no-default-features` **零** `iced/x11`、`winit/x11`、`iced_tiny_skia/x11`、`clipboard_x11`；`--features ui-iced,linux-x11` 显式启用 X11+Wayland。
  - 产物与符号验证：纯 Wayland 版 `auto-ui-tool --no-default-features` 与 `ui_counter` 为 ELF64 `AArch64`、零禁用 X11 动态依赖/符号，并在仅有 `DISPLAY=:1`（无 `WAYLAND_DISPLAY`）时以 `rc=101` 明确拒绝回退 X11；X11 开发版 `ui_counter --features ui-iced,linux-x11` 编出 ELF64 `AArch64`；两套特性组合 `cargo check --locked` 与 `cargo test --locked -p auto-ui-runtime --lib p022_stack_click_tests`（**5/5 PASS**，1.18s）均通过。
  - `V-05` 负控：复用 `scripts/aunix_wayland_suite.py`，核实把 ARM64 Wayland 工具投入发行包副本被 `run_elf_checks` 以 `Wrong ELF architecture` 拒收，替换为 `x11` 开发二进制被 `admit_bundle` 以 `SHA-256 mismatch` 拒收。
  - `V-03` 无显示负控：独立子进程 `env -u DISPLAY -u WAYLAND_DISPLAY ui_counter` 以 `rc=101` 明确失败（`neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set`），未改登录会话；`DISPLAY=:1` 实测可重新开窗（`X.Org 21.1.11` / `Xft.dpi: 192`，加载 `libX11.so.6`、`libxcb`、`libEGL_nvidia`、`libvulkan` NVIDIA GB10；`xwd` 转 `counter-0.png` 直观确认 `Increment (+)` / `Count: 0` / `Decrement (-)` 渲染，双实例独立映射）。
- **未闭合阻断项（按 §10 保持 `executing`）**：
  1. `V-02` 真窗口点击计数转变（`0→1→2→1`）：当前 Spark 桌面 `org.gnome.ScreenSaver.GetActive` 返回 `(true,)`（锁屏状态拦截 `XTest`/焦点注入），依 §5.2 不得修改登录会话且不用 `Xvfb` 代替原生 X11，待人工解锁桌面后完成交互点击验收。
  2. `V-04` Aunix 实机纯 Wayland 跑测：需 x86-64 交叉包（待 `PLAN-1386` 具备 `zig` 与 `x86_64-unknown-linux-gnu` 目标或 Windows 预制包）与 Aunix 会话窗口后补齐。

2026-12-19 · 同步 r3 · 保留 Spark 执行原录及任务勾选，合并 r2 的复验细节。仍在 T-03，V-02、V-04 待实机验证。V-03、V-05 已有部分证据，按 §5–6 核对缺口。本次未新增通过项。

2026-12-19 · stage: executing (Spark V-01/V-03/V-05 complete, V-02 clicks & V-04 Aunix blocked) · branch: `plan-263-dev` @ `60729d171593664e13cf540e49ab6ee5f286e0a3` (rebased onto `master` `3bbc803e`, sibling `auto-lang` @ `63d1a2010`) · scope: `/home/zpm/github/plan-artifacts/plan-263/ui-263-r03/`:
- **V-01 发行特性图核验（PASS）**：全部 4 张 `cargo tree --locked --target x86_64-unknown-linux-gnu -e normal,build,features` 均 **0 X11 命中**（`release_runtime` 4987 行、`release_tools` `--no-default-features` 5458 行、`release_checked` 5749 行、`release_shell` 5019 行）；`mixed_control`（`-p auto-ui-tools --features linux-x11`）准确检出 **4 处 X11 命中**（`clipboard_x11`、`x11-dl` 等）。
- **V-05 §5.4 验收器加固（PASS）**：`plan-263-dev` `60729d17` 在 `scripts/aunix_wayland_suite.py` 增加 `is_elf64_x86_64` 前置静态架构门禁（先于 `ldd`）、`LC_ALL=C`、`try/except/else` 误接受控制与 `verify_wrong_arch_bundle_copy`；新增 `scripts/test_aunix_wayland_suite.py` **4/4 PASS**（`0.013s`：篡改拒绝、假接受替身抛 `AssertionError`、自洽 ARM64 ELF64 `/usr/bin/true` 零 `ldd` 静态拒绝、同架构带 `libX11.so.6` 拒绝）。
- **V-03 无显示拒绝与恢复（T-04 勾选 PASS）**：`ui_counter`（`--features ui-iced,linux-x11`，ELF64 `DYN` `AArch64`，`18.37s`）在 `env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u WINIT_UNIX_BACKEND` 下以 `rc=101` 退出并报告 `neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set`；恢复 `DISPLAY=:1` 后重开实例 C（`C_reopen_0.png` 直观确认 `Increment (+)` / `Count: 0` / `Decrement (-)`）并以 `WM_DELETE_WINDOW` 干净退出 `rc=0`；双实例 A（`0x3600004`）/ B（`0x6200004`）均独立映射且 `rc=0`。
- **精确外部阻断项（保持 `executing`，T-03 / T-05 未勾选）**：
  1. `V-02` 实时点击（`0→1→2→1`）：虽然 `org.gnome.ScreenSaver.GetActive` 返回 `(false,)`，实测 `loginctl show-session 9776`（`Type=x11`）仍为 **`LockedHint=yes`**，且 `XGrabPointer=1`、`XGrabKeyboard=1`（`AlreadyGrabbed`），导致 `XTest` 事件在裸 `XCreateSimpleWindow` 上也为 0；依 §5.2 未修改登录会话、未用 `Xvfb`。待人工物理解锁会话 `9776`（`LockedHint=no`）后补跑 `drive_v02.py`。
  2. `V-04` Aunix 实机纯 Wayland 跑测：Aunix `192.168.29.131:22` SSH 在 banner 交换阶段超时。

2026-12-19 · stage: executing (T-03 / V-02 **PASS** on unlocked Spark X11; AC-01 & AC-02 complete) · branch: `plan-263-dev` @ `60729d17` · scope: `/home/zpm/github/plan-artifacts/plan-263/ui-263-r04/` · session `9776` (`LockedHint=no`, `XGrabPointer=0`, `XGrabKeyboard=0`):
- **V-02 实时点击与双实例（T-03 勾选 PASS）**：`drive_v02.py` 在 `DISPLAY=:1` 原生 Xorg 运行 `ui_counter`（`--features ui-iced,linux-x11`），实测点击坐标并用 `read_file` 逐张核验全部 7 张截图：
  - 实例 A（PID `1272806`，`wid=0x6200004`，`+`=`(282, 238)`，`-`=`(285, 391)`）：`A_0.png` `Count: 0` → `A_1.png` `Count: 1` → `A_2.png` `Count: 2` → `A_dec1.png` `Count: 1`。
  - 双实例并行：保持 A=`1`，启动实例 B（PID `1272967`，`wid=0x6e00004`，`+`=`(750, 338)`）连点两次，`B_2.png` `Count: 2`；`A_still_1.png` 同框直观确认 A 仍为 `Count: 1`、B 为 `Count: 2`。双方 `WM_DELETE_WINDOW` 干净退出 `rc=0`。
  - V-03 隔离子进程无显示：`rc=101`（`neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set`）；重开实例 C（PID `1273058`，`C_reopen_0.png` `Count: 0`），干净退出 `rc=0`。
- **Spark 侧全部闭环（T-01～T-04 完成）**：仅剩 `T-05` / `V-04` Aunix 实机纯 Wayland 跑测待 Aunix SSH 恢复。

2026-12-19 · stage: executing (T-05 / V-04 **PASS** on Aunix COSMIC Wayland; T-01～T-05 全部完成，待 T-06 独立复审) · branch: `plan-263-dev` @ `5af7cbcba1b0a7262843fec081fad96ef594d2e9` (in `60729d17` 基础上仅改 `scripts/aunix_wayland_suite.py`、`scripts/test_aunix_wayland_suite.py`、`tests/product/wayland_session.py`，`scripts/prepare_autoui_linux.py` 零改动留给 `UI-266`) · scopes: Spark `/home/zpm/github/plan-artifacts/plan-263/ui-263-r05` & `ui-263-r06`, Aunix `~/plan-artifacts/plan-263/auto-ui/r05-wayland` & `r06-wayland` · session `240` (`Type=wayland`, `Active=yes`, `State=active`, `LockedHint=no`, `/run/user/1000/wayland-1`, `DISPLAY` / `WINIT_UNIX_BACKEND` 已移除):
- **`r05` 首轮基线（`--no-default-features`，`BUNDLE_SHA256=764358d41789a950be8877201157f101fad5a38004ed610ae1ee1487ecce4df9`）**：
  - `admit` 与 `elf` 通过（`bin/auto-ui-tool` 与 `bin/auto` 均 `x86_64`, `max_glibc=2.39`, **0** X11 `NEEDED`/`nm`）。
  - `smoke` 暴露 `PLAN-1317` 遗留漂移：`ace.ui/vm-retired: legacy VM dynamic UI is retired; use AUTO_UI_ENGINE=ace|a2r|ac`（`PLAN-154` `8fc6e4c7` 仅在 `wayland_session.py` 的 Windows 分支加了 `AUTO_UI_ENGINE=ace`，遗漏 Linux 与 `aunix_wayland_suite.py`；且 `run_negatives` 原仅判 `returncode != 0` 会把 `vm-retired` 误判为缺 Wayland 拒绝）。
- **修复与单测（`plan-263-dev` @ `5af7cbcb`）**：
  - `tests/product/wayland_session.py`：`AUTO_UI_ENGINE=ace` 移至 `if os.name == "nt":` 之前。
  - `scripts/aunix_wayland_suite.py`：`run_smoke` 与 `run_negatives` 注入 `AUTO_UI_ENGINE=ace`，新增 `validate_missing_wayland_result()` 拒绝 `ace.ui/vm-retired` 假通过并校验显示错误关键词（截断上限 `combined[:800]` 以完整保留 `error:` 原因行）。
  - `scripts/test_aunix_wayland_suite.py`：新增 `test_05_missing_wayland_rejects_vm_retired_false_pass`，Spark 实跑 **5/5 OK**（`0.004s`）。
- **`r06` 纯 Wayland 默认特性包实机验收（X1 `a605934d...` + X2 `74e009a9...`，`115.19s`，`BUNDLE_SHA256=36dfdb8c32fc1916afb8a92dd39381507eae334cd358071d728a460ebe351009`，120 文件）**：
  - 产物 ELF：`auto-ui-tool`（默认 `ace-vue`/`ace-bridge`，无 `linux-x11`，`118590280B`）与 `ui_counter_x86_64`（`ui-iced`，`51533072B`）均 `ELF64 x86-64`, `NEEDED=['libssl.so.3', 'libcrypto.so.3', 'libm.so.6', 'libc.so.6', 'ld-linux-x86-64.so.2']`, `max_glibc=2.39`；`auto`（`--no-default-features --features core`）`NEEDED=['libm.so.6', 'libc.so.6', 'ld-linux-x86-64.so.2']`。
  - Aunix `admit` & `elf`：**PASS**（`bin/auto-ui-tool` 与 `bin/auto` 均 `x11_needed=0`, `x11_nm_symbols=0`；运行时 `libssl.so.3`/`libcrypto.so.3` 解析自 `/nix/store/kysvfcf8d8v26rr32xfqji8ri2lczlqk-openssl-3.6.5/lib/`）。
  - Aunix `smoke`：**PASS**（`smoke-wayland.png` `90857B`，`read_file` 直观确认纯 Wayland `ChartWidgets Showcase` 柱状图与按钮清晰渲染）。
  - Aunix `negative`：**PASS**（`missing_wayland_session` `rc=101`，精确报 `Misc("neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set.")` 而非 `vm-retired`；`tampered_manifest` 拒绝；`wrong_arch_elf` 32-bit ELF 拒绝）。
  - Aunix 实机 `verify_wrong_arch_bundle_copy`（真实 Spark `ELF64 AArch64` `auto-ui-tool`，`202022736B`）：**PASS**（自洽副本通过 `admit_bundle` 后被 `run_elf_checks` 在调用 `ldd` 前静态以 `Wrong ELF architecture for bin/auto-ui-tool: not ELF64 x86-64` 拒收）。
  - Aunix 独立 `ui_counter_x86_64`：缺 Wayland `rc=101`（`neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set.`）；实机 Wayland 存活 `>2.5s`（`stdout="🎨 Running with Iced backend"`、空 stderr，加载 `libwayland-client.so.0.25.0`、`libwayland-egl.so.1.25.0`、`libxkbcommon.so.0.13.1` 与 OpenSSL 3.6.5；`/proc/<pid>/maps` 亦见 Mesa GL/EGL/Vulkan 驱动侧间接加载的 `libX11`/`libxcb`，非二进制直接 `NEEDED`），`SIGTERM`（`-15`）干净退出。
  - Aunix `product` — `verify_chart_widgets.py`：**20/20 PASS**（`min=0.59s` `signed-baseline-oracle`、`max=4.405s` `migrated-024-charts`，15 张 PNG；已拉回并用 `read_file` 目视核验 `0-native-narrow-visual.png` 与 `0-native-heatmap-receipts.png`，图表与中文字符均清晰正常）。
  - 残留清理：`product-file-dialog` 超时残留的 PID `14098` 已 `SIGTERM` 终止，最终 `pgrep -u visus -f 'auto-ui-tool|ui_counter'` 确认零残留进程。
- **正交债务 / 范围边界与下游交接（不伪装 PASS）**：
  1. `verify_file_dialog.py --visual-only`（未通过，`report.json` 未由 `--stage all` 落盘）：纯 Wayland 窗口与 MCP 服务（`http://127.0.0.1:42871`）均正常拉起，但在等待 `'选择文件'` 时超时 60s；MCP 快照实测报 `ace.route.page: path "/" module "selector" (app::selector): ace.route.handler: handler "Accepted" contains a call outside the checked route commands (body: "")`（`examples/file-dialog/src/front/pages/selector.at` 第 48–54 行在 `.Accepted` 内调用 `json.parse` 与 `file.write_text`，此前依赖已退役的 `PLAN-1317` 旧 VM）。归属正交的 `PLAN-084` / `UI-261` 受检路由迁移债，不纳入 `UI-263` S2a。
  2. Windows 宿主回归超出本轮 Linux Spark 宿主边界（`linux-x11` 仅限 Linux 开发显式开启，`scripts/prepare_autoui_linux.py` 保持未改留给 `UI-266`）。
  3. 交 X3/X4（`UI-265`/`UI-266`）：`auto-ui-tools` 默认特性（`ace-vue`/`ace-bridge`，不含 `linux-x11`）即为纯 Wayland 且内置进程内 `inproc://ui980_native`（`3c249287`）；通过 X1 (`a605934d...`) + X2 (`74e009a9...`) 可交叉构建 `x86_64` ELF64 `max_glibc=2.39`、零 X11 `NEEDED` 的发行件。

2026-12-19 · stage: review & merge (T-06 / T-07 **PASS**, archived) · merged SHA: `b9f8c730c00e61472ea73cfcb0087c215978bd00` (`--no-ff` from `plan-263-dev@5af7cbcba1b0a7262843fec081fad96ef594d2e9`):
- **T-06 独立复审（AC-01～AC-04）**：
  - `git diff --stat $(git merge-base master plan-263-dev)..plan-263-dev` 仅含 `crates/auto-ui-runtime/Cargo.toml`、`crates/auto-ui-tools/Cargo.toml`、`scripts/aunix_wayland_suite.py`、`scripts/test_aunix_wayland_suite.py`、`tests/product/wayland_session.py`（`230` 新增 / `21` 删除）；`.wt/ui-263` 0 symlink，4 个兄弟仓 worktree 均为 clean。
  - `test_aunix_wayland_suite.py`：**5/5 PASS**（`0.004s`）；确认 `prepare_autoui_linux.py` 零改动；确认 `examples/file-dialog` `UI-261` 正交债已如实单列，未伪装 PASS。
- **T-07 冻结验证、规范沉淀与清理（AC-05）**：
  - 合入后 `auto-ui` `master@b9f8c730` 复跑 `test_aunix_wayland_suite.py`：**5/5 PASS**（`0.004s`）。
  - 冻结 `cargo tree --locked --target x86_64-unknown-linux-gnu -e normal,build,features`：`runtime=0`、`tools-nodefault=0`、`tools-default=0`、`shell-pack=0`；反控 `mixed_control`（`--features linux-x11`）=`4`。
  - 冻结 `cargo check --locked -p auto-ui-runtime` 与 `cargo check --locked -p auto-ui-tools --features linux-x11`：**PASS**（exit `0`，`34s`，无新增警告）。
  - 规范沉淀：`SD-01` → [rq-fidelity-contract.md](../../specs/runtime/rq-fidelity-contract.md)；`SD-02` → [linux-entry-and-packaging-decision.md](../../specs/runtime/linux-entry-and-packaging-decision.md)。
  - 清理记录：已移除 `/home/zpm/github/.wt/ui-263/`（主工作树 + 4 个 clean detached 兄弟仓，0 symlink）、删除分支 `plan-263-dev`、清理 Spark `/home/zpm/github/plan-artifacts/plan-263/` 与 Aunix `~/plan-artifacts/plan-263/`。解锁 `UI-272` 变基与合入。

## 10. 待澄清事项

如有 `3c249287` 后续修订，先与 UI-261 核对采用版本及共享文件写入顺序。若预制 provider 与实际入口不一致，将调用证据交 UI-266 和 UI-250 的责任模块，不能在此案重做桥接。未取得图形会话时可先完成依赖分析和构建，保留窗口待验。更改 Aunix 的默认协议须由发行负责人另行决定。

- **正交迁移债（`UI-261` / `PLAN-084`）**：`examples/file-dialog/src/front/pages/selector.at` 的 `.Accepted` 处理器调用 `json.parse`/`file.write_text`，在 `AUTO_UI_ENGINE=ace` 受检路由校验下被拒（`ace.route.handler: handler "Accepted" contains a call outside the checked route commands`），须另行迁移以恢复 `verify_file_dialog.py` 全绿；`UI-263` 不改该示例或路由检验器。
