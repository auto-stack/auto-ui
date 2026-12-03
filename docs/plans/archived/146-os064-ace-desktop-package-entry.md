---
plan_id: PLAN-146
status: archived
completion_kind: delivered
feature_name: OS-064 五个 App 的 ACE 桌面包入口修复
author: [Codex]
created_at: 2026-12-03
updated_at: 2026-12-03
plan_revision: 1
current_step: 7
total_steps: 7
depends_on: [auto-lang/PLAN-1134, auto-lang/PLAN-1135]
supersedes_spec_components: [docs/specs/runtime/ace-package-widgets.md]
new_spec_components: []
touched_goals: []
---

# PLAN-146 · OS-064 五个 App 的 ACE 桌面包入口修复

## 0. 变更摘要

2026-12-03 r1。按用户要求，把 OS-064 五个 App 共用的桌面分流缺陷交给 AutoUI。当前只立项。OS-064 保留每个 App 的迁移、产品验收与组合交付。

## 1. 目标

修复 ACE Iced 桌面启动器把有受检后端或照片根声明的工程当作单文件源的问题。逐个重放 OS-064 的五个原产品入口，证明分流、包装配和适用的宿主准备；交出可供 OS-064 重钉的落主版本、逐 App 结果和待补条件。真正的独立单文件仍可直接启动。

## 2. 架构方案

[启动器](../../../crates/auto-ui-tools/src/run_vm.rs) 当前用 `has_sibling_units(entry)` 扫入口同目录，无法识别只有一个顶层前端单元、却声明了后端或照片资源的应用。查明包意图后，继续使用已有 `prepare_checked_back_topology` → `run_ace_node_desktop_app_entry_with_access` → `NodeDesktopBridge::load_app`。保留既有 `merged` 进程内会话与 `split` 受检回环行为、文件访问授权门和项目模块装配。

以实际产品根、已有配置解析以及后端解析（`resolve_back_api`）识别包意图，保留现有多顶层单元判据。识别 `pac.at` 中实际解析出的 `photo_root` 声明，包括由受控环境提供根目录的空配置值。核对生产启动时照片根来源、会话身份及 `register_checked_photos` 或 split 照片代理接线。实际声明无法解析、所选拓扑缺必需后端、或路径不符合受检约定时具名拒绝。用独立单文件、既有多单元、错误包输入作控制。实现范围限 AutoUI 的桌面入口、必要共享配置调用、回归与窄规范增量。A03 的外置 daemon、五个 App 的业务源码和 OS 生产清单由原 owner 处理。

## 3. 正式入口与证据

- **生产入口**使用 AutoOS 的 [desktop.ps1](../../../../auto-os/scripts/desktop.ps1)。按组锁构建 `auto-ui-tool.exe`（启用 `ace-vue`；Iced 候选按原脚本保留所需功能）、`ui-desktop.exe`、`auto.exe`。用 `ui-desktop.exe --ace-stamp-candidate <候选目录>` 盖章，启动 `scripts/desktop.ps1 -Track iced -CandidateDir <候选目录>`。通过隔离的 OS 注册表副本以原 App ID 声明 `launch:"ace"`，保留产品包布局、原入口及适用的宿主配置；由 [宿主](../../../../auto-os/host/desktop/src/ace_host.rs) 派发 `auto-ui-tool.exe --internal-vm-exec-ace <原入口>`，`AUTO_UI_ENGINE=ace`（AV）。探针沿用 [OS 桌面 E2E](../../../../auto-os/host/desktop/tests/ace_desktop.rs) 的 `--ace-launch <id>`、`--ace-probe-close <id>`、`--ace-probe-reopen` 与 `--ace-evidence <文件>`。候选和注册表副本在证据区，真实 App 与主清单只读。
- **定位入口**直接使用同一候选 `auto-ui-tool.exe --internal-vm-exec-ace <原入口>`，记录包分流、拓扑准备、包编译/装载和业务初始化中实际到达的阶段。旧单文件首错只作为修前对照。桌面实际派发会关闭子进程标准输出，所需阶段证据走可观测的测试边界/持久记录，配合桌面 JSON 关联同一候选、App ID 和入口；仅有 exit 0 或窗口 PID 不足以证明走包车道。
- **验收档位**五个原入口都须证实包分流和已到达阶段。V-04 须以正式 OS 入口跑通一个覆盖这次分流变更的单前端包，见证实际子进程、真帧、停靠、关闭回收、重开和会话更新；优先用已能启动的这五个产品，若全被独立语言/宿主首错拦住，使用同布局且原先误走单文件的受控夹具，逐 App 明记真实窗仍待验。产品能装载就按下表完成可用操作；需要另一个 owner 的能力时，逐行记录新首错、最小复现、责任方和重跑入口。跳过本计划负责的包准备、资源接线或伪造完成均阻本计划交付。OS-064 的每个 I/V/R 仍要以原产品满足完整验收。

## 4. 背景与依赖

- 依据 [OS-064 原入口诊断与交付账](../../../../auto-os/docs/plans/064-ace-desktop-and-app-migration-batches.md)、[产品包语义](../../specs/runtime/ace-package-widgets.md) 与 [桌面启动规范](../../../../auto-os/docs/specs/shell/desktop-app-launch.md)。消费 OS-064 已落主的 B-HOST 切片（AutoUI `bead68c4`、AutoOS `452022f`）及同版后继，不等待 OS-064 整体完成。T-01 在各仓主线上核祖先关系和实际 SDK、ABI、编译工件组合。
- [AutoLang 1134](../../../../auto-lang/docs/plans/archive/1134-age-ui-suspendable-events-and-api.md) 提供受检后端与产品多单元接法，[1135](../../../../auto-lang/docs/plans/archive/1135-age-ui-viewport-query-photo-gallery.md) 提供照片会话与真实图片能力，两项已归档。[142](142-a2r-package-scene-values.md) 已关闭历史跨仓 scene_values 漂移，T-01 校验候选配对。其他计划只在同版原入口复现了其负责的独立缺口时挂到该 App 对应验收格。
- 五项以 OS 登记的 gitlink/独立仓版本、实际解析的入口、原 `pac.at`、可达单元及资源哈希冻结。auto-term 的包根是独立仓的 `app/`，其他四项是各自独立仓根。A26、A27 仓有嵌套前端模块，不能用递归文件数替代真实包解析。OS-064 的包车道问题绑定五个 ID，但产品判据适用于任意同布局的工程。
- **执行授权（2026-12-03）**：用户 `/goal 完成计划146` 经 `/auto-plan-goal` 授权本计划全链交付（唯一组树 `D:/autostack/.wt/ui-146/auto-ui` @ `codex/plan-146-dev`、只读兄弟树 `auto-lang`/`auto-os`/`auto-man`/`auto-web`/`auto-down`、有界修复、独立复核与合入归档；不改既有目标、验收阈值、兼容承诺与仓库范围）。
- **T-01 冻结基线（2026-12-03）**：
  - 组内主线基线与祖先关系：`auto-ui` `13dd5fc4b507`（含 `bead68c4`、`efdbe6c7`、PLAN-142 `936547f7`）、`auto-os` `8cef8678f04b`（含 `452022f`）、`auto-lang` `0d074d13ad28`、`auto-man` `fa216c277b89`、`auto-web` `5d974063ba0d`、`auto-down` `ab065c6aa387`。`scripts/desktop.ps1 -Track iced -DryRun -BuildRoot D:/autostack/plan-artifacts/auto-ui/plan-146/build` 核定四仓同组路径与 `--locked` 构建参数。
  - 五项原入口冻结（`t01-freeze.json`；均为单顶层 `src/front/app.at`，与 OS 子模块按 LF 归一化完全一致；A04 独立仓较 gitlink `6eb4613b` 仅多 `ed991dd` 构建配置提交、`app/` 内容一致）：
    - `A04 · auto-term`：`D:/autostack/auto-term/app/src/front/app.at`（clone `ed991dd1` / gitlink `6eb4613b`；`app.at` `f8ae8b9b047cb96c`、`pac.at` `60578399a299428b`、`api.at` `8023b8540697a7a1`、closure 8 文件 `017edd39957db450`）
    - `A22 · 029-photo-gallery`：`D:/autostack/auto-photos/src/front/app.at`（clone=gitlink `7ce8bd25`；`app.at` `f790245058323ec9`、`pac.at` `fa5975413e79ef25` 含 `photo_root: ""`、`api.at` `b320055020c01826`、closure 8 文件 `43a4795ce84258bf`）
    - `A23 · 031-paint`：`D:/autostack/auto-paint/src/front/app.at`（clone=gitlink `c49ef417`；`app.at` `b2b68debded1989f`、`pac.at` `d6e0f9fe746ba194`、`api.at` `d9a6f777c1958057`、closure 8 文件 `b04284933875bc33`）
    - `A26 · 027-file-manager`：`D:/autostack/auto-explorer/src/front/app.at`（clone=gitlink `e58488df`；`app.at` `d27ce0dddad41243`、`pac.at` `522a5693c7caaf21`、`api.at` `45bfbbb4e924482a`、closure 18 文件 `769937ab0d4e1975`，含嵌套 `src/front/components/*.at`）
    - `A27 · 024-charts`：`D:/autostack/auto-charts/src/front/app.at`（clone=gitlink `64c9db54`；`app.at` `f8ec84bc25d11707`、`pac.at` `e07054654b9883fd`、`api.at` `660bac7ccc97857b`、closure 16 文件 `70fb3e442b016012`，含嵌套 `src/front/components/*.at`）

## 5. 逐 App 验收与依赖

以下路径为各独立仓下的原入口。T-01 将相对路径解析为实测命令所用的绝对路径并核对实际注册表解析结果。所有 App 共用 §3 候选及已落主的 B-HOST 切片。

| OS-064 与产品 | 正式注册 ID、产品入口 | 商定操作与独立预期 | 逐 App 前置与复验 |
|---|---|---|---|
| **A04 · AutoTerm** | `auto-term` · `auto-term/app/src/front/app.at` | 两个终端分别输入唯一字符串，看各自 PTY 输出，无串线；中文和 resize 成功，关闭后该 PTY 子进程退出。 | `app/src/back/api.at` 及原受检 PTY 服务。原单文件首错为 `use`，包车道仍出现独立编译或 PTY 缺口时分别回对应 owner。 |
| **A22 · AutoPhotos** | `029-photo-gallery` · `auto-photos/src/front/app.at` | 隔离目录放已知尺寸、两相册和坏图，验证真实图片扫描、切换、缩放、坏图后恢复及旧主题数据；核窗口读与图片字节对应同一受检照片身份。 | 1135 照片服务、原 `pac.at: photo_root` 和受控照片目录。检查适用的 merged 登记/split 照片代理；参照 `tests/test_058_theme.py`。原单文件报 `verify.local-type`，包面若再现 search-filter 绑定缺口，按该入口证据交语言 owner。 |
| **A23 · AutoPaint** | `031-paint` · `auto-paint/src/front/app.at` | 固定坐标绘制后检测实际像素，撤销恢复；保存、关闭重开后与预期像素/文件一致，坏写保留旧文件。 | 原导出后端、OS-054 对该 App 的冻结基线和 `tests/basic`。原单文件报裸标签结构拒绝。仅实际启用 Topdown2D 的 AC/A2R 触碰扩展格时，OS-064 消费 [AutoUI 103](103-topdown2d-ac-a2r-wave-consumption.md) 对应收据。 |
| **A26 · AutoExplorer** | `027-file-manager` · `auto-explorer/src/front/app.at` | 在隔离目录列举、复制、移动、重命名，对照预先列好的目录和文件内容；越权拒绝后原文件及目录保持。 | 保留受检文件根和读写授权，沿 `tests/plan023_check.py` 核对原能力；原单文件报 node slot。若包面证实原生目录 provider 仍缺，再消相应服务交付（如 [1190](../../../../auto-lang/docs/plans/1190-ace-w2-w3-desktop-closeout.md) 的对应切片）。 |
| **A27 · AutoCharts** | `024-charts` · `auto-charts/src/front/app.at` | 用固定数据加载、切换系列并绘制，核数据点/实绘结果和导出内容；坏数据具名拒后仍能打开有效数据。 | 原图表组件包、后端和 OS-054 冻结基线；参照独立仓 `tests/basic`、`tests/golden`。原单文件报 `expected fn, found design`，包入口若仍拒按实际诊断定责。 |

## 6. 验证合同

| ID | 输入、执行阶段与预期 |
|---|---|
| **V-01 · 分流前后与负控** | 复用 OS-064 保留的单文件探针及五个原入口。构造只有一个前端单元、带有效后端和仅声明照片根的两种包。修前分别复现错车道，修后证明进入包准备、调用原包 loader。真正的单文件、既有多单元作为对照。无效包描述、坏拓扑或 split 缺后端具名拒绝；照片空目录按已有语义显示空图库，明确拒绝的根不得放宽。 |
| **V-02 · 服务与回收** | 扩展 `auto-ui-tools/src/run_vm.rs` 已有拓扑回归，沿真实包入口核 merged 零 TCP、split 经实际回环到正确后端、照片登记适用分支和文件授权。错配置及启动失败后按实际会话生命周期校验资源回收，并用有效输入再启确认恢复。 |
| **V-03 · 五个原入口** | 用 V-01 封存的同版候选逐项执行 §5，记录源/包/资源指纹、实际命令、原首错→新阶段、适用的服务和业务结果。仍被独立缺口阻塞时，收据写明最后已证阶段、原/新诊断、owner、最小复现与恢复条件。 |
| **V-04 · 正式桌面** | 按 §3 隔离注册并串行启动，面对真实子进程、真帧、dock、关闭与重开取证。失败控制选候选身份错误或非法入口/拓扑，核宿主明确失败、无旧引擎派发与无孤儿进程。根据同版身份复跑 OS 既有 `ace_desktop` 受影响用例。 |
| **V-05 · 定向回归** | 实施时核定版本及现有用例 ID。入口单测用 `cargo test --locked -p auto-ui-tools --features ace-vue --lib run_vm::`，选择受影响的 `plan116_av_app_host`、`plan1135_photo_window` 及 OS 桌面用例。按仓约定记录构建准备、实际执行、清理、耗时与条件排除；真窗串行并有界收尾。 |

## 7. 验收与交接

| ID | owner_stage | 关闭条件 |
|---|---|---|
| AC-01 | work | V-01/V-02 正反例通过，包、拓扑、权限及失败语义可区分。 |
| AC-02 | work | V-03 五行均证实本缺陷关闭，逐 App 按已达阶段单列业务结果和独立待补条件。 |
| AC-03 | work | V-04 用正式启动链覆盖本次变更，V-05 受影响组通过。 |
| AC-04 | review | 冻结提交和配套候选独立复核，能从输入身份重放约定路径并抽验新的失败控制、五行台账和业务留待口径。 |
| AC-05 | merge | 已审版本落主，核对实际规范改面，向 OS-064 交候选及版本身份、五项入口收据、逐项恢复条件与未完业务，再归档清理。 |

规范增量（已落主 `5306915b`，sha256 `ec8335396dcded731a71ecd8daeb56a600bf36515414cd7287cc4c922446e9c1`）：向 [产品包语义](../../specs/runtime/ace-package-widgets.md) 增补 `ACE desktop launcher package-lane routing (PLAN-146)` 窄条文，冻结 ACE 桌面启动器的三项包意图判据（同目录顶层兄弟 `.at` 单元、实际产品根 `resolve_back_api`、`pac.at` 解析出的 `photo_root` 含空串声明）、负控具名拒绝边界、`merged` 零 TCP 照片会话与 `split` 同身份回环代理/图像同源解析、RAII 拓扑回收守卫及 `AUTO_UI_ACE_ENTRY_TRACE` 定位边界。

## 8. 执行步骤

待获开工指令后使用 `D:/autostack/.wt/ui-146/auto-ui`（`codex/plan-146-dev`）。OS 和其他依赖以同组对应主线版本只读消费。证据预定放在 `D:/autostack/plan-artifacts/auto-ui/plan-146/`。

- [x] T-01 冻结五项原入口、真实 OS 候选来源与基线（work，AC-01/02/03）。（已建组树 `D:/autostack/.wt/ui-146/`、`auto-ui` `codex/plan-146-dev` @ `13dd5fc4`，核实 B-HOST/142 祖先关系、`desktop.ps1 -Track iced -DryRun` 与五项哈希冻结见 §4）
- [x] T-02 修复共享分流并完成拓扑/单文件/多单元控制（work，V-01/V-02）。（初版 `4d1fad50dbff` + R1 修复 `2d70b2d56126` 关闭 F-01..F-04：透传规范化绝对入口路径（剥 Windows `\\?\`）、`validate_photo_root_path` 拒绝根相对/驱动器相对与不存在子路径符号链接越界、`PackageImages` split 优先序与 `/apps/checked-desktop/` 尾斜杠、trace 仅拓扑成功后报 `photo_registered=true`；`run_vm::` 13/13 `ace-vue` + 7/7 default、`package_images::plan146_package_images_tests` 1/1，8 条新增用例 0.092s–0.280s 全过）
- [x] T-03 复验系统组 A04/A26（work，V-03，依赖 T-02）。（同版候选 `bf5f5203587e766a`：`A04 auto-term` 与 `A26 027-file-manager` 均在 `merged`/`split` 进入 `lane=package`、`reasons=["back_api"]`、到达 `load_app`，A26 核定 `file_access_granted=true`；独立复审抽验一致，R1 修复未改变绝对路径五项语义）
- [x] T-04 复验媒体及数据组 A22/A23/A27（work，V-03，依赖 T-02）。（同版候选 `bf5f5203587e766a`：`A22` 命中 `["back_api","photo_root"]` 且 `photo_registered=true`，`A23`/`A27` 命中 `["back_api"]`，三项均在 `merged`/`split` 到达 `load_app`；独立复审抽验一致，R1 修复未改变绝对路径五项语义）
- [x] T-05 真实桌面正负控与受影响门，汇总五项交接表（work，V-04/V-05，依赖 T-02 至 T-04）。（R1 修复提交 `2d70b2d56126` 重编并盖章候选 `e7f9dc5fbba4fdb2` 后复跑 V-04 全绿：`pass=true`、`elapsed=6.92s`、PID `21864`/`28124`/`51248` 关联包车道、3 组负控零孤儿；F-01/F-02/F-04 实机反例重放全绿；未改面 `plan1135_photo_window` 2/2、`plan116_av_app_host` 5/5、`ace_desktop` 5/5 复用冻结证据）
- [x] T-06 独立复核冻结实现、五项收据与产品剩余责任（review，AC-04）。（Final Review R1 `needs_fix` 关闭后，Final Review R2 对 `2d70b2d56126` 判 `PASS`：0 P0/0 P1/0 P2，F-01..F-04 不变量级闭合、8 条新增用例独立计时 0.077s–0.251s、11 次实机 CLI 重放全过、候选 blake3 与 Spec 增量逐字对齐）
- [x] T-07 合入、回填 OS-064 版本及逐项收据、归档（merge，AC-05）。（`codex/plan-146-dev` 变基至 `ed7f9201` 后 `git range-diff` 100% 等价并 `--ff-only` 落主 `5306915b`，`docs/specs/runtime/ace-package-widgets.md` sha256 `ec8335396dcded73` 核验一致，变基后 3 组单测烟测全绿；已向 OS-064 回填版本/候选身份、五项原入口收据、恢复条件与未完业务；归档并更新 `docs/plans/README.md` 与 `docs/specs/README.md` (`124ff4a2`)；6 棵 `.wt/ui-146/*` 工作树与 `plan-artifacts/auto-ui/plan-146/` 42,887 文件 / 32.68 GiB 均经 `wt-guard.ps1` clean 后移除并刷新 `.retention/policy.json`）

T-01 可同时准备各 App 的独立测试数据与预期。T-02 提供固定候选后，T-03/T-04 的不占窗口部分可并行，桌面操作按同机隔离条件串行。OS-064 其他满足自身条件的批次可独立推进。

## 9. 复审记录

### Work 阶段交付就绪记录（2026-12-03，r1，冻结提交 `4d1fad50dbff9bfcec3dcf4733d3bf690a83c216`）

- **代码与候选身份**：
  - 唯一工作树：`D:/autostack/.wt/ui-146/auto-ui`，分支 `codex/plan-146-dev`，基线 `13dd5fc4b5077de5c3eef82302f54a0bca9754bb`，冻结提交 `4d1fad50dbff9bfcec3dcf4733d3bf690a83c216`（9 文件 `+1569/-50`，含窄规范增量 `docs/specs/runtime/ace-package-widgets.md`；树干净）。
  - 同组只读兄弟版本：`auto-lang @ 0d074d13ad28`、`auto-os @ 8cef8678f04b`、`auto-man @ fa216c277b89`、`auto-web @ 5d974063ba0d`、`auto-down @ ab065c6aa387`（全部 clean）。
  - 盖章候选（`D:/autostack/plan-artifacts/auto-ui/plan-146/candidate/ace-candidate.json`，sha256 `195b5cde49bb7275`）：`auto-ui-tool.exe` blake3 `bf5f5203587e766abb6e666b41a0b21f93d6aea82c2a1c0644c38d1bfd0dfe5e`、`ui-desktop.exe` blake3 `c3e357c19971f8c6619f8de091bc777ab9ed5ec8bc99fc5aba3bc7a24bfbb37b`、`auto.exe` blake3 `b0af384614e155191046a1f8acc78104d441e0ad5285da75a21b93cbaa877b9e`。
  - 证据收据索引（本地暂存，合入时随清理规则收敛）：`t01-freeze.json` (`c134ee1d7a6b4b8b`)、`pre-fix-v01-baseline.json` (`0bf5947bd31f2d75`)、`post-fix-v01-v03-final.json` (`d889f16832c87ed7`)、`v04-desktop-results.json` (`cfe0e0dc7baeed08`)。

- **Work 责任 AC 收口**：
  - `AC-01`（PASS）：V-01 修前/修后对照与负控全过——修前 `pre-fix-auto-ui-tool.exe` 上 5 个原入口与 `V01_back_only` 全部报错落单文件车道（`ace node desktop lane:`，`topo=False`）、`V01_photo_only` 误走单文件（`topo=False`，`pkg_act=False`）；修后 `V01_back_only` 在 `merged`（零 TCP）与 `split`（真实回环）均进入 `lane=package`（`reasons=["back_api"]`）、19 帧实绘并执行 `ping().await -> answer=42`；`V01_photo_only` 在 `merged` 走 `lane=package`（`reasons=["photo_root"]`、`photo=True`、16 帧、`pkg_st=[[["count",0]]]`），在 `split` 因缺后端具名拒；`V01_single_control` 保持 `lane=single_file`（16 帧、`rc=0`）。V-02 拓扑/照片登记/空图库/越界拒/文件授权/Drop 回收后再启恢复全过。
  - `AC-02`（PASS）：V-03 五行均证实“误派单文件车道”本缺陷关闭，全部进入包准备并到达 `NodeDesktopBridge::load_app`；五项均遇独立包面编译/词法首错，逐行单列原/新诊断、最小复现、owner、真实窗留待口径与重跑入口（见下表）。
  - `AC-03`（PASS）：V-04 经正式 `scripts/desktop.ps1 -Track iced -CandidateDir` 跑通两只覆盖本次分流变更的单前端包（`v01-back-only` + `v01-photo-only`）真窗/真子进程/停靠/单实例激活/关闭回收/重开代际 2（`pass=true`、`elapsed=6.728s`，PID `10312`/`38620`/`57524` 逐一关联 `AUTO_UI_ACE_ENTRY_TRACE`，确认 `v01-back-only` `photo_reg=False`、`v01-photo-only` `photo_reg=True`）及 3 组负控（篡改候选清单、坏拓扑 `carrier-pigeon`、损坏 `pac.at`），均具名失败、无 `launch_app(inproc)` 回退、零孤儿进程。V-05 全部受影响回归全绿。
  - 开放合同内 findings：0；未决合同决策：0；待办阶段门：`T-06`（review，AC-04）与 `T-07`（merge，AC-05，含落主与向 OS-064 回填版本/五项收据）。

- **V-03 五个原产品入口交接表（同版候选 `bf5f5203587e766a` @ `4d1fad50dbff`，`merged` 与 `split` 均实测）**：

| App | 冻结源/包身份（sha256 前16） | 修前单文件首错 | 修后包分流、服务准备与已达阶段 | 新独立首错与最小复现 | 责任方、真实窗状态与恢复重跑入口 |
|---|---|---|---|---|---|
| **A04 · `auto-term`** | clone `ed991dd1` / gitlink `6eb4613b`；`app.at` `f8ae8b9b047cb96c`、`pac.at` `60578399a299428b`、`api.at` `8023b8540697a7a1` | `ace node desktop lane: source.unsupported: use is not part of this source profile` | `lane=package`、`reasons=["back_api"]`、`merged`/`split` 均通过拓扑准备进入 `load_app`（`photo_reg=False`） | `ace node desktop app lane: source.syntax: expected fn, found widget`；最小复现：`auto-term/app/src/front/app.at:26-33` 裸模块导入 `use back.api` + `widget App` | `auto-lang` (`ace-core`) / `auto-ui-runtime` (`ace_source_prep`/`ace_back_api`)；真实窗与双终端 PTY 业务留待 OS-064 `B-A04`。重跑：`AUTO_UI_ENGINE=ace auto-ui-tool.exe --internal-vm-exec-ace D:/autostack/auto-term/app/src/front/app.at` |
| **A22 · `029-photo-gallery`** | clone=gitlink `7ce8bd25`；`app.at` `f790245058323ec9`、`pac.at` `fa5975413e79ef25`（含 `photo_root: ""`）、`api.at` `b320055020c01826` | `ace node desktop lane: verify.local-type: local l0 has text type str...` | `lane=package`、`reasons=["back_api","photo_root"]`、`merged`/`split` 均通过拓扑准备并接线受检照片服务（`photo_reg=True`，`app_id=checked-desktop`）进入 `load_app` | `ace node desktop app lane: source.undefined: app::app:444:43: no local named Storage in scope`；最小复现：`auto-photos/src/front/app.at:444` 大写 `Storage.get("photo-gallery.favs")` | `auto-lang` (`ace-core`) / `auto-ui-runtime` (`ace_source_prep` 存储归一) 或 OS-064 `B-A22-I`；真实窗与相册/缩放/坏图恢复留待 OS-064 `B-A22`。重跑：`AUTO_UI_ENGINE=ace AUTO_PHOTO_ROOT=<dir> auto-ui-tool.exe --internal-vm-exec-ace D:/autostack/auto-photos/src/front/app.at` |
| **A23 · `031-paint`** | clone=gitlink `c49ef417`；`app.at` `b2b68debded1989f`、`pac.at` `d6e0f9fe746ba194`、`api.at` `d9a6f777c1958057` | `ace node desktop lane: source.age.structure: expected spacer at the declared bare-tag slot` | `lane=package`、`reasons=["back_api"]`、`merged`/`split` 均通过拓扑准备进入 `load_app`（`photo_reg=False`） | `ace node desktop app lane: source.undefined: app::app:247:20: no local named self in scope`；最小复现：`auto-paint/src/front/app.at:247` `while` 内 `if .palette[k] == .cur`（与 OS-064 A21 同桶） | `auto-lang` (`ace-core` 包面 lowering/checker)；真实窗与像素绘制/撤销/保存/导出留待 OS-064 `B-A23`（2D AC/A2R 扩展格按需消 `auto-ui/103`）。重跑：`AUTO_UI_ENGINE=ace auto-ui-tool.exe --internal-vm-exec-ace D:/autostack/auto-paint/src/front/app.at` |
| **A26 · `027-file-manager`** | clone=gitlink `e58488df`；`app.at` `d27ce0dddad41243`、`pac.at` `522a5693c7caaf21`、`api.at` `45bfbbb4e924482a` | `ace node desktop lane: source.age.slot: expected node at the declared node slot` | `lane=package`、`reasons=["back_api"]`、`merged`/`split` 均通过拓扑准备并授出 `file-manager` 文件访问门（`file_access_granted=True`）进入 `load_app` | `ace node desktop app lane: text.invalid-escape: escape \u expects {`；最小复现：`auto-explorer/src/front/app.at:1250` `if ch == "\u001f" {`（与 OS-064 A10 同桶） | `auto-lang` (`ace-core` 词法) 或 OS-064 `B-A26-I`（后续原生目录 provider 按需消 `auto-lang/1190`）；真实窗与文件读写/越权拒绝留待 OS-064 `B-A26`。重跑：`AUTO_UI_ENGINE=ace AUTO_FILE_MANAGER_ROOT=<dir> auto-ui-tool.exe --internal-vm-exec-ace D:/autostack/auto-explorer/src/front/app.at` |
| **A27 · `024-charts`** | clone=gitlink `64c9db54`；`app.at` `f8ec84bc25d11707`、`pac.at` `e07054654b9883fd`、`api.at` `660bac7ccc97857b` | `ace node desktop lane: source.syntax: expected fn, found design` | `lane=package`、`reasons=["back_api"]`、`merged`/`split` 均通过拓扑准备进入 `load_app`（`photo_reg=False`） | `ace node desktop app lane: source.syntax: expected fn, found design`；最小复现：`auto-charts/src/front/app.at:26-29` 模块顶层（`widget App` 外）`design { theme: "Auto" mode: "light" }` | `auto-lang` (`ace-core`) / `auto-ui-runtime` (`ace_source_prep` 顶层 `design` 处理) 或 OS-064 `B-A27-I`；真实窗与 CSV/系列切换/SVG 导出留待 OS-064 `B-A27`。重跑：`AUTO_UI_ENGINE=ace auto-ui-tool.exe --internal-vm-exec-ace D:/autostack/auto-charts/src/front/app.at` |

- **本会话实测模块与耗时表（`test-discipline.md`）**：

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|
| `cargo test --locked --offline -p auto-ui-tools --features ace-vue --lib run_vm:: -- --test-threads=1` | 13 passed, 0 failed, 0 ignored (252 filtered out) | 22.84s (inc. compile) | included | 1.59s | included | 24.43s |
| `cargo test --locked --offline -p auto-ui-tools --lib run_vm:: -- --test-threads=1` (default features) | 7 passed, 0 failed, 0 ignored (251 filtered out) | 12.69s (inc. compile) | included | 0.20s | included | 12.89s |
| V-01/V-03 CLI replay (`candidate/auto-ui-tool.exe --internal-vm-exec-ace`, 15 runs: 5 controls + 5 apps × merged/split) | 15/15 matched contract (4 rc=0 controls, 1 expected split refusal, 10 package-lane 5-app replays reaching `load_app`) | 12.55s (rebuild+stamp) | n/a | 11.46s | included | 24.01s |
| V-04 `run_v04.py` (`scripts/desktop.ps1 -Track iced -CandidateDir`, positive + 3 negative controls) | 4/4 passed (`pass=true`, 3 PIDs correlated, 3 negative refusals, 0 orphans) | reused stamped candidate | n/a | 19.43s (6.73+3.91+4.39+4.41) | included (orphan check) | 19.43s |
| `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge --test plan1135_photo_window -- --test-threads=1` | 2 passed, 0 failed, 0 ignored | 96.52s (`--no-run`) | included | 2.11s (inner 1.07s) | included | 98.63s |
| `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge --test plan116_av_app_host -- --test-threads=1` | 5 passed, 0 failed, 0 ignored | 9.33s (`ace_node_desktop_window --prep-only` + `--no-run`) | included | 1.86s (inner 0.60s) | included | 11.19s |
| `AUTO_OS_ACE_DESKTOP_E2E=1 cargo test --locked --offline -p os-desktop --test ace_desktop -- --test-threads=1` | 5 passed, 0 failed, 0 ignored | 1.36s (`--no-run` + re-stamp) | included | 27.64s (inner 26.84s) | included (0 orphans) | 29.00s |

  资源等待注记：运行前已检机位占用（观察到并行外仓 `lang-1194`/`lang-1195`/`lang-1068`/`lang-1190` 独立构建，累计有界等待 30s；运行 `ace_desktop` 前核实无活动 GUI 窗进程）。所有构建均使用 debug/dev 增量档，测试体内零隐式编译。

- **本计划新增测试用例与 `<=10.000s` 门表（冻结二进制 `auto_ui_tools` `--features ace-vue`）**：

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
|---|---|---|---|---|
| `run_vm::plan146_package_entry_tests::plan146_single_front_with_backend_routes_to_package_lane` | 单前端 + `src/back/api.at`、子目录根 `app/`、外置 `back: { project }` 均入包车道；仅嵌套 `src/front/components/*.at` 无后端不靠递归计数误判 | dev/debug (`ace-vue`) | 0.189s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_single_front_with_photo_root_routes_to_package_lane` | 仅 `pac.at` 声明 `photo_root: ""` 或相对路径 `"photos"` 均入包车道；独立单文件、裸文件、多单元及父包外 `scratch/standalone.at` 保持正确分流 | dev/debug (`ace-vue`) | 0.171s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_invalid_manifest_and_photo_paths_are_named_refusals` | 损坏 `pac.at`、非字符串 `photo_root`（`123`/`true`/`["a"]`）、`..` 越界、普通文件路径、缺失外置 `api.at` 均具名拒绝 | dev/debug (`ace-vue`) | 0.171s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_topology_merged_zero_tcp_split_loopback_photo_and_cleanup` | 同包核 `merged` 零 TCP（空目录诚实空图库、实图+`AUTO_HTTP_BASE` 同源前缀、`/api/ping`->42、Drop 卸载）与 `split` 真实回环（`/api/ping`+`/api/photos/window`+同身份 PNG 字节、Drop 摘除返回 404 及再启恢复） | dev/debug (`ace-vue`) | 0.251s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_photo_only_package_merged_works_and_split_refuses_cleanly` | 仅声明 `photo_root: "photos"`（无 `api.at`）包：`split` 具名拒且不留脏态；`merged` 零 TCP 照片会话实扫并保持 `dir=..` 400 拒绝、Drop 卸载 | dev/debug (`ace-vue`) | 0.140s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_file_manager_access_and_error_recovery` | `file-manager` 授权授予/空白根拒绝/非 `file-manager` 隔离；非照片清单应用忽略环境 `AUTO_PHOTO_ROOT`；照片应用遇非法 `AUTO_PHOTO_ROOT` 拒绝后恢复 | dev/debug (`ace-vue`) | 0.140s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_entry_trace_records_lane_topology_and_refusal` | `AUTO_UI_ACE_ENTRY_TRACE` 持久记录 `lane=package`、`reasons=["photo_root"]`、`route_decided` 与 `topology_failed` 错误 | dev/debug (`ace-vue`) | 0.123s | PASS (`<=10.000s`) |

`stage: work | plan_id: PLAN-146 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-146/auto-ui | branch: codex/plan-146-dev | base_commit: 13dd5fc4b5077de5c3eef82302f54a0bca9754bb | code_commit: 4d1fad50dbff9bfcec3dcf4733d3bf690a83c216 | dependency_revisions: auto-lang@0d074d13ad28,auto-os@8cef8678f04b,auto-man@fa216c277b89,auto-web@5d974063ba0d,auto-down@ab065c6aa387 | task_ids: T-01,T-02,T-03,T-04,T-05 | evidence: candidate(auto-ui-tool=bf5f5203587e766a,ui-desktop=c3e357c19971f8c6,auto=b0af384614e15519),run_vm(13/13 ace-vue,7/7 default,new<=0.251s),plan1135_photo_window(2/2),plan116_av_app_host(5/5),ace_desktop(5/5),v04(pass=true+3neg,0 orphans),v03(5/5 package-lane verified) | blockers: none | next_responsible_role: review`

`stage: goal | plan_id: PLAN-146 | plan_revision: r1 | round: 1 | from: drafting | to: work | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-146/auto-ui | commit: 4d1fad50dbff9bfcec3dcf4733d3bf690a83c216 | next: review`

### Final Review R1（2026-12-03，独立只读 subagent，verdict: `NEEDS_FIX`，0 P0 / 1 P1 / 3 P2）

- **复核基线与身份**：`D:/autostack/.wt/ui-146/auto-ui`（`codex/plan-146-dev` @ `4d1fad50dbff9bfcec3dcf4733d3bf690a83c216`，base `13dd5fc4b507`，clean）；5 个只读兄弟树全部 clean；零 legacy `specs.json` 写；`candidate/ace-candidate.json` 三产物 blake3 与盘上二进制逐字一致；Spec 增量 `docs/specs/runtime/ace-package-widgets.md` sha256 `ad9d0d255a46e117b1a7bc93381b9aca78e9b0f8692edaec38ed3658365ed46c`。
- **Findings（全部需修复并补永久回归）**：
  1. **F-01（P1）**：`crates/auto-ui-tools/src/run_vm.rs:110, 201-203` — `execute_vm_entry` 解析相对入口到 `plan.entry` 后，仍把原始相对 `entry`（如 `cwd=<pkg>/src/front` 下的 `app.at`）传给 `run_ace_node_desktop_app_entry_with_access`，导致 `load_app`/`ace_back_api::append_contract` 向上遍历止于空路径，实测报 `source.age.back-api: missing back/api.at`。修复：透传规范化后的绝对路径（剥除 Windows `\\?\` 扩展前缀以保下游兼容）并补相对路径回归。
  2. **F-02（P2）**：`crates/auto-ui-tools/src/run_vm.rs:422-458` — `validate_photo_root_path` 在 Windows 下对根相对/驱动器相对路径（`/nonexistent_escape`、`\\outside`、`C:rel`）的 `is_absolute()` 为 `false` 且 `joined.exists()` 仅检查已存在目标，实测 `photo_root: "/nonexistent_escape_plan146"` 绕过越界拒；同理不存在子路径挂在越界符号链接下亦会绕过。修复：`project_root.is_some()` 且 `!path.is_absolute()` 时拒绝 `Component::RootDir`/`Component::Prefix`，并沿最近已存在祖先做 `canonicalize().starts_with(&canon_root)` 校验。
  3. **F-03（P2）**：`crates/auto-ui-runtime/src/ui/ace_node_desktop/package_images.rs:31-55` — `PackageImages::new` 先查 `resolve_http_base_url("/")` 后查 `checked_back_split_base()`，环境存在 `AUTO_HTTP_BASE`/`AUTO_HTTP_PORT` 时会遮蔽 split 代理源；且 `checked_back_split_base()` 缺尾斜杠导致 `backend.join("api/...")` 丢掉 `checked-desktop` 段生成 `/apps/api/...`（404）。修复：优先取 `checked_back_split_base()` 并补尾斜杠 `/` 后解析，再回落 `resolve_http_base_url("/")`，补单测。
  4. **F-04（P2）**：`crates/auto-ui-tools/src/run_vm.rs:139, 164, 179` — `AUTO_UI_ACE_ENTRY_TRACE` 在 `access_failed`/`route_decided`/`topology_failed` 传入 `matches!(plan.photo_root, PhotoRootDecl::Declared(_))` 作为 `photo_registered`，导致拓扑失败未登记照片时也输出 `photo_registered: true`。修复：前置/失败阶段恒写 `false`，仅拓扑成功后使用 `topology_guard.photo_registered()`。
- **AC 复核映射**：`AC-01: partial`（受 F-01/F-02/F-03 阻塞）；`AC-02: pass`（独立重放 A04/A22/A26 与 5 处源码行号/gitlink 全吻合）；`AC-03: pass`（独立核 V-04 PID 关联与 3 组负控无孤儿；V-05 `plan1135_photo_window`/`plan116_av_app_host`/`ace_desktop` 复用冻结证据）；`AC-04: fail`（因 F-01..F-04 返回 `needs_fix`）。
- **Review R1 实测模块与耗时（`test-discipline.md`，debug 缓存零重编，前置 30s 机位占检）**：
  - `cargo test --locked --offline -p auto-ui-tools --features ace-vue --lib run_vm:: -- --test-threads=1`：13 passed / 0 failed（prep 1.80s / tests 0.65s / total 3.068s）；7 条新增用例独立计时 `0.124s–0.236s`（全 `<=10.000s`）。
  - `cargo test --locked --offline -p auto-ui-tools --lib run_vm:: -- --test-threads=1`：7 passed / 0 failed（prep 0.76s / tests 0.20s / total 1.502s）。
  - 独立 CLI 抽验（`candidate/auto-ui-tool.exe` 6 次真 App + 10 次边界反例）：总耗时 11.79s，复现 F-01、F-02、F-04，scratch 已清。

`stage: review | review_scope: final | reviewer_identity/limitations: independent read-only subagent on shared tree D:/autostack/.wt/ui-146/auto-ui | plan_id: PLAN-146 | plan_revision: r1 | outcome: needs_fix | worktree_path: D:/autostack/.wt/ui-146/auto-ui | branch: codex/plan-146-dev | reviewed_commit: 4d1fad50dbff9bfcec3dcf4733d3bf690a83c216 | base_commit: 13dd5fc4b5077de5c3eef82302f54a0bca9754bb | dependency_revisions: auto-lang@0d074d13ad28,auto-os@8cef8678f04b,auto-man@fa216c277b89,auto-web@5d974063ba0d,auto-down@ab065c6aa387 | spec_inputs: docs/specs/runtime/ace-package-widgets.md@ad9d0d255a46e117 | acceptance_results: AC-01=partial,AC-02=pass,AC-03=pass,AC-04=fail | pending_closeout_gates: T-07(merge,OS-064 handover,archive,cleanup) | findings: F-01(P1,run_vm.rs:110/201),F-02(P2,run_vm.rs:422-458),F-03(P2,package_images.rs:31-55),F-04(P2,run_vm.rs:139/164/179) | evidence: run_vm(13/13 ace-vue 3.068s,7/7 default 1.502s,new 0.124-0.236s),CLI spot-check(11.79s,repro F-01/F-02/F-04),V-04/V-05 reused | next: work`

`stage: goal | plan_id: PLAN-146 | plan_revision: r1 | round: 2 | from: execution_done | to: review | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-146/auto-ui | commit: 4d1fad50dbff9bfcec3dcf4733d3bf690a83c216 | next: work`

### Work Repair Cycle 1/3 收口记录（2026-12-03，冻结提交 `2d70b2d561264d4f3cde394395e03cd8726ad841`）

- **代码、Spec 与盖章候选身份**：
  - 冻结提交：`2d70b2d561264d4f3cde394395e03cd8726ad841`（基于 `4d1fad50dbff`，`codex/plan-146-dev`，3 文件 `+268/-57`，6 棵组树全部 clean）。
  - Spec 增量：`docs/specs/runtime/ace-package-widgets.md`（sha256 `ec8335396dcded73`）。
  - 新盖章候选（`candidate/ace-candidate.json`，sha256 `052a1f3252012ed9`）：`auto-ui-tool.exe` blake3 `e7f9dc5fbba4fdb2b592aed37e334aaf35e0ba3e28339cdcb6d846310f4b4a0a`、`ui-desktop.exe` blake3 `c3e357c19971f8c6619f8de091bc777ab9ed5ec8bc99fc5aba3bc7a24bfbb37b`、`auto.exe` blake3 `b0af384614e155191046a1f8acc78104d441e0ad5285da75a21b93cbaa877b9e`。
  - V-04 刷新收据：`v04-desktop-results.json`（sha256 `730f9a14ad6ef14b`）。

- **Findings 闭合矩阵（不变量级闭合）**：

| Finding | Invariant | Affected paths/states | Fix & permanent cases | Current results | Remaining gap |
|---|---|---|---|---|---|
| **F-01 (P1)** | 相对入口解析后全下游消费者（`desktop_file_manager_access`、`load_app`、单源入口、trace）共享同一规范化绝对路径（无 Windows `\\?\` 扩展前缀） | `cwd=<pkg>/src/front` 传 `app.at`、`cwd=<pkg>/src` 传 `front/app.at`、`run_ace_node_desktop_app_entry_with_access` 与 `run_ace_node_desktop_entry_with_access` | `run_vm.rs`: `strip_windows_verbatim_prefix` + 全下游透传 `plan.entry`；永久回归追加于 `plan146_entry_trace_records_lane_topology_and_refusal` | 单测 PASS (`0.123s`)；实机重放 `cwd=v01_back_only/src/front` + `app.at`：`merged` (`rc=0`, 19 帧, `answer=42`) & `split` (`rc=0`, 19 帧, `answer=42`) 全过 | 无 |
| **F-02 (P2)** | `photo_root` 拒绝一切非干净相对/非完整绝对的逃逸（Windows `/x`、`\x`、`C:rel`）及挂在越界符号链接或普通文件之下的不存在子路径，同时保留合法不存在工程内子目录的诚实空图库语义 | `pac.at` 与 `AUTO_PHOTO_ROOT` 路径校验（存在目录、不存在子目录、普通文件下子路径、Windows 根相对/驱动器相对、符号链接祖先） | `run_vm.rs`: `validate_photo_root_path` 拒 `!is_absolute()` 下的 `RootDir`/`Prefix` 并沿最深已存在祖先做 `is_dir` + `canonicalize().starts_with(&canon_root)`；永久回归追加于 `plan146_invalid_manifest_and_photo_paths_are_named_refusals` | 单测 PASS (`0.263s`)；实机重放 `photo_root: "/nonexistent_escape_plan146"`：`rc=1`、`lane=refused`、`stage=plan_failed` | 无 |
| **F-03 (P2)** | `split` 拓扑的 `AUTO_UI_CHECKED_BACK_SPLIT` 优先于环境 `AUTO_HTTP_BASE`/`AUTO_HTTP_PORT`，且补尾 `/` 保留 `/apps/checked-desktop/` 前缀；跨源仍拒 | `PackageImages::new` & `PackageImages::http_url` 在 `split`（含环境残留）与 `merged` 回落态 | `package_images.rs`: 先解析 `checked_back_split_base()`（补尾 `/`）再回落 `resolve_http_base_url("/")`；新增 `plan146_package_images_tests::split_base_takes_precedence_and_preserves_app_prefix_on_relative_api` | 单测 PASS (`0.092s`) | 无 |
| **F-04 (P2)** | `AUTO_UI_ACE_ENTRY_TRACE` 仅在拓扑准备实际成功登记照片后输出 `photo_registered: true` 与 `photo_app_id: "checked-desktop"` | `access_failed`、`route_decided`、`topology_failed` vs `loader_entered`/`completed`/`failed` | `run_vm.rs`: 前置与失败阶段恒传 `false`；断言追加于 `plan146_entry_trace_records_lane_topology_and_refusal` | 单测 PASS (`0.123s`)；实机重放 `V01_photo_only` + `split`：`route_decided` 与 `topology_failed` 均 `photo_registered=false`、`photo_app_id=null` | 无 |

- **本轮（Repair Cycle 1/3）实测模块与耗时表（`test-discipline.md`）**：

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|
| `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge --lib package_images::plan146_package_images_tests -- --test-threads=1` | 1 passed, 0 failed, 0 ignored (3126 filtered out) | 78.92s (inc. compile) | included | 0.00s (isolated bin 0.092s) | included | 78.92s |
| `cargo test --locked --offline -p auto-ui-tools --features ace-vue --lib run_vm:: -- --test-threads=1` | 13 passed, 0 failed, 0 ignored (252 filtered out) | 30.15s (inc. compile) | included | 1.24s | included | 31.39s |
| `cargo test --locked --offline -p auto-ui-tools --lib run_vm:: -- --test-threads=1` (default) | 7 passed, 0 failed, 0 ignored (251 filtered out) | 8.73s (inc. compile) | included | 0.29s | included | 9.02s |
| Live F-01/F-02/F-04 CLI counterexample replays (`candidate/auto-ui-tool.exe`, 4 runs) | 4/4 closed (F-01 merged+split `rc=0` `answer=42`, F-02 `plan_failed`, F-04 `photo_registered=false`) | 25.68s (rebuild `auto-ui-tool`+`ui-desktop` & stamp) | n/a | 3.70s | included | 29.38s |
| V-04 `run_v04.py` (`scripts/desktop.ps1 -Track iced -CandidateDir`, positive + 3 neg controls on new candidate) | 4/4 passed (`pass=true`, PIDs `21864`/`28124`/`51248` correlated, 3 neg refusals, 0 orphans) | reused new candidate | n/a | 20.19s (6.92+4.12+4.54+4.61) | included (0 orphans) | 20.19s |
| Reused unchanged evidence (from `4d1fad50dbff`, unaffected by R1 fixes) | `plan1135_photo_window` (2/2), `plan116_av_app_host` (5/5), `os-desktop --test ace_desktop` (5/5), V-03 5-app absolute-entry replays (5/5) | reused | n/a | n/a | n/a | n/a |

- **全量 8 条本计划新增用例 `<=10.000s` 门表（冻结修复提交 `2d70b2d56126`，dev/debug）**：

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
|---|---|---|---|---|
| `run_vm::plan146_package_entry_tests::plan146_single_front_with_backend_routes_to_package_lane` | 单前端 + `src/back/api.at`、子目录根 `app/`、外置 `back: { project }` 入包车道；嵌套 `components/*.at` 不靠递归计数误判 | dev/debug (`ace-vue`) | 0.234s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_single_front_with_photo_root_routes_to_package_lane` | `photo_root: ""` / `"photos"` 入包车道；单文件/裸文件/多单元/`scratch/standalone.at` 保持对照 | dev/debug (`ace-vue`) | 0.156s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_invalid_manifest_and_photo_paths_are_named_refusals` | 损坏 `pac.at`、非字符串 `photo_root`、`..`、文件及文件下子路径、Windows 根相对/驱动器相对越界（F-02）、缺外置 `api.at` 均具名拒；合法不存在子目录放行 | dev/debug (`ace-vue`) | 0.263s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_topology_merged_zero_tcp_split_loopback_photo_and_cleanup` | `merged` 零 TCP（空库、实图+`AUTO_HTTP_BASE`、`/api/ping`->42、Drop 卸载）与 `split` 真实回环（`/api/ping`+`/api/photos/window`+PNG 字节、Drop 404 及重启恢复） | dev/debug (`ace-vue`) | 0.280s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_photo_only_package_merged_works_and_split_refuses_cleanly` | 仅照片根包：`split` 缺后端具名拒且无脏态；`merged` 零 TCP 照片会话实扫并保持 `dir=..` 400 拒绝、Drop 卸载 | dev/debug (`ace-vue`) | 0.139s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_file_manager_access_and_error_recovery` | `file-manager` 授权/空白拒/跨应用隔离；非照片清单忽略 `AUTO_PHOTO_ROOT`；照片应用遇非法 `AUTO_PHOTO_ROOT` 拒后恢复 | dev/debug (`ace-vue`) | 0.139s | PASS (`<=10.000s`) |
| `run_vm::plan146_package_entry_tests::plan146_entry_trace_records_lane_topology_and_refusal` | trace 记录 `route_decided`/`topology_failed` 且前置/失败阶段 `photo_registered=false`（F-04）；`src/front` 相对 `app.at` 解析为无 `\\?\` 绝对路径并可回溯 `src/back/api.at`（F-01） | dev/debug (`ace-vue`) | 0.123s | PASS (`<=10.000s`) |
| `ui::ace_node_desktop::package_images::plan146_package_images_tests::split_base_takes_precedence_and_preserves_app_prefix_on_relative_api` | `PackageImages` 在 `split` 下优先于环境 `AUTO_HTTP_BASE`/`AUTO_HTTP_PORT`、相对 `/api/...` 保留 `/apps/checked-desktop/`、跨源拒、清 split 后回落 `AUTO_HTTP_BASE`（F-03） | dev/debug (`ace-bridge`) | 0.092s | PASS (`<=10.000s`) |

`stage: work | plan_id: PLAN-146 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-146/auto-ui | branch: codex/plan-146-dev | base_commit: 13dd5fc4b5077de5c3eef82302f54a0bca9754bb | code_commit: 2d70b2d561264d4f3cde394395e03cd8726ad841 | dependency_revisions: auto-lang@0d074d13ad28,auto-os@8cef8678f04b,auto-man@fa216c277b89,auto-web@5d974063ba0d,auto-down@ab065c6aa387 | task_ids: T-02,T-05 | evidence: closed F-01..F-04,candidate(auto-ui-tool=e7f9dc5fbba4fdb2,ui-desktop=c3e357c19971f8c6,auto=b0af384614e15519),run_vm(13/13 ace-vue,7/7 default),package_images(1/1),8 new cases 0.092-0.280s,F-01/F-02/F-04 live replays PASS,V-04(pass=true+3neg,0 orphans),V-03/V-05 unaffected reused | blockers: none | next_responsible_role: review`

`stage: goal | plan_id: PLAN-146 | plan_revision: r1 | round: 3 | from: executing | to: work | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-146/auto-ui | commit: 2d70b2d561264d4f3cde394395e03cd8726ad841 | next: review`

### Final Review R2（2026-12-03，独立只读 subagent，verdict: `PASS`，0 P0 / 0 P1 / 0 P2）

- **复核基线**：`D:/autostack/.wt/ui-146/auto-ui`（`codex/plan-146-dev` @ `2d70b2d561264d4f3cde394395e03cd8726ad841`，base `13dd5fc4b507`，R1 提交 `4d1fad50dbff`；clean）；5 个只读兄弟树全部 clean；`13dd5fc4b507..2d70b2d56126` 零 legacy `specs.json` 写；候选清单两处（`candidate/` 与 `build/target/debug/`）一致（sha256 `052a1f3252012ed9e0f6…`），独立 blake3 逐字吻合；Spec 增量 sha256 `ec8335396dcded731a71ecd8daeb56a600bf36515414cd7287cc4c922446e9c1`，逐句对齐代码。
- **R1 findings 闭合核验**：
  - `F-01`（P1）**CLOSED**：`resolve_entry_path` + `strip_windows_verbatim_prefix`（保留 `\\?\UNC\`）统一向 `desktop_file_manager_access`、两条 loader 入口及全部 trace 调用透传 `resolved_entry`；三种相对 cwd 实机重放（`src/front`+`app.at`、`src`+`front/app.at`、包根+`src/front/app.at`）均 `rc=0`、`answer=42`、trace 为无 `\\?\` 绝对路径。
  - `F-02`（P2）**CLOSED**：拒绝 `!is_absolute()` 下 `RootDir`/`Prefix`、最深已存在祖先须为目录并 `starts_with(canon_root)`；`pac.at` 与 `AUTO_PHOTO_ROOT` 的 `/nonexistent_escape`、`C:rel` 及目录联接 `esc_link/nonexistent_child` 均 `rc=1`、`photo_registered=false`；合法不存在工程内子目录与完整绝对目录放行。
  - `F-03`（P2）**CLOSED**：`checked_back_split_base()` 优先（补尾 `/`），保留 `/apps/checked-desktop/`，split 下拒环境源与外源，清 split 后回落。
  - `F-04`（P2）**CLOSED**：`plan_failed`/`access_failed`/`route_decided`/`topology_failed` 恒 `photo_registered=false`、`photo_app_id=null`；A22 抽验 `route_decided=false` → `loader_entered=true/checked-desktop`。
- **AC 映射**：`AC-01=pass`、`AC-02=pass`（新候选抽验 A22 merged/split 语义不变）、`AC-03=pass`（V-04 刷新收据 `730f9a14ad6ef14b` PID 关联/0 孤儿；V-05 未改面证据复用）、`AC-04=pass`。新发现：无。隐式日测编译：0。
- **Review R2 实测耗时（`test-discipline.md`；前置机位占检，观察 `lang-1188` 外部构建并有界等待 50s；三次 cargo 均命中 warm debug 二进制零编译）**：

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|
| `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge --lib package_images::plan146_package_images_tests -- --test-threads=1` | 1 passed, 0 failed, 0 ignored (3126 filtered out) | 1.83s (cache hit) | included | 0.02s | included | 2.024s |
| `cargo test --locked --offline -p auto-ui-tools --features ace-vue --lib run_vm:: -- --test-threads=1` | 13 passed, 0 failed, 0 ignored (252 filtered out) | 0.90s (cache hit) | included | 0.95s | included | 2.031s |
| `cargo test --locked --offline -p auto-ui-tools --lib run_vm:: -- --test-threads=1` (default) | 7 passed, 0 failed, 0 ignored (251 filtered out) | 0.80s (cache hit) | included | 0.44s | included | 1.453s |
| 8 条新增用例独立隔离计时（`--exact --test-threads=1`） | 8 passed, 0 failed | warm 预编二进制 | included | 1.217s（8 次串行合计） | included | 1.217s |
| 独立实机 CLI 重放（3×F-01 相对 cwd、5×F-02 pac/env/联接越界、1×F-04、2×A22 merged+split） | 11/11 匹配合同 | 预盖章候选 | n/a | 7.630s | scratch 已删、0 孤儿 | 7.630s |
| 复用冻结证据 | `plan1135_photo_window` 2/2、`plan116_av_app_host` 5/5、`ace_desktop` 5/5、V-03 五项绝对路径重放 5/5、V-04 刷新收据 | reused | n/a | n/a | n/a | n/a |

- **独立 8 用例计时**：`…backend_routes…` 0.109s、`…photo_root_routes…` 0.144s、`…named_refusals` 0.251s、`…topology_merged_zero_tcp…` 0.223s、`…photo_only…` 0.144s、`…file_manager_access…` 0.143s、`…entry_trace…` 0.126s、`…split_base_takes_precedence…` 0.077s（全部 `<=10.000s`）。

`stage: review | review_scope: final | reviewer_identity/limitations: independent read-only subagent on shared tree D:/autostack/.wt/ui-146/auto-ui | plan_id: PLAN-146 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-146/auto-ui | branch: codex/plan-146-dev | reviewed_commit: 2d70b2d561264d4f3cde394395e03cd8726ad841 | base_commit: 13dd5fc4b5077de5c3eef82302f54a0bca9754bb | dependency_revisions: auto-lang@0d074d13ad28,auto-os@8cef8678f04b,auto-man@fa216c277b89,auto-web@5d974063ba0d,auto-down@ab065c6aa387 | spec_inputs: docs/specs/runtime/ace-package-widgets.md@ec8335396dcded73 | acceptance_results: AC-01=pass,AC-02=pass,AC-03=pass,AC-04=pass | pending_closeout_gates: T-07(merge,OS-064 handover,archive,cleanup) | findings: none (F-01..F-04 closed; 0 P0 / 0 P1 / 0 P2) | evidence: candidate_blake3(auto-ui-tool=e7f9dc5fbba4fdb2,ui-desktop=c3e357c19971f8c6,auto=b0af384614e15519),package_images(1/1 2.024s),run_vm(13/13 ace-vue 2.031s,7/7 default 1.453s),8 new cases 0.077-0.251s,11 live CLI replays PASS (7.630s),v04(730f9a14ad6ef14b,pass=true,0 orphans),V-03/V-05 reused | next: merge`

`stage: goal | plan_id: PLAN-146 | plan_revision: r1 | round: 4 | from: execution_done | to: review | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-146/auto-ui | commit: 2d70b2d561264d4f3cde394395e03cd8726ad841 | next: merge`

### Merge & Consolidation Record（2026-12-03，`PLAN-146:r1`，`completion_kind: delivered`）

- **Checkpoints（归档阶段检查点）**：
  - `prepared`: Final Review R2 `PASS` 基线 `2d70b2d561264d4f3cde394395e03cd8726ad841`（`codex/plan-146-dev`，base `13dd5fc4b5077de5c3eef82302f54a0bca9754bb`；6 棵组树 clean 且 `wt-guard.ps1` 6/6 clean；零 legacy `specs.json` 写）。因 `auto-ui master` 期间前移 11 提交至 `ed7f92016097dc1cfff718b269976eac9ee12095`（与本计划 9 文件零重叠），于工作树变基至 `ed7f9201`：`4d1fad50dbff → ae885ac83849f33a8be99d0b8f193dcf81ba718c`、`2d70b2d56126 → 5306915b5c427fa1c3d92c0d02157832fb981f61`；`git range-diff 13dd5fc4..2d70b2d5 ed7f9201..5306915b` 两条均 `=`（100% 补丁等价）。
  - `landed`: 在主检出仓 `D:/autostack/auto-ui` 执行 `git merge --ff-only codex/plan-146-dev`，`master` 线性快进至交付提交 `5306915b5c427fa1c3d92c0d02157832fb981f61`（零合并提交，保留主检出无关预存 WIP）。变基后于同组工作树（精确对齐 `5306915b`）复跑 3 组受影响单元测试全绿（见下表）。
  - `canonical_verified`: `docs/specs/runtime/ace-package-widgets.md` 已随 `5306915b` 落主，实测 sha256 `ec8335396dcded731a71ecd8daeb56a600bf36515414cd7287cc4c922446e9c1` 与复审冻结版逐字节一致；已增补 `docs/specs/README.md` 索引条目；零 legacy `specs.json` 写入。
  - `os064_backfilled`: 已向 `D:/autostack/auto-os/docs/plans/064-ace-desktop-and-app-migration-batches.md` 回填落主提交 `5306915b`、规范 sha256、依赖组与盖章候选身份（`e7f9dc5fbba4fdb2`/`c3e357c19971f8c6`/`b0af384614e15519`）、V-04 桌面正负控结论、五项原入口收据与逐项恢复条件，并将 r9 对 PLAN-146 的 4 处链接指向 `archived/146-os064-ace-desktop-package-entry.md`（保留 `auto-os` 主检出既有未提交 r9 WIP 由 OS-064 自行提交）。
  - `archived`: 本文件已移至 `docs/plans/archived/146-os064-ace-desktop-package-entry.md`，全部相对链接重基并验证存在，更新 `docs/plans/README.md` 与 `docs/specs/README.md` 索引并提交至 `master`。
  - `cleaned`: `ok`（全部 6 棵工作树 `D:/autostack/.wt/ui-146/{auto-ui,auto-lang,auto-os,auto-man,auto-web,auto-down}` 确认 clean、零未落主提交且移除前即席 `pwsh -NoProfile -File D:/autostack/wt-guard.ps1` 6/6 clean → 全部移除；删除已合入分支 `codex/plan-146-dev`；移除空组目录 `D:/autostack/.wt/ui-146/`；`D:/autostack/plan-artifacts/auto-ui/plan-146/` 经 `wt-guard.ps1` clean 后整目录删除（42,887 文件 / 34,268,014,970 字节 / 32.68 GiB，无持有），并刷新 `D:/autostack/plan-artifacts/.retention/policy.json`）。
- **Merge 阶段实测与复用表（`test-discipline.md`；合入阶段无新增用例；运行前机位占检空闲等待 0s；dev/debug 增量档，未触发 release 构建）**：

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|
| Post-rebase smoke (`5306915b`): `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge --lib package_images::plan146_package_images_tests -- --test-threads=1` | 1 passed, 0 failed, 0 ignored (3126 filtered out) | 174.85s (inc. recompile after rebase over `ed7f9201`) | included | 0.00s | included | 174.857s |
| Post-rebase smoke (`5306915b`): `cargo test --locked --offline -p auto-ui-tools --features ace-vue --lib run_vm:: -- --test-threads=1` | 13 passed, 0 failed, 0 ignored (252 filtered out) | 95.57s (inc. recompile) | included | 0.78s | included | 96.354s |
| Post-rebase smoke (`5306915b`): `cargo test --locked --offline -p auto-ui-tools --lib run_vm:: -- --test-threads=1` (default) | 7 passed, 0 failed, 0 ignored (251 filtered out) | 75.25s (inc. recompile) | included | 0.33s | included | 75.577s |
| Reused frozen R2 review evidence (`2d70b2d5`, `git range-diff` 100% equal to `5306915b`) | 8 new cases `0.077s–0.251s` (`<=10.000s`), 11 live CLI replays PASS (`7.630s`), V-04 `730f9a14ad6ef14b` (`pass=true`, 3 neg, 0 orphans), V-03 5-app replays 5/5, `plan1135_photo_window` 2/2, `plan116_av_app_host` 5/5, `ace_desktop` 5/5 | reused | n/a | n/a | n/a | n/a |

- **Deployment & batch-regression observations**：
  - `deployment_observation`: `D:/autostack/auto-ui/target/release/auto-ui-tool.exe` 与 `D:/autostack/auto-os/target/release/ui-desktop.exe` 均不存在，无预构建 release 产物需刷新；本次未触发任何隐式 `--release` 构建或生产重启。OS-064 恢复消费时按自身流程自 `auto-ui >= 5306915b` 构建并盖章候选。
  - `batch_regression_due_check`: `not due`（PLAN-146 属 `auto-ui`、编号非 10 的倍数且非 `auto-lang` 命名里程碑）。

`stage: merge (archive checkpoint) | key: PLAN-146:r1 | completion_kind: delivered | delivery_commit: 5306915b5c427fa1c3d92c0d02157832fb981f61 | rebased_from: 4d1fad50dbff->ae885ac83849,2d70b2d56126->5306915b5c42 (range-diff=equal) | canonical_specs: docs/specs/runtime/ace-package-widgets.md@sha256:ec8335396dcded731a71ecd8daeb56a600bf36515414cd7287cc4c922446e9c1 | archive_path: docs/plans/archived/146-os064-ace-desktop-package-entry.md | pre_cleanup_archive_commit: 124ff4a27ba1acf9dc3007eb06d2f8e4dc336639 | checkpoints: prepared=ok, landed=ok(--ff-only), canonical_verified=ok, os064_backfilled=ok, archived=ok, cleaned=pending`

`stage: merge | key: PLAN-146:r1 | outcome: pass | completion_kind: delivered | delivery_commit: 5306915b5c427fa1c3d92c0d02157832fb981f61 | pre_cleanup_archive_commit: 124ff4a27ba1acf9dc3007eb06d2f8e4dc336639 | archive_path: docs/plans/archived/146-os064-ace-desktop-package-entry.md | canonical_specs: docs/specs/runtime/ace-package-widgets.md@sha256:ec8335396dcded731a71ecd8daeb56a600bf36515414cd7287cc4c922446e9c1 | acceptance_results: AC-01=pass, AC-02=pass, AC-03=pass, AC-04=pass, AC-05=pass | checkpoints: prepared=ok, landed=ok(--ff-only), canonical_verified=ok, os064_backfilled=ok, archived=ok, cleaned=ok(wt-guard-clean-x6+6-worktrees-removed+branch-codex/plan-146-dev-deleted+empty-group-dir-removed+plan-artifacts/auto-ui/plan-146-deleted-42887files-34268014970bytes+policy.json-refreshed) | deployment_observation: no target/release binaries in auto-ui or auto-os; no implicit release build or desktop restart triggered | batch_regression_due_check: not due (auto-ui PLAN-146, non-multiple of 10, not auto-lang milestone) | next: done`

`stage: goal | plan_id: PLAN-146 | plan_revision: r1 | round: 5 | from: reviewed | to: merge | status: archived | outcome: pass | worktree: removed (D:/autostack/.wt/ui-146) | commit: 5306915b5c427fa1c3d92c0d02157832fb981f61 | next: done`

## 10. OS-064 消费

T-07 后由 OS-064 重钉同版候选，按进展逐项恢复 B-A04、B-A22、B-A23、B-A26、B-A27 的 I/V/R。某项新首错由对应 owner 补齐后才签该项产品收据。产品提交、发布、gitlink/manifest 切换、B-HOST 和 B-ASSEMBLY 的剩余验收继续归 OS-064。
