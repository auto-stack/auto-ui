---
plan_id: PLAN-131
status: drafting
feature_name: W1 AV 缺收据行补证
author: [ZCode]
created_at: 2026-11-26
updated_at: 2026-11-27
plan_revision: 2
current_step: 0
total_steps: 8
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-131 W1 AV 缺收据行补证（U 组后继计划）

## 0. 变更摘要

承接 [AutoLang PLAN-985](../../../auto-lang/docs/plans/985-ace-m2-certification.md) r36 W1 AV 收据对账的 D-985-W1-02：按 [1071 冻结分母](../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)，39 行在 AutoUI 104–126 的归档计划里找不到页级或例级 AV/Iced 收据。用户裁定（2026-11-26）：这些行全部留在 W1 分母，由本计划补收据并沉到 `m2-autoui.md` §14，不具名移出。当前为 r2，0/8，只做了规划，未实施。

**2026-11-27 r2 范围更新（待用户确认后开工）**。AutoLang PLAN-1146 阶段二合入后，用含全部修复的 `ace_node_desktop_window.exe`（auto-ui `10045cc1`）对 35 个示例做了默认入口装载普查（[PLAN-1146 §9 round 8](../../../auto-lang/docs/plans/1146-age-component-notes-015-av-replay.md)，债务 **D-985-W1-03**）：

- 6 例装载并渲染：001、004、014、024、031-image-viewer、038。
- 7 例编译与 MIR 通过、只差真实后端或准备好的 provider：015（接真实后端后已通过）、017、019、021、022、023、041。
- **22 例装载失败**：002、003、005、006、007、008、009、010、011、012、013、016、018、020、025、026、027、028、029、030、031-paint、032。

985 r36 把其中多数记为「有归档收据」，依据是归档计划文字。各计划登记的入口与准备步骤不同（`--source`、`--project`、`--back-origin` 加真实后端、先准备 provider），普查不等于收据失效；但 012、013、018、022 已用改动前的 master 二进制对照，首错相同，即早已不可复现。本计划因此增加一项职责：**对 22 例按各自登记的入口逐例重放核实**，能复现的补记当前结果，不能复现的由本计划修复或具名移交。这是本计划体量的主要不确定项——015 一例的修复用了 PLAN-1146 两阶段共十余处适配。

## 1. 目标

为下列 39 行各补一条归档交付的 AV/Iced 页级或例级收据（真实窗口或 `ace_node_desktop` 生产入口，独立预期、错误与关闭），并把 W1 行统一登记到 auto-lang `docs/specs/ace-migration/m2-autoui.md` §14，供 1097 取完整 W1 矩阵。

| 类别 | 数量 | 行 |
|---|---|---|
| 示例 | 2 | 003-converter、011-calculator |
| U02 Widgets 页 | 25 | form/select/combobox/radiogroup/checkbox/switch/datepicker/dialog/alertdialog/popover/sheet/drawer/hovercard/tooltip/dropdownmenu/contextmenu/menubar/tabs/card/avatar/badge/breadcrumb/alert/separator/skeleton |
| U03 Widgets 页 | 4 | calendar、sidebar、toast、sonner |
| U01 Widgets 页 | 3 | button、label、input |
| 未进 1071 冻结表的页 | 4 | aspectratio、textarea、toggle、togglegroup |
| 画廊首页 | 1 | index（2026-11-26 装载级回放退出 4：`source.age.structure: expected spacer at the declared bare-tag slot @719`） |

规范源为 `auto-os/widgets-gallery/src/front/pages/`（只读，不写）与 `auto-ui/examples/ui/`（原源零改动）。

非目标：015-notes（已由 [AutoLang PLAN-1146](../../../auto-lang/docs/plans/1146-age-component-notes-015-av-replay.md) 交付）；A2Vue 收据；已交的 33 个 Widgets 页。

r2 新增职责：对普查中装载失败的 22 个示例按各自登记的入口逐例重放核实（D-985-W1-03）。

## 2. 架构方案

沿 104–126 各计划的既有做法：按组逐页（例）跑受检 AGE 桌面入口，遇到共享的语法/语义缺口时记录最小复现并交 AutoLang 对应 owner，不在本计划里改语言仓的共享语义。收据格式沿 `m2-autoui.md` §14 现有的「W1 原入口 / 实窗接收结果」两列表。

## 3. 技术评审

入口与命令沿用 1071 §9 与 105 附录：`ace_node_desktop_window.exe --source <app.at|page.at> --evidence <json> --instances 1 --hold-ms 2000 --min-frames 1`，必要时 `--project`。独立预期取各页规范源自身的声明与 125/123 的逐页表写法。

## 4. 需求分析与背景调查

2026-11-26 用户授权立项。对账明细、每行的现有证据边界见 AutoLang PLAN-985 §5「W1 AV 收据对账」与 KNOWN-DEBT D-985-W1-02。

本轮观察 auto-ui HEAD `1e004fc3`。已知起点：

| 行 | 现状 |
|---|---|
| 003-converter | 980 §9 记「003/010=example_theme_migration（主题面，旧道）」；003 有 `double`×2 model 字段与 `math.round`（980 D-④-3 首切片保留具名拒绝） |
| 011-calculator | `use prog_util: syms`＋`math.*`/`auto.clipboard`；980 记「011-pdigit 子面未动」 |
| 画廊 index | 装载级回放退出 4（见上） |
| button、form | 装载级回放退出 0、errors 为空；未做交互 oracle，不构成收据 |
| 其余 34 页 | 未实跑。「无收据」不等于「不能跑」 |

## 5. 详细设计

- 分母表以 PLAN-985 §5 的 39 行为准，不增不减；用户若后续裁定移出某行，在本节记录，不改分母合计。
- 每行收据至少含：入口命令、源路径与哈希、交付提交、独立预期、实际结果（值/帧/错误/关闭）、具名差异。
- 共享缺口按「最小复现＋owner＋关闭条件」记入本计划 §10，并回填 D-985-W1-02；本计划不自行改 auto-lang。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-W1-ROWS | modify | auto-lang `docs/specs/ace-migration/m2-autoui.md` §14 | §14 只登记 1071/110/116/117/121/122 的 W1 行 → 39 行补入，104/105/106/107/108/111–115/118–120/123–125 的既有 W1 行一并沉入 | 1097 需要单一消费入口 | AC-02 |

拟分支 `codex/plan-131-w1-missing-rows`，工作树 `D:/autostack/.wt/ui-131/auto-ui`（需 auto-lang/auto-web/auto-down 兄弟树时同组补建）。

## 6. 测试设计

| Case | AC | 真实入口与输入 | 可区分的结果 |
|---|---|---|---|
| V-01 | AC-01 | 003、011 原样源经 `--source`/`--project` | 原值/事件轨迹/中文与非法输入/两实例隔离各有独立预期；被具名拒的输入零效果 |
| V-02 | AC-01 | 37 个 Widgets 页逐页经画廊外壳或 `--source` | 每页有自己的操作与读回（展开/选择/关闭/重开），不是只装载或只截图 |
| V-03 | AC-01 | 画廊 index 装载 | 退出 0、errors 为空，侧栏可进入目标页 |
| V-04 | AC-02 | `m2-autoui.md` §14 | 39 行齐；对账脚本按页名/例名逐行可命中 |

窗口回放单实例，错开其他窗口测试；AG 线只跑受影响文件。

## 7. 验收标准

| 编号 | 完成条件 |
|---|---|
| AC-01 | 39 行各有归档交付的 AV/Iced 页级或例级收据，原源零改动，独立预期可追溯 |
| AC-04 | 22 个已登记示例各有一行「按登记入口可复现／已修复／具名移出」的结论，985 §5 据此改准（D-985-W1-03 关闭） |
| AC-02 | W1 行沉入 `m2-autoui.md` §14，985 §5 对账表与 D-985-W1-02 同步关闭 |
| AC-03 | 同树冻结独立复审，实际窗口证据与交付提交绑定 |

## 8. 执行步骤

- [ ] **T-01｜work｜冻结 39 行的入口、独立预期与首阻断**。逐页（例）跑一次装载级回放，记录哪些能过、哪些被拒及诊断。
- [ ] **T-00｜work｜22 个已登记示例按登记入口重放核实（r2）**。逐例查归档计划登记的入口、准备步骤与后端要求，在当前 master 二进制上重放：能复现的补记当前结果；不能复现的按首阻断分组，给出「本计划修复／移交 AutoLang owner／改口径」的建议与体量估计，**先报用户裁定再动手修**。
- [ ] **T-02｜work｜U01 与 U02**：button/label/input/form 及 U02 的 25 页，加 003、011。
- [ ] **T-03｜work｜U03 余页与未归属页**：calendar/sidebar/toast/sonner、aspectratio/textarea/toggle/togglegroup。
- [ ] **T-04｜work｜画廊 index** 及共享缺口的最小复现与 owner 登记。
- [ ] **T-05｜work｜交互 oracle**：对已装载的行逐页补操作与读回。
- [ ] **T-06｜work｜规范沉淀**：W1 行写入 `m2-autoui.md` §14。
- [ ] **T-07｜review｜独立复审**。
- [ ] **T-08｜merge｜落主、归档、向 985 交收据**。

## 9. 复审记录

## 10. 待澄清事项

- 003（`double` model 字段）与 011（`use prog_util`、`math.*`）在 980 是具名拒绝的首切片；若语言侧仍不收，这两例的收据无法取得，需要用户裁定是补语言能力还是改口径。
- 127–130 与本计划共用 auto-ui 的计划号段；`.next-id` 随本计划一并推进到 132。
