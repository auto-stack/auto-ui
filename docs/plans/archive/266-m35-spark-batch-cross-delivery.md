---
plan_id: PLAN-266
status: archived
feature_name: M3.5 X4 · AutoUI、AutoMan 与 Notes 的批量交叉制备
author: [Codex]
created_at: 2026-12-18
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: [linux-av-session.md#5, linux-a2r-app-package.md#5]
touched_goals: [v06-m35-x4]
affects: [auto-ui-tools, auto-ui-runtime]
current_step: 7
total_steps: 7
---

# [PLAN-266] M3.5 X4 · AutoUI、AutoMan 与 Notes 的批量交叉制备

## 0. 变更摘要

把通用工具、受检 AV 与预制 ui980、Counter 和真实 Notes 组成一批可复建的 Spark 候选。每个组件先独立核验，再在 Aunix 验实际组合和失败恢复。交 S4e 做系统采用。

## 1. 目标

同一组批准的源码、工具和目标库能从空目录制备完整批次，独立验收每一件。可分工预先排查或重建受影响项。缺一个必做项就不能发布整批。保留 Windows 路径和上次完整候选，量出迁移前后的时间与资源。

## 2. 架构方案

复用 X1 工具、X2 离线 SDK 和 X3 包装入口。`scripts/prepare_autoui_linux.py` 负责工具组合，新编排器只做选择、隔离、调用、核验和整批交接。发行级 Nix 包装、默认宿主切换及系统回滚由 S4e 处理。

## 3. 技术栈

Python 3、Cargo JSON、Zig、受检 AV/A2R、预制 provider、AutoMan core、Aunix Wayland 与 RQHost。 [执行指南](../../../auto-lang/docs/guides/m35-spark-execution.md#cross)给出两机交接与命令约定。所有拟增入口在完成对应任务前保持未执行。

## 4. 需求分析与背景调查

依据 [v0.6 总路线](../../../auto-lang/docs/roadmap-v0.6.md#v06-m35)、[Design 83](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#cross)、[X4 排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#x4)、[UI 设计](../design/autoui/m3-linux-runtime-and-delivery.md#m35-cross)和[UI-250](../specs/runtime/linux-av-session.md)、[UI-251](../specs/runtime/linux-a2r-app-package.md)、[首发清单 C03](../../../auto-os/docs/specs/release/m3-release-app-scope.md)、[X2](archive/264-m35-aunix-sdk-sysroot.md)与[X3](archive/265-m35-spark-counter-cross-package.md)。规划基面 auto-ui `58e9dc58` 和 auto-lang `a335a06856`，采用时重新核对。

读 `scripts/prepare_autoui_linux.py` 的 `cross_env`、`cargo_build_bin`、工具选择、ui980 预制、输出清理和清单写入。原脚本给 AutoMan 使用 offline，旧 bundle 存在时会先删除。`scripts/aunix_wayland_suite.py` 只覆盖相应工具与产品样本。核实际 fixture 与模式匹配。对照 Notes 的 pac.at、服务、锁、OS gitlink 和使用中的安装入口。

**接手条件**　可提前盘点工具、应用、服务与 Windows 基准，写独立编排测试。接 X1、X2 后试编工具，X2 交出原准备脚本写入权后再改该文件。接 X3 的单包接口后集成。B07、C03 若未交齐，继续独立工具工作，保留实际阻塞项。AutoMan、OS 和应用代码由责任仓修改。 按[共享文件分工](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#writers)交接。用户已批准规划，实施分派后仅改 auto-ui 本案范围。外仓依赖按实际采用提交只读核对，需改动时交责任仓。

## 5. 详细设计

### 5.1 先完成两种工具配置

1. 使用 [X 线格式](../../../auto-lang/docs/guides/m35-spark-execution.md#cross)。拟增 `--toolchain`、`--sdk-sha256`。明确校验同组 auto-man 提交及目标缓存，禁止自动选到无关检出。保留 Windows 参数。Spark 原生生成器不继承交叉环境，目标工具一律通过 X1、X2。现有固定 plan-153 目录、.cmd 和覆盖旧 bundle 的行为均须在新路径隔离。
2. 普通工具按原 `-p auto-ui-tools --no-default-features --bin auto-ui-tool`，受检配置按 `--checked-av` 保留默认 ace-vue/ace-bridge。两种都核 `-p auto --no-default-features --features core`。核原始锁与最终锁，依赖需补解时用隔离副本查明差异再按批准锁构建。不得在兄弟仓修改锁或靠 offline 声称冻结。检查实际 Cargo 产物属于本轮和预期包。
3. 仅受检配置在宿主构建 `-p auto-ui-runtime --features ace-bridge --example prepare_ui980_target`。原生程序用真实 `--target x86_64-unknown-linux-gnu`、`--out-root`、`--rustc-identity`、X1 提供的 `--linker`。核实际 cdylib、静态库成员、f0-build-stamp、rustc 身份和复制后的相对路径。错配 provider 必须拒绝，不得现场重建。
4. 记录两套工具清单及独立预期，逐件核执行权限、ELF、动态库、纯 Wayland 特性与实际装载。保留和各配置匹配的 fixture，不能对错误样本集合跑出空通过。host、target、两个特性和应用缓存分开。

### 5.2 批次清单和应用

拟增 `scripts/build_aunix_batch.py`。`--inputs` 读取本轮批准的 JSON 数据，包含各仓根与提交、锁摘要、申请的配置、项目根、服务清单和预期 app_id。只允许既定的工具和单包入口。禁止从清单执行任意命令。先校验输入完整和输出根独占，再依次调用两套工具与 X3。允许诊断模式单独构建组件，整批模式固定必做集合。

- Counter 沿用 X3 的同源样本与发布核验。已有签收可按同一输入、实际文件和执行环境复用。换工具、SDK 或锁后重验。用 service-counter 区分服务缺失与真实成功，作为故障定位样本。
- 从 `../auto-os/apps/auto-notes` 追 `015-notes` 与实际安装 id、依赖单元、主题、后端与资源。核 OS 采用版本、`workitemsfp` 边界和 `pac.at` 的 Vue 默认值。按 C03 的受检多单元 A2R 交付要求保留完整业务，对照 `a2r_linux_pkg.rs` 的 `blank_use_lines` 与实际生成单元，核每项依赖是否仍参与业务。禁止删掉依赖、替换前端、用模拟服务或以 Counter 充数。逐项传递真实服务和交付物，确认 merged 后端调用与无运行期编译。若发射、服务或安装约定缺失，记录最小复现交 B07/C03 对应负责人。
- 在 Aunix 核真实中文输入、编辑、显式保存、搜索、重启回读。对照 `NOTES_DATA_DIR` 与 OS 提供的数据根，核实际写入位置和两个应用不会互写。对临时数据副本制造可恢复的写失败，确认原文件、修订和草稿保留，恢复后可重试。独立窗和 RQ 均打开、交互、退出，检查句柄和映射释放。

### 5.3 失败与恢复

批次索引绑定所有组成件及独立清单 SHA-256，含输入、特性、工具和 SDK 版本、产物相对路径、运行证据与每项状态。使用全新暂存和不可变版本目录。交付候选与正式采用分开。在本案隔离根模拟切换，整批通过才更新单一当前版本记录。任一组件失败、凭据错配或切换中断时，旧批次仍可按原入口打开，不得拼接新旧目录。恢复后再从已核输入重建。保留失败轮及重试计量。

分开统计工具准备、发射、交叉编译、链接、装配、传输、目标验证。对冷、无改动、仅改 Counter 三种情况记录墙钟、峰值内存、磁盘、命中与重建项，按同量 Windows 基准说明差异。避开 1380 与其他重载和图形窗口。

**下游交接**　交 S4e 逐项身份、整批清单、两机成本、恢复步骤和 Windows 回退样本。Nix 包装若改 ELF，必须重新绑定实际文件并在目标复验。不得据此扩大 M3 首发分母或宣布系统安装通过。 合入后同步[联合排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#x4)的状态、提交和归档入口，跨仓引用交语言路线负责人同步。

### 规范增量

下列是拟沉淀内容。review 核实交付范围后才填写前置元数据。仅补实测而未改变合同的部分记原因，不用规划结果替代当前事实。

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/linux-av-session.md` | 旧工具链预制 → 记录 ARM64 生成工具与目标 provider 匹配 | 防止目标运行时回退编译 | AC-01、AC-03 |
| SD-02 | modify | `docs/specs/runtime/linux-a2r-app-package.md` | 单包身份 → 补充整批交接与失败保旧 | 批次与单包均能独立核验 | AC-02、AC-03 |

## 6. 测试设计

**全部待执行。** work 逐项给出正反控和原始结果，review 独立核对，merge 验冻结输入与实际影响并集。所有计量都注明平台、准备、发现、运行和清理范围。

| ID | 输入与路径 | 预期及能识别的错误 | 验收 |
|---|---|---|---|
| V-01 | 两种配置和 AutoMan core，错配原生包装或锁 | 目标工具与来源一致，错件在接收前失败，旧 Windows 入口可用 | AC-01 |
| V-02 | 受检 ui980 与另一版 stamp，Aunix 实际 AV 调用 | 真 provider 装载，错件拒绝，无现场编译。普通配置不冒充受检 | AC-01 |
| V-03 | Counter 与真实 Notes，缺服务或只替换一个发布清单 | 完整批次逐件可验。缺件、重名、错配或替代样本拒绝整批 | AC-02 |
| V-04 | 逐组件失败、切换中断、恢复后重建 | 旧工具和旧包可启动，发布索引无部分更新，重试只接收完整版本 | AC-02 |
| V-05 | Aunix 工具、Counter 与 Notes 两模式，临时数据写失败再恢复 | 真实交互，编辑稿保留，修订不误增。恢复后可保存且重启回读，资源回收 | AC-03 |
| V-06 | Windows 参照与 Spark 冷、热及单应用改动 | 输入和计量范围一致，分阶段可查，复用正确，输出身份与运行证据对应 | AC-03 |

### 操作顺序

在获准的 Spark 原生 Bash 会话、本案专树根目录，先按[指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md)设置已登记的 `M35_SCOPE`、`PLAN_NO=266` 与新一轮 `RUN_ID`，执行初始化段定义 `P` 和 `run_m35`。下列示例的新增参数及 batch 入口在 T-02～03 实现。BATCH_INPUTS 指本轮已核实的输入。先分别试制，整批时重新核实实际采用的组件。每次输出路径须此前不存在。

```bash
run_m35 tests python3 -B -m unittest discover -s scripts -p 'test_aunix_batch.py' -v
cross_args=(--zig "$ZIG" --toolchain "$TC" --sysroot "$SDK_ROOT" --sdk-sha256 "$SDK_SHA256")
run_m35 tools python3 -B scripts/prepare_autoui_linux.py "${cross_args[@]}" \
  --work "$P/work-tools" --out "$P/tools"
run_m35 av python3 -B scripts/prepare_autoui_linux.py "${cross_args[@]}" \
  --checked-av --work "$P/work-av" --out "$P/av"
run_m35 batch python3 -B scripts/build_aunix_batch.py "${cross_args[@]}" \
  --inputs "$BATCH_INPUTS" --work "$P/work-batch" --out "$P/candidate"
```

在 Aunix 的全新轮次运行下段。原验收脚本会调整两个工具的执行权限。BUNDLE 指已验普通工具包的专用验收副本，保留原候选不变。BUNDLE_SHA256 是独立接收的 manifest 摘要。保持该套原有强度。先确认本次可独占会话且无其他任务使用同名工具。

```bash
run_m35 wayland python3 -B "$BUNDLE/aunix_wayland_suite.py" \
  --bundle "$BUNDLE" --manifest-sha256 "$BUNDLE_SHA256" --out "$P/wayland" --stage all
```

受检包按 [UI-250](../specs/runtime/linux-av-session.md) 设置 `ACE_NODE_DESKTOP_ROOT`、`ACE_NODE_DESKTOP_PREPARED_RUSTC`、`AUTO_UI_ENGINE=ace` 和 `AUTO_UI_BACK_TOPOLOGY=merged`。在受检 Counter 工程内经本批 AutoMan 执行 `env -u DISPLAY auto run -r av --av-window independent` 与 `env -u DISPLAY auto run -r av --av-window rq`，核命中的工具、真实进程链和错误 provider 的拒绝。应用另按 [X3 §6](archive/265-m35-spark-counter-cross-package.md) 和 C03 运行。包内脚本执行前先从包外验证其哈希。逐项复核报告，零发现、仅 admit 或 ELF 检查不能关闭业务验收。

按 UI 本仓受影响用例复验，图形交互独占窗口。 Windows 只验自身与获准交叉制备，不在 Windows 或 WSL 执行 Linux 用例。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | V-01、V-02 核实两套工具、AutoMan、预制 provider 与旧制备对照，输入失配可识别。 |
| AC-02 | work | V-03、V-04 证明完整候选的独立核验和拒绝，切换失败后旧组合原样可用。 |
| AC-03 | work | V-05、V-06 真实 Notes、Counter 和工具在目标可用，恢复、重开和同量成本记录齐全。 |
| AC-04 | review | 独立查验真实 Notes 入口、服务、provider、外部发布依据与旧版恢复。核对计量没有漏掉失败和未验。 |
| AC-05 | merge | 冻结整批与受影响测试，交 S4e 清单、重建、成本和恢复方法，记录尚未进行的发行安装。 |

## 8. 执行步骤

一案一树，预定 `plan-266-dev`。分组参考 `D:/autostack/.wt/ui-266/auto-ui` 或宿主已关联的本案专树，Spark 采用经核实的对应原生检出。已有实施树不重复创建。主检出维护本文件。登记 `D:/autostack/plan-artifacts/plan-266/` 与远端实际路径，区分仓名，沿用下列任务 ID。

- [x] T-01 · work · 冻结五仓 `HEAD` 与 `Cargo.lock` SHA-256（`auto-ui` `03b6d08a`、`auto-lang` `1e7c68838`、`auto-man` `80527ac4`、`auto-down` `48cd962f`、`auto-web` `10db1317`）；实测探测 `examples/ui/015-notes` 获真实阻断 `source.age.component-unsupported: model has no field 'store'`（且 `auto-os` 未检出、`pac.at` 含 Windows `npm_deps`）。
- [x] T-02 · work · 升级 `scripts/prepare_autoui_linux.py` 适配 Spark X1+X2（离线 SDK、`--locked`、`clean_host_env`、`verify_ui980_bundle`），并修复 `crates/auto-ui-runtime/examples/prepare_ui980_target.rs` 的 `host_source` 跨平台参数。
- [x] T-03 · work · 新增 `scripts/build_aunix_batch.py` 与 `scripts/test_aunix_batch.py`（7/7 PASS），实现输入校验、子清单独立重算、`--only` 诊断模式、必做失败拦批与 `atomic_switch_current` 原子保旧。
- [x] T-04 · work · Spark 实编冷/温/单改三态并完成回滚：`cand-gen1`（`751.16s`，因 `prepare_ui980_target` 失败拦批）→ 修复后 `cand-gen1-r2`（`31.95s`，`430.2 MB`，`ui980` 337 成员 x86-64 ELF64）→ `cand-warm`（`26.53s`）→ `cand-inc2`（`15.03s`，`377.0 MB`）；`batch-inputs-with-notes.json`、`--inject-fail promote|index` 均保旧 `BEFORE_CUR=3dfa0963...`；恢复切换 `cand-warm` 成功。
- [x] T-05 · work · Aunix `session 240` 纯 COSMIC Wayland 实测：外核清单 SHA-256 后 `tools-normal`（`admit` 117/117、`elf` 零 X11）与 `tools-checked-av`（`admit` 56/56、`elf` 零 X11、`ui980` `.so` x86-64）通过；`auto-ui-tool run-vm .`（`missing_wayland_session` `rc=101`、`independent` 启停、`AUTO_UI_AV_WINDOW=rq` 首帧与 `HostLost` EOF `7ms` `app_rc=0`）通过；`service-counter` 只读包实测缺 `AUTO_SERVICE_URL` 报 `status -1`（本地 `+` 可用）、回环 HTTP 200 返回 `Service[{"name": "svc-ok-200", "hits": 1}] #2`。真实 `015-notes` 阻断如实留待 B07/C03 责任仓处理，不伪造整批包含 Notes 通过。
- [x] T-06 · review · 独立复核 AC-01~AC-04 与边界：① `015-notes` 多单元 `store` 阻断 + `auto-os` 缺席；② `auto`（`--features core`）不含 `auto-lang-ace-host`（受检 AV 由 `auto-ui-tool run-vm .` 验证）；③ `ensure_ui980_provider()` 主干已走 `inproc://ui980_native`（零 `rustc`），`prepare_ui980_target` 产出经 `readelf`/`inspect_ar_archive` 验证；④ `tools-normal` 缺 `ace-bridge` 故 `smoke` 属 `tools-checked-av` 范围；⑤ Windows 同量基准位于宿主边界外。
- [x] T-07 · merge · 合入 `auto-ui` `master` @ `796a434e`（branch `77564653`）。冻结复验 `test_aunix_batch.py` 7/7、`test_build_aunix_a2r_package.py` 9/9、`test_aunix_sdk.py` 14/14、`cargo check prepare_ui980_target`、`plan251` 3/3、`plan271` 4/4、`NO_X11_DL=true`、`NO_LINUX_X11_FEATURE=true`；SD-01/SD-02 已沉淀；工作树与双机 `plan-artifacts/plan-266` 已清理。

## 9. 复审记录

2026-12-18 · stage: new · PLAN-266 r1 · outcome: pass · next: work。
2026-12-19 · stage: review+merge · commit: `796a434e`（`plan-266-dev` `77564653`）· outcome: pass（部分：工具层、Counter、service-counter 与批回滚全绿；`015-notes` 真实阻断单列）· 已沉淀 `SD-01`（`docs/specs/runtime/linux-av-session.md` §5）与 `SD-02`（`docs/specs/runtime/linux-a2r-app-package.md` §5）。

### 实测与阻断摘要

- **阶段计量（Spark ARM64 → x86-64 GNU）**：
  - `cand-gen1`（冷，因旧 `prepare_ui980_target.rs` 失败拦批）：`751.161s`（`tools-normal=228.594s`、`tools-checked-av=325.88s`、`counter=105.13s`、`service-counter=11.308s`），`406,112,991` B。
  - `cand-gen1-r2`（温 + 修复后 `prepare_ui980_target`）：`31.951s`（`tools-normal=1.175s`、`tools-checked-av=7.109s`、`counter=11.709s`、`service-counter=11.474s`），`430,248,869` B，`batch_manifest_sha256=41e641d000e9af5c159922c7eb274e6de42437434495d1a62b3a309f3a52857a`。
  - `cand-warm`（温无改动）：`26.529s`，`430,248,867` B，`batch_manifest_sha256=ae839b93d2240f7ae492dfcac7debcceeca4dd5ff5df936eba1ada07a84efa79`。
  - `cand-inc2`（仅改 Counter）：`15.032s`（`tools-normal=1.129s`、`tools-checked-av=1.76s`、`counter=11.674s`），`377,034,311` B，`batch_manifest_sha256=2defb825d1f356f56112663cc0f366fbcc60c675d2d0a72d18be5f8461d184da`。
- **`ui980` 预制身份**：`libf0_text_provider.so` `7928f46c1db895a5c0fa7fbf0029ae342235a59708f653e36b430a903d6862ff`、`libf0_text_provider.a` `42ee3f7ec64e2777beacca2c099db954b47f4199286c07564a82e3a79ec9ceb5`（337 个 x86-64 ELF 成员）、`f0-build-stamp.txt` `fd8c069b3b1a09ae03dcef4b3d9ddcc4897fd24abefcbb1c0f8f07a9076f13af`（`rustc 1.100.1 (20ddd0171 2026-11-25)`）。
- **外部清单 SHA-256**：`tools-normal` `6a17a94dd2f09ccb2cb033dd2fbc0f0d4e153c75588cbe2b281ddbf902487ab9`；`tools-checked-av` `3fbbda0748eadc854fc7ebb74372ef88e7f99a92de29cb3ad3cb49b44c87c889`。
- **真实阻断（交 B07/C03 与 `auto-man` 责任仓）**：① `examples/ui/015-notes` 发射失败 `source.age.component-unsupported: model has no field 'store'. Declare the store in the same package unit.`，`auto-os` 未在 Spark 检出，`015-notes/pac.at` 含 Windows `npm_deps` 绝对路径；② `auto`（`--features core`）缺 `auto-lang-ace-host`；③ `Windows` 同量基准位于 Linux Spark 宿主边界外。

## 10. 待澄清事项

Notes 的服务打包和数据目录以实际采用的 C03 与 B05 为准。若不一致，交对应产品仓协调。缺真包只交已验组件，不降低整批验收，也不接管系统安装。
