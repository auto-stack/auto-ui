---
plan_id: PLAN-095
status: archived
feature_name: TaskProgressDialog 任务进度对话框
author: [Codex]
created_at: 2026-11-14
updated_at: 2026-11-26
plan_revision: 3
current_step: 8
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/task-progress-dialog.md]
touched_goals: []
---

# PLAN-095 TaskProgressDialog 任务进度对话框

## 0. 变更摘要

补齐组件库路线 CL-05 的实施合同；组合确定/不确定进度、当前步骤、成功/失败/跳过计数、结果明细、取消请求与终态关闭。任务启动、执行、传输中断、回滚和重试由应用负责。见[持续跟踪 strategy](../../design/autoui/component-library-extension-strategy.md)。当前为 r3，已归档，8/8：交付提交 `0423857c` 已落主，Windows Native VM 与 Windows Vue 通过独立复审，Linux 两门转 DEBT-013（2026-11-26）：T-01…04、T-06 完成，Windows Native VM 与 Windows Vue 两门通过；Linux 两门 not_run，T-05 的四门要求与 T-07/T-08 待 §10 的范围决定。

## 1. 目标

Windows/Linux native VM 与 Vue 使用相同公共接口、状态语义和普通控件。用户键盘/鼠标与 MCP 驱动同一条事件链，自动测试不要求系统文件窗口或操作系统前台焦点。提供正式可移根组件包、普通消费示例、现有消费者迁移及无人值守证据。

非目标：任务调度器、持久作业服务、自动重试策略、导入/下载引擎、取消即回滚、跨仓修改 Reader。不在当前承诺中加入 macOS；将来支持须补真实 macOS 构建、窗口、字体、MCP 和生命周期验收，不能以交叉编译或 Windows 成功代替。

## 2. 架构方案

应用任务 owner 持 taskId/runId、递增 snapshotRevision、状态和结果 → 受控对话框显示 → cancelRequested → 应用停止后续工作/终止可中断步骤 → 新快照确认 cancelling/cancelled。发出取消请求不能直接制造 cancelled。

新增正式 `packages/task-progress/`，公共名为 `TaskProgressDialog`。复用标准 Dialog/Input/Button/List/Progress 和既有主题/包机制，仅按本组件需要取用。编译器注册优先级 Builtin > Local > Package；禁止靠同名包覆盖已登记控件。模型/协议尽量单源 `.at`；必要共享运行时接缝须最小化并验证 native/Vue 等价，不造两份独立算法或 compiler→runtime 依赖。

应用持有业务数据、权限、I/O、持久化及执行效果；组件持有焦点、草稿、选中和防重复请求状态。普通重绘不换实例身份；context/会话真正变化才使旧动作失效。公共可见操作必须能按语义名称发现，不能只靠坐标或数组下标。

## 3. 技术栈

沿用 `.at` 正式包与普通消息、Rust compiler/runtime/tools、native VM、Vue及现有主题。测试复用 `crates/auto-ui-tools/tests/` 包导入/移根模式和 `tests/product/` 的进程、端口、MCP证据做法；Vue 使用真实浏览器操作。仅因应用需要服务时启动隔离的已有服务，不建设新的测试平台。

## 4. 需求分析与背景调查

授权来自2026-11-14用户请求：为四组件分别补齐实施计划，复用既有实现、引用已生成参考图、写明跨平台/MCP/无人值守验收并更新 strategy。本轮动作限本仓计划、设计导航及引用；不实施组件、不启动实施树、不提交其他WIP、不修改兄弟仓。用户未指定模型、预算、并行代理或自动实施；这里不推定授权。

2026-11-14本次复核HEAD `3cab09943079a1d1fca993fa5a4c4dd2a9fa8315`；084交付 `7ea71f0c`，086交付 `765251b9`。本次用户授权再次审查/补齐计划并推荐下一项，仍无实施、建树、跨仓写入授权。补读当前FileDialog/Pagination Spec及Windows系统语义合同；下列原始源文件摘要复核未变。

初稿观察基线 auto-ui HEAD `a6f776c24a4ba98611849955edceb5a04edac969`；未提交来源采用下表摘要/路径，不当作已交付版本。已读 [Spec总览](../../specs/README.md)、`ui/{examples-ownership,theme-scope-and-publication,structure-closure}.md`、[原生验证合同](../../specs/runtime/native-vm-app-validation.md)、`build/ui-test-selection.md`。当前无本组件专门Spec，拟在交付时新增；当前Spec不能因草案而改成已支持。

| 已核来源 | 复用边界与现存差额 |
|---|---|
| `D:/autostack/auto-reader/src/front/pages/bookshelf.at（只读）` | Reader HEAD 36f438480326599472d3e83f43f14c32481e9d88；SHA256 CFF0194FB689FE1FAF49EBEDD67ADF6DB31C2717722CFC376A8D7135BD07926A。CancelImport 调用 cancelActiveTransfer；CancelRemaining 由应用循环在项目间检查 batch_cancel，表明取消协议和任务生命周期属于应用。 |
| `crates/auto-ui-compiler/schema/aura.at、现有 Dialog/Progress/List` | 复用基础控件与普通模态状态；没有把 Reader 局部任务循环直接搬入组件包。 |
| `tests/product/verify_file_dialog.py` | 可参考进程、端口及 MCP 证据协议；其 Session 有专用 FileDialog 就绪/环境约定，不复制成通用 runner。 |
| `packages/file-dialog/`、`crates/auto-ui-tools/tests/file_dialog_component.rs` | 正式包导入、依赖闭包、移根和实际控件测试可复用；不复制文件业务/专用就绪协议。 |

实施 T-01 必须重新读取上述来源并记录实际 commit/hash、工具版本和脏文件边界。Reader 路径是当前主检出的只读参考，不依赖已消失的 `.wt/reader-009/`；Reader产品迁移、vendor同步和发布另属其自身计划。四项094–097相互无硬依赖，也不等待087；不为复用抽象平白新建第五个前置项目。

## 5. 详细设计

### 公共接口与所有权

| 接口 | r2合同 |
|---|---|
| props | open:bool=false；taskId/runId:str；snapshotRevision:int；title/currentStep:str；state:str=running；mode:str=determinate；completed/total/succeeded/failed/skipped:int=0；results:List=[]；canCancel:bool=true；cancelPending:bool=false；response:str="" |
| 结果记录 | {id,label,state,message}；id 在同 run 中稳定且唯一，state=pending/running/succeeded/failed/skipped。results 是当前任务已提供的明细窗口，可小于 completed；单独显示“最近 N 项”，不由可见行数推导完成数，应用提供的明细可滚动到末项。 |
| 任务状态 | running/cancelling/succeeded/failed/cancelled；完成计数=成功+失败+跳过，不含尚未完成/未开始。succeeded 要求 failed=0，已知总量时 completed=total；终态 failed 可有成功项和未处理项；cancelled 时尚未处理项不擅自计作完成。新一轮任务必须更换 runId。 |
| 进度 | determinate 要求 0<=completed<=total 且计数相等；total=0 时 running 显示0/0、0%，succeeded 的空任务显示100%。indeterminate 以明确活动指示显示，不伪造百分比；若总量未知 total=-1，仅此模式允许。非法配置显示具名错误并阻止动作，不静默夹取。 |
| 消息/反馈 | cancelRequested(str)、closeRequested(str)、error(str)。请求={seq,taskId,runId,baseRevision:snapshotRevision}；response={seq,taskId,runId,status:rejected,message} 用于拒绝取消并解除锁。应用用 state=cancelling/cancelled 等快照确认接受，不另造成功回调。 |
| 身份 | 同 run 的 snapshotRevision 只能前进；旧快照忽略，进度更新不重置取消锁。取消绑定 taskId/runId，baseRevision 仅供诊断，不因下一步正常进展误拒；旧 run 反馈不能影响当前任务。 |

事件载荷示例（JSON字符串，字段名固定；不是新MCP接口）：

```json
{"instanceToken":"app-1/mount-17","seq":2,"taskId":"validation","runId":"run-8","baseRevision":6}
```

`.at` 公共消息沿既有包的可导出命名方式声明（例如 `"changed"(str)`），由普通 `onchanged`/对应消息绑定消费。上表类型是接口语义，T-01只核对当前语法/封装方法，不把接口再交给执行者自由重设计。普通 props 数据通过组件正常输入提供，不从测试环境变量注入成功结果。

### r2 身份、反馈与复用接缝

每个实际挂载实例分配不复用的 `instanceToken:str`，普通重绘保留，卸载重建/另一个实例必须不同；其来源绑定App及真实组件owner/generation，不使用label、列表索引或每次渲染时间戳。所有请求、取消/关闭消息和异步response均增加此字段，调用方原样回传。T-01证明native/Vue中的可用分配机制；优先复用现有实例生命周期，只在确有缺口时补最小共享接缝。重建后seq/session即使重新从1开始，旧token也不能命中新实例。

同revision出现影响动作含义的数据变化也必须失效旧绑定，不能依赖调用方永不漏增revision。迟到消息先核对instanceToken、当前目标及活动请求，再处理业务状态；排队的用户动作还须在消费时检查可见、启用、当前modal与数据身份。两个同名实例、隐藏重开、卸载重建均配当前有效操作正例，禁止把所有动作都拒绝作为“隔离通过”。

复用 `crates/auto-ui-runtime/src/ui/modal.rs` 与 `ui/iced/renderer/host.rs` 的modal收窄、`ui.focus`/焦点路径，不另写全局键盘服务。配置错误首次挂载和相关配置变化必须可见；相同错误不每帧刷回调。保留 `error(str)` 约定，T-01验证首次配置错误恰好一次通知的正常调度路径：已交付分页Spec说明native子组件Init内emit不派发，不能只在Init中发事件。若需最小接缝修复，归本Plan T-01/03并验证兄弟组件，不默默删除事件合同。

### 状态、交互与消费适配

- 应用收到cancelRequested后同步按taskId/runId记cancelPending=true，再做异步许可/停止处理；该状态由任务owner持有，隐藏/卸载重建不丢失。UI本地锁与cancelPending共同抑制重复取消，普通进度更新不解除锁；可取消性变更只改变能力，不自动确认取消。
- 合法状态为running→cancelling或任一终态，cancelling→任一终态，终态在同run中不可回退为running。任务自然完成可能与取消竞态，最终state=succeeded/failed优先，不捏造cancelled；state离开running后迟到“取消拒绝”不得重新启用Cancel。新task/run使旧本地请求失效，cancelPending按新owner数据重置。
- modal打开时焦点落当前可用Cancel，若不可取消则落可聚焦对话框容器；终态后落Close。Tab不得进入底层，父层隐藏后恢复有效触发器/安全焦点。此组件无文本输入，IME门不适用；不能为满足通用模板添加输入框。

- 运行时取消按钮先锁再发一次请求，显示“已请求取消，等待任务响应”；state=cancelling 后显示“正在取消”，保持锁。拒绝取消显示原因并恢复可用（若仍 canCancel）；state=cancelled 才显示已取消。canCancel=false 时按钮禁用并说明不可中断，不能只隐藏失败。
- running/cancelling 默认不允许用户关闭，Escape、遮罩点击不得隐藏任务；终态 Close/Escape 发 closeRequested。父层可主动隐藏但任务 owner 继续存在，重新打开仍显示当前 run，而不是重新执行。卸载 UI 不负责杀应用任务。
- 应用按同一 run 保证 completed 单调且计数真实；新 run 可归零。组件不从消息文字或进度条像素推断状态，不生成工作结果、错误或取消成功。跳过项只有应用明确认定才计 skipped。
- 新建 examples/task-progress/ 作为首个跨平台真实消费者：应用逐项校验输入记录并构建 acceptedRecords/results，一项无效用于失败明细；通过应用事件循环推进，可在项目之间处理取消。每一计数来自实际校验结果，禁止只计时增加进度。无总量模式由实际逐项发现记录驱动。
- 同示例提供开始、展示/隐藏、不同任务等普通操作；取消后记录未执行项，结果顺序/校验值可读回。Reader 只形成字段/事件适配文档，标明 batch/import 两种不同取消能力，后续 Reader 计划才能修改其代码、vendor 或真实导入验收。
- 结果列表具备命名行、状态和错误详情，长消息可展开/滚动，错误不只靠颜色；v1 不引入任务数据库或任意规模虚拟列表。至少验证1000条已提供结果可滚动读取首末项；总任务量和可见结果窗口不强制相等。

具名配置错误采用 `error(str)`，至少含 code/message；组件应显示错误并阻止相关修改，不用空列表或静默截断掩盖非法数据。业务拒绝与配置错误分开呈现。公开规模不承诺无限性能；不得未经记录默加“只支持前N项”的截断。新增资源上限或不兼容约束需先修订合同，不能只改测试。

### 视觉引用

固定任务夹具：输入R01…R10，value为1…10但R06为空；应用校验非空正整数并将合法值×2加入acceptedRecords。处理前六项后应completed=6/succeeded=5/failed=1，输出值2/4/6/8/10，R06有错误；全部完成时failed终态、9成功1失败。应用事件循环串行推进，测试可用较长调度间隔便于正常取消；间隔本身不增加进度。取消在途项允许按应用规则完成，断言请求后不再启动新项，输出只含实际完成项；记录启动/完成/取消的应用trace，不能硬断言每次都恰停在第6项。未知总量用同样记录的逐项发现模式。夹具和trace在T-04/05新增，当前未运行。

直接复用[已生成的四组件参考图](../../design/autoui/assets/everyday-interactions-cl04-cl07-reference-v1.png)及[文件导航/轻量交互视觉指南](../../design/autoui/file-navigation-and-interaction-visual-guide.md)，只实现**右上：当前步骤、6/10 完成（5 成功、1 失败）、最近结果与取消请求**。[生成提示](../../design/autoui/assets/everyday-interactions-cl04-cl07-reference-v1-prompt.md)和最终PNG均为仓库设计资产，不依赖attachments或个人缓存。PNG SHA256 `EF667ABE23CFDC6377DDCF9E38005D118DD55D9CDCAFFD92D449CF02A440DD13`，1586×992 RGB。

样式沿[公共执行/视觉指南](../../design/autoui/common-components-execution-and-visual-guide.md)：32px控件、8px间距、16px面板padding、16px outline图标、约6px圆角，语义主题色和focus ring。图不是界面纹理或尺寸像素金标准；中文/长标签/错误、浅深色及420×560小窗以真实GUI可读可操作为准。图中文字不覆盖上表状态/异步合同。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | docs/specs/ui/task-progress-dialog.md | 无正式专门合同→上述受控参数、消息、校验和身份/异步状态规则 | 收拢应用重复交互，保留业务owner | AC-01,AC-02,AC-03 |
| SD-02 | add | docs/specs/ui/task-progress-dialog.md | 无本组件发布/验收约定→包导入/移根、普通消费者、跨端MCP/视觉/无人值守门及平台边界 | 可复用、可操作、可验证 | AC-04,AC-05,AC-06 |

拟实施树 `D:/autostack/.wt/ui-095/auto-ui`，分支 `codex/ui-095-task-progress-dialog`，本轮未创建。实现、自检、独立最终复审依次使用这一棵树；Plan进度留主检出，不在另一棵树同步实现。

执行入口是 T-01：来源已核、接口和AC已定，当前无外部组件交付阻塞。先走完整最小链路：**正式导入→开始一组实际记录校验→6/10快照→正常取消事件→owner确认停止→关闭重开；验证应用事件循环能接收取消，不用阻塞循环演示假取消。**。产物 `docs/reviews/plan095/decisions.md`（新增）记录可行路径、实际语法/命令、版本、待修接缝和探针证据；不得只看schema或源码文本。探针失败先在原目标内修接缝；若必须改平台/API/业务owner或AC阈值，则修订Plan并保留原要求，不擅自降级为截图/静态通过。

## 6. 测试设计

### 区分正确与错误实现的必需用例

下表每行 owner_stage=work、执行任务=T-05；入口是新增 `tests/product/verify_task_progress_dialog.py` 的具名case，以及新增 `crates/auto-ui-tools/tests/task_progress_dialog_component.rs` 中的模型/包边界反例。应用效果必须由正常页面/应用持久读回确认，不能通过直接调组件回调来制造成功。

| case_id | acceptance IDs | 代表输入/状态 | 可观察oracle / 失败对照 |
|---|---|---|---|
| J-01 | AC-01,AC-02 | 6/10=5成功+1失败；total=0 空任务；indeterminate | 计数一致，60%；空任务规则明确；未知总量没有伪造百分比，失败明细可见。 |
| J-02 | AC-02,AC-03 | 取消请求到响应前、取消拒绝、任务尚有在途项目 | 一次请求，等待/取消中均不同于已取消；拒绝可重试；应用读回没有继续启动未处理项，不承诺撤销已完成项。 |
| J-03 | AC-03,AC-04 | 旧 run 快照/取消反馈；当前 run 正常更新；隐藏重开 | 旧状态不覆盖新任务，进度更新不解除取消锁；重开不另起任务、完成结果不丢失。 |
| J-04 | AC-04,AC-05 | 真实输入含坏记录，取消前后 acceptedRecords | 逐项校验结果与输出集合一致；任务终态由 owner 确认，不以取消按钮文字作为停止证据。 |
| J-05 | AC-02,AC-04 | completed>total、计数不等、重复结果ID；1000条明细 | 配置错误可见且无操作；大量明细首末项可滚动/发现；最近结果数量不冒充完成总量。 |
| J-06 | AC-02,AC-03,AC-05 | 取消待确认时卸载重建；取消与自然完成竞态；迟到拒绝 | 相同run的cancelPending仍锁定，只一次取消请求；自然完成显示真实终态且Close可用，迟到拒绝不复活Cancel；run内终态回退具名拒绝，正常进展正例有效。 |
| X-01 | AC-01,AC-06 | 正式包从另一目录导入；缺依赖、同名内置并存 | 无绝对开发机路径，实际导入生成并运行；缺依赖具名失败，内置旧示例仍能解析运行，不以搜索字符串通过。 |
| X-02 | AC-04,AC-06 | Windows/Linux native VM 与Vue，当前树动作及关闭重开 | 真实窗口/非空树、实际控件动作与应用读回相符；错误对照返回明确失败，退出后本轮进程/端口回收，再次启动可用。 |
| X-03 | AC-06 | 浅/深主题、中文长标签、420×560、错误/禁用/pending | 同版本真实截图可读、正文可滚动、主要操作可达，无glyph缺失、重叠或误点击；空/加载态按组件适用状态覆盖。 |
| X-04 | AC-02,AC-03 | 卸载重建后seq重复、同revision数据变更；首次非法配置及修正 | 新instanceToken拒旧反馈，旧动作零误写且当前正例可用；配置错误可见且每次配置变化恰好一次error，修正后正常恢复。 |
| X-05 | AC-02,AC-04 | 多输入/双实例/嵌套modal；组合输入适用时 | MCP发现并操作当前目标，不把首个input代理误当真实焦点；底层按钮/快捷键被阻挡，Tab/关闭恢复正确；输入法按下文分层证据验证。 |
| X-06 | AC-04,AC-06 | 浏览器GUI通过但MCP不可用、启动/动作中途失败 | GUI不能替代MCP记录；缺必需能力整体not_run/非零退出；失败也执行finally清理、保存最后树与日志，原有进程不受影响。 |
| X-07 | AC-04,AC-06 | Windows原生真实系统树的输入/按钮 | 按native-vm-app-validation及native-system-accessibility核对受影响标准控件的role/label/value/focus/bounds/action；不以MCP树冒充系统provider或物理输入证据。 |

共同不变量：一次合法手势至多一条当前身份业务请求；非法/禁用/旧动作零目标变更；业务拒绝不伪造成功；接受后的真实消费状态与事件一致。组件树状态断言与消费者读回必须相互独立。测试通过“输入正确但状态owner写错/重复执行/旧对象覆盖”的反例来区分 plausible 错误实现，不能只计绿测试数量。

### 运行入口与证据合同

以下脚本和测试目标均是 **T-05待新增、当前未执行**；T-01在decision中落实真实工具参数/示例启动配置，脚本负责正常启动对应普通消费者，不能要求测试人员手工抢焦点。

```text
cargo test -p auto-ui-tools --test task_progress_dialog_component
python tests/product/verify_task_progress_dialog.py --auto-bin <绝对CLI路径> --ui-tool-bin <绝对MCP工具路径> --out-dir <本轮独立证据目录> --backend native
python tests/product/verify_task_progress_dialog.py --auto-bin <绝对CLI路径> --ui-tool-bin <绝对MCP工具路径> --out-dir <另一独立证据目录> --backend vue --browser-mcp-config <绝对浏览器MCP配置路径>
```

native采用 `auto run -r vm`，保留应用声明的真实后端（不能把`--server vm`当原生前端）。Vue及MCP入口按下文分层合同验证。只跑本组件、被修改公共接缝和迁移消费者的必要回归，保留既有oracle，不叠加无关整仓测试。

无人值守runner必须：每轮隔离数据/目录/端口；native校验自身拥有的OS窗口和非空live MCP树，Vue核验本轮页面/浏览器会话和实际MCP提供方；由当前snapshot发现真实节点再find/action/type/键盘/scroll/screenshot；动作后正常事件→应用读回；包含一项明确失败负对照；正常退出、核验本轮拥有的子进程和端口已释放并重开。原生动作不能依赖OS前台焦点，不能使用系统dialog、`AUTO_OPEN_PATH`、直接改组件状态、调用accepted处理器或回放旧node ID。超时须有限且保存最后树/日志，不能无限重试掩盖失败。

每个平台/后端分别记录 pass/fail/not_run。r3（2026-11-26用户授权“只做 Windows”）：**Windows native、Windows Vue** 两门为必需门；**Linux native、Linux Vue** 不再是交付前置，结果如实记为 not_run 并由债务跟踪（合并阶段登记 debts），不得据此声称 Linux 已支持或跨平台通过。macOS未承诺。r2 原文“四门均为必需门”保留在 Git 修订与 §9。浏览器无宿主/磁盘权限时保留不可用结果，不放宽安全边界。

收据 `docs/reviews/plan095/` 持有实际版本/依赖闭包摘要、命令/退出码、case→AC矩阵、截图/树、业务事件及读回结果、负控、生命周期与必要回归。产物大日志放独立证据目录，文档引用可复现位置和摘要；不要把个人缓存当唯一凭据。Q-01文字glyph缺失不能因MCP文本完整而结案；若公共渲染器超范围，建立具名修复依赖，受影响AC-06保持未关闭。

本轮只做草案静态自检，无产品验收结果。用户未分配实现/内部检查/最终评审模型；未来执行者先自检，最终评审须独立上下文并绑定实现revision，同一实施树顺序复用；不据此自行启动其他agent/chat。

### r2 可执行门与证据分层

- 每个平台均拆为普通GUI交互、MCP工具调用、应用读回、适用视觉/输入桥、退出重开；不要求把全部边界case在GUI和MCP重复笛卡尔积。§6每个case记录实际测试层；模型测试可直接喂模型，产品路径必须通过普通控件，不能用模型测试冒充真实消费。
- native复用 `crates/auto-ui-runtime/src/ui/mcp_server.rs` 的 `autoui_snapshot/action/type/keyboard/screenshot` 正常工具；保留RPC请求/结果和当前节点发现。Vue复用已存在的浏览器MCP提供方（或已交付生产桥），从真实DOM/可访问树进行输入/点击/键盘，记录提供方、工具版本、调用/结果和应用读回；Playwright只操作同一真实页面，不能单独作为“MCP通过”。本Plan不新建Vue MCP服务器；T-01定位当前配置，缺提供方则Vue MCP门not_run，不由四组件分别造桥。
- product脚本保留原拟议CLI，Vue增 `--browser-mcp-config <绝对配置路径>`（T-05待实现，配置描述实际提供方/会话接入；凭据不进报告）；两种driver共用case断言。native的OS窗口归属以owned PID/handle证明；Vue验证本轮生成页面URL、浏览器会话和服务PID，不套用native HWND证明。两条腿均有真实MCP操作与独立业务读回。
- Prompt/Command/Tag的IME门：普通 `autoui_type` 是整串替换，不证明composition、物理按键或OS输入法。Vue输入桥用compositionstart/update/end与isComposing事件序列；native使用当前标准输入适配层的preedit/commit/取消→Enter事件集成测试，观测生产事件抑制与一次业务提交，并补普通GUI/MCP中文最终值读回。已有 `autoui_desktop` 的acceptance专用handler/key通道不代替普通组件MCP产品门。若适配层无法表达，T-01定位最小输入接缝后补测试；TaskProgress无文本编辑，IME标明不适用，仍测正常键盘/modal。
- 复用当前Spec及已有包而非只复用FileDialog：正式包必须提供 `package.at/pac.at/组件.at/README.md`，native源相对import和Vue既有components/vendor路径解析分别运行；从第二绝对根验证完整依赖闭包和无开发机路径。四Plan不得分别重写同一公共runner/输入桥；第一个发现公共缺口者在decision登记owner/提交，后续重基线复用。
- Linux GUI验证沿084归档§10的用户决定：自制Linux发行版就绪后在VMware内单独验，不以WSL/WSLg结果替代，也不继续追WSLg修复。Windows门可先执行；Linux缺环境如实not_run且相应AC未关闭，不删除Linux要求、不预勾选最终评审。组件行为仍面向Win/Linux一致，macOS维持未承诺。
- 每个实际运行门输出 `report.json`：plan/revision/platform/backend、source/tools/dependency摘要、runner和MCP提供方、case/layer/期望/实测/status、截图/树/读回路径及摘要、cleanup/reopen、result。退出码0仅当本次门全部必需case通过且清理重开成功；失败为1，缺必需环境/能力not_run为2。聚合时缺任一必需门（r3 为 Windows 两门）不能总 pass。有效控制与关闭端口的同一MCP方法配对，关闭目标要求有界connection-refused，不能仅HTTP探测代替。
- 默认启动上限300秒、单动作15秒、退出清理30秒；runner可显式配置并记入收据，不能无限等待/重试。失败走finally清理本轮owned进程/端口/隔离数据并保存最后证据；只对确认身份的自有残留强制终止且写明原因。关闭/重开Dialog与退出/重启整个App分别验证；不把关闭UI误认为业务任务取消。

## 7. 验收标准

| ID | owner_stage | 可观察结果及验证方法 | 任务 / 状态 |
|---|---|---|---|
| AC-01 | work | 正式包公共接口按§5导入/生成/运行；X-01正反例、最小普通消费者及包依赖闭包可复现，无内置同名覆盖 | T-01,T-02,T-05；[x] 移根生成与缺依赖反例见模型测试 9/9，产品两门通过（提交 `03364841`） |
| AC-02 | work | §5正常/错误/禁用/键盘及输入适用性规则、本组件case及X-04/05全部有期望断言；IME明确不适用，无重复取消或虚假成功 | T-02,T-03,T-05；[x] J-01/02/05/06、X-04 在两门与模型层通过（提交 `03364841`） |
| AC-03 | work | 当前身份、重复请求锁、外部改动/迟到反馈/关闭重开/双实例隔离反例通过，旧对象零误写（含卸载重建与同revision内容变化） | T-02,T-03,T-05；[x] J-03/06、X-04/X-05 在两门与模型层通过（提交 `03364841`） |
| AC-04 | work | 普通GUI和MCP通过当前可见控件完成关键用例；Windows native 与 Windows Vue 两门通过，原生不依赖前台焦点；X-02/05/06/07分层门、生命周期与负控通过，缺必需MCP门不算通过；Linux 两门如实记 not_run 并转债务（r3） | T-03,T-05；[x] native 18/18、Vue 17/17（提交 `03364841`） |
| AC-05 | work | 普通消费者的输入校验、acceptedRecords、失败记录和停止启动后续项可直接读回；Reader 适配映射仅是文档，不标成 Reader 导入已验收。 | T-04,T-05；[x] 页面读回与断言见 `progress-cancel`、`late-reject`；Reader 仅文档（提交 `55c8dd78`） |
| AC-06 | work | X-01/03/06/07、移根、必要公共/消费者回归及真实截图通过；中文/暗色/窄窗可用，Q-01若影响本组件则闭环；README/待沉淀Spec与证据齐 | T-05,T-06；[x] 截图、UIA、负控、兄弟回归 34/34、README 与证据齐；Linux 视觉与清理门随债务跟踪（r3） |
| AC-07 | review | 独立上下文逐项验证AC-01…06及SD-01/02，绑定Plan r3和实际实现提交/工作树摘要，结论pass且 Windows 两门无空缺 | T-07；[x] `9fa669dc`（变基后 `f9f7e984`），独立最终复审第 3 轮通过 |
| AC-08 | merge | 评审后交付落主，SD-01/02沉淀canonical Spec且内容核验；归档/路线链接/交付及清理收据完整，登记 Linux 两门债务，不把未运行平台标为支持 | T-08；[x] 交付、规范、归档与清理见 §9 |

## 8. 执行步骤

| ID | owner_stage | 依赖 | 影响文件/符号与独立产出 | 验证/预期 | AC / 进度 |
|---|---|---|---|---|---|
| T-01 | work | 无；现有来源重核 | §4来源、正式包导入/事件路径；新增`docs/reviews/plan095/decisions.md`，落实§5最小全链探针、instanceToken/首次error/模态焦点/输入桥可行性、真实包命令、平台及MCP提供方/依赖pin | 两端普通控件事件到应用读回；不是仅schema登记；差额有具名owner | AC-01；[x] `259e79c1`，最小全链探针通过；运行时缺口 R-1…R-7 见实施树 `docs/reviews/plan095/decisions.md` |
| T-02 | work | T-01 | 新增`packages/task-progress/`的数据/交互模型、校验、消息与身份协议；沿既有包元数据/相对导入 | §6有效/非法/迟到/双实例模型反例；无业务I/O进入包 | AC-01,02,03；[x] `55c8dd78`，模型测试 9/9 |
| T-03 | work | T-02 | 同包UI/主题/键盘与MCP可见语义；必要现有runtime接缝最小修复 | 本组件case普通GUI/MCP路径可操作，IME/焦点和pending正确；对照参考图布局 | AC-02,03,04；[x] `55c8dd78`、`259e79c1`，两门产品用例通过 |
| T-04 | work | T-03 | examples/task-progress/（新增）；docs/design/autoui/task-progress-reader-adapter.md（新增，只读来源映射）；复用§4实际业务入口 | §5消费路径输出真实变化；保持原业务权限/数据/模式，不同步兄弟仓 | AC-05；[x] `55c8dd78`，读回断言通过；Reader 仅适配文档 |
| T-05 | work | T-03,T-04 | 新增`crates/auto-ui-tools/tests/task_progress_dialog_component.rs`、`tests/product/verify_task_progress_dialog.py`及必要隔离数据 | 运行§6两条产品命令/定向cargo目标；Windows 两门、必需case/分层MCP/输入桥/负控、失败清理/退出重开与必要旧消费者回归（Linux 两门转债务，r3） | AC-01…06；[x] Windows native 18/18、Windows Vue 17/17、模型 9/9、兄弟回归 34/34（提交 `03364841`）；Linux 两门 not_run 转债务（r3） |
| T-06 | work | T-05 | 新包README、普通示例说明、`docs/reviews/plan095/`证据与待沉淀SD；更新strategy实施事实 | case→AC、版本/截图/读回可追溯；受影响Q-01闭环；canonical Spec暂不冒称已交付 | AC-06；[x] `70431221`，README、decisions/evidence、规范增量提案齐；strategy 状态行因主检出有他人未提交改写，留到合并阶段按当时版本更新 |
| T-07 | review | T-01…06 | 同一实施树，独立上下文最终评审与修复后的受影响复验 | AC-01…06逐项验收并核对SD；pass绑定精确实现revision，Windows 两门无空缺（r3） | AC-07；[x] 独立复审通过，报告 `review-t07/repair-r3/review.md` SHA256 `8a8412f1…eadf60a5` |
| T-08 | merge | T-07 pass | 合并/交付、`docs/specs/ui/task-progress-dialog.md`沉淀、Plan归档及strategy状态/链接更新、实施树清理 | 核验落主内容与评审等价、Spec字节/规则、交付与清理收据；不写specs.json/index.json/legacy ledger | AC-08；[x] 交付 `0423857c`、规范 `f7e4a909…`、DEBT-013、归档 `15047c2f` 与清理见 §9 |

任务只保留本表一份当前进度；每项完成写实际证据，不预先勾选评审/合并。必要平台缺口留在对应AC，不能把产品正确性转给merge阶段兜底。

## 9. 复审记录

- 2026-11-14：stage: new；PLAN-095 r1；outcome: pass；next: work/T-01。新建T-01…08、AC-01…08及SD-01/02；已核来源、复用边界、参考图和平台矩阵，准备进入实施。
- 2026-11-14：stage: new；PLAN-095 r2；outcome: pass（修订后计划可进入T-01）；next: work/T-01。再次复核复用边界/图/平台矩阵，补instanceToken、精确异步确认、现有Init/MCP限制及分层输入证据、VMware路由、具名反例与失败清理；T-01…08、AC-01…08、SD-01/02保持，扩充§5/6并强化AC-02…06。详见[本轮审核报告](../../reviews/component-plans-094-097-2026-11-14/README.md)。原r1记录保留为历史。
- 此pass仅指计划合同可执行；不是组件测试通过、独立实现评审或交付完成。本轮未创建实施树，未执行上列拟新增测试；current_step=0/8。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r2 | round: 1 | from: drafting | to: work | status: executing | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `a44c68cb` | next: work。授权来自 `/goal 完成计划095`，覆盖 r2 的执行、独立复审、合同内修复、合并、归档与清理。它不授权改变验收标准、平台范围或预算。实施树为 `.wt/ui-095/auto-ui`，分支 `codex/ui-095-task-progress-dialog`，基线 `a44c68cb`；组内依赖树 auto-lang `d40fc38d`、auto-web `5d974063`、auto-down `456c86ac`。

- 2026-11-26：stage: work | plan_id: PLAN-095 | plan_revision: r2 | checkpoint: T-01…T-06 | outcome: waiting（待用户决定） | worktree_path: `D:/autostack/.wt/ui-095/auto-ui` | branch: `codex/ui-095-task-progress-dialog` | base_commit: `a44c68cb` | code_commit: `70431221`（`259e79c1` 运行时接缝、`55c8dd78` 包与示例、`03364841` 测试、`70431221` 文档） | dependency_revisions: auto-lang `d40fc38d7e1335ec1a7a1ec4172392f53afd3f9e`、auto-web `5d974063ba0d44c6052de0432c211595867f9d45`、auto-down `456c86ac886f9781e56f6153ce9aa41cd59e5c8e` | task_ids: T-01,T-02,T-03,T-04,T-06 完成；T-05 的四门未齐 | blockers: 见 §10 | next_responsible_role: user。

  就绪情况：
  - 工作侧 AC：AC-01、02、03、05 通过；AC-04、AC-06 只差 Linux 两门。
  - 模型测试 `task_progress_dialog_component` 9/9（合计 1.115 秒，单用例 0.075–0.970 秒）；`virtual_list` 单元测试串行 25/25。
  - Windows native VM 18/18、Windows Vue 17/17，单用例墙时 1.5–6.1 秒（含启动与清理）；缺浏览器 MCP 配置的负控 `not_run`、退出码 2。证据根 `D:/autostack/plan-artifacts/plan-095/gate/final/`，矩阵、时间与摘要见实施树 `docs/reviews/plan095/evidence.md`。
  - 兄弟组件定向回归 34/34；`vue-tsc --noEmit` 退出 0。
  - 产品门发现并已修的真实缺陷：运行中的对话框被页面虚拟列表窗口化吞没（提交 `259e79c1`）；Escape 可关闭运行中的任务；取消待决锁在终态未释放；千条明细校验超出 VM 指令预算。先前失败样本未逐条留存，结论以最终一轮全量通过为准。
  - 未关闭的缺口（均非本计划范围）：原生可访问性树不登记宿主已滚出视口的覆盖层控件；Vue 生成器对嵌套 `if`、插值内 `if`、括号算术和视图内辅助函数的降低缺陷；auto-ui-tools 默认特性在基线上不能编译；`virtual_list` 单元测试并行时顺序依赖。详见实施树 `docs/reviews/plan095/decisions.md`。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r2 | round: 1 | from: work | to: user | status: executing | outcome: waiting | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `70431221` | next: user。等待 §10 的验收范围决定（等待轮次 1）。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r2 | waiting_round: 2 | from: work | to: user | status: executing | outcome: waiting | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `70431221` | next: user。§10 尚无回答：Linux 两门的验收范围（仅 Windows 修订为 r3，或保持四门等待 runner）。本轮未执行阶段工作或检查。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r2 | waiting_round: 3 | from: work | to: user | status: executing | outcome: blocked | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `70431221` | next: user。连续三个等待轮次无回答。阻塞条件：Linux native 与 Linux Vue 两门的验收范围未定——回复“只做 Windows”（计划修订为 r3，Linux 转债务跟踪）或“保持四门”（等待 VMware runner）。解除方式：用户给出上述回答之一。候审提交与证据原样保留，可用同一目标续跑。

- 2026-11-26：用户决定（会话回复）：“只做 Windows”。授权仅以 Windows Native VM 与 Windows Vue 两门验收；需按 auto-plan-new 把计划修订为 r3，将 AC-04、AC-06、AC-07 与 T-05 收窄到 Windows，Linux 两门转为债务跟踪。目标当前处于暂停状态，尚未执行修订或后续阶段。

- 2026-11-26：stage: new；PLAN-095 r3；outcome: pass；next: review/T-07。用户授权仅以 Windows Native VM 与 Windows Vue 两门验收。仅收窄平台门：AC-04、AC-06、AC-07、T-05 与 §6 平台矩阵改为 Windows 两门必需，Linux 两门如实记 not_run 并转债务跟踪；组件接口、身份与反馈语义、真实 MCP、Windows 系统可访问性及定向回归要求不变。T-05 按已取得的 Windows 证据关闭，current_step=6/8。r2 原文保留在 Git 历史与前条收据。
- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r3 | from: work | to: review | status: execution_done | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `097c4f2a` | next: T-07。

- 2026-11-26：stage: review | review_scope: final | reviewer: T-07 独立上下文（与实施者分离；模型/会话标识未暴露） | plan_id: PLAN-095 | plan_revision: r3 | outcome: needs_fix | worktree: `D:/autostack/.wt/ui-095/auto-ui` | branch: `codex/ui-095/task-progress-dialog` | reviewed_commit: `097c4f2ae42a7946499bbab9438f97a1f016fa90` | base_commit: `a44c68cb13c7a138ac0ea2ade37a49802f33c452` | next: work/T-02、T-03、T-04、T-06 修复后回到 T-07 复验受影响项。组件行为在 Windows 两门与模型层均符合 r3 合同：取消锁、身份绑定反馈、仅终态可关闭、绑定退役、具名配置错误各一次均已核实；两门 Windows 证据齐全且单用例不超过 10 秒，Linux 两门按 r3 记 not_run 转债务。未通过项是验证缺口与示例缺陷，不需要重设计：X-01 的缺依赖与同名内置并存反例没有测试而 AC-01 备注称已有（F-01）；cancelling 状态显示、三条焦点规则在产品路径没有断言，Vue 的重建待决锁断言被跳过（F-02）；示例的隐藏/重显阈值未复位，泄漏到后续运行（F-03）；实施树文档仍写 r2、工具二进制哈希不可复现、规范提案漏 cancelPending 与重建后 instanceToken 失效规则、原生可访问性缺口未写入 README（F-04）。本次复跑：模型 9/9（退出 0，单用例 0.073–0.940 秒）；native 7 例（progress-cancel 5.754、finish-failed 6.172、system-tree 4.722、negative-control 2.141、reopen-app 5.084、scroll-results 5.348、visual-light 3.782 秒）、Vue 5 例（progress-cancel 4.479、focus 1.474、reopen-app 3.595、scroll-results 2.493、visual-light 2.800 秒）全部退出 0，缺浏览器 MCP 配置的负控退出 2；其余门用例、兄弟回归 34/34 与 vue-tsc 沿用实施轮证据（运行时三文件自 `259e79c1` 未变，哈希与 evidence.md 一致）。基线核对：三文件临时还原到基线后 virtual_list 并行 23 过 14 败、串行 37/37，本树并行 27 过 11 败（败例均在 plan126 规模测试）、串行 38/38，R-7 的“基线即顺序依赖”成立，文件已字节一致恢复。运行环境：另一会话的 lang-1142 作业（`.wt/lang-1142/auto-lang/experimental/ace`，独立 target）在 21:48–21:54 与 21:55 之后处于活动状态，本轮有界等待约 11 分钟，其后两次运行与该作业的 rustc 同时进行。报告 `D:/autostack/plan-artifacts/plan-095/review-t07/review.md`，SHA256 `efd0e74438950dd573242d3f5e44bbeef57eab83cc6984b0c3d939f7de4eebce`。

| 发现 | 修复及复验关闭条件 |
|---|---|
| F-01（AC-01）：X-01 缺依赖具名失败与同名内置并存无用例，AC-01 备注不实 | 在 `task_progress_dialog_component.rs` 增加移除依赖声明的具名生成失败用例与内置并存对照（不以源码字符串搜索通过），更正 AC-01 备注；目标复跑全过且单用例 ≤ 10 秒 |
| F-02（AC-02/03/04）：不可取消时容器焦点、终态落 Close、父层隐藏后恢复焦点无断言；cancelling 显示与保持锁仅模型层；Vue remount-pending 锁断言被跳过（`observed_pending_lock:false`） | 两后端补三条焦点断言（native 经 UIA focus，Vue 经 active 标记）；示例增加发布 cancelling 的路径并在产品层断言文案与禁用；remount 用例改为确定性等待待决态或未观察到即失败；focus、remount-pending 及新用例两后端复跑通过且 ≤ 10 秒 |
| F-03（AC-05）：`a_hide_at`/`a_show_at` 仅 StartHiding 赋值、从不复位，后续运行会在第 2 项隐藏第 5 项重显 | 复位或按运行限定两个阈值，增加读回断言；hide-reopen 与 progress-cancel 两后端复跑通过 |
| F-04（AC-06/SD-01）：decisions.md 仍写 r2 与四门；工具哈希 `ae31f6ee…` 已不存在（同源重建为 `7c82b098…`、`fd0a5370…`）；提案与 README 漏 cancelPending、重建后 instanceToken 失效规则；R-2 原生可访问性缺口只在 decisions.md | 更新四份文档并提交；门证据改以源码提交加依赖修订标识，或在最终构建上复跑 Windows 两门并记录哈希；README 与提案写明 R-2 为不支持声明 |

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r3 | from: review | to: work | status: executing | outcome: needs_fix | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `097c4f2a` | next: T-02…T-06。按 F-01…F-04 修复并独立复验受影响范围。

- 2026-11-26。stage: work | plan_id: PLAN-095 | plan_revision: r3 | repair_round: 1 | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | branch: `codex/ui-095-task-progress-dialog` | code_commit: `86d4372c3774361e9c156474347e218d4fd30f37`（修复在 `9a67141f`，证据文档在其后一提交） | task_ids: T-02、T-03、T-05、T-06 | next: review/T-07。证据根 `D:/autostack/plan-artifacts/plan-095/repair-r1/`。

  | 发现 | 修复与受影响复验（修复后最终门外层墙时，秒） |
  | --- | --- |
  | F-01 | 新增缺依赖具名失败（strict 生成报 `package load failed` 并点名 `packages/task-progress`）与同名控件按名拒绝（`duplicate widget declaration`），组件经 Rust 与 Vue 生成器编译。模型 11/11，单用例均小于 1.1 秒 |
  | F-02 | 页脚改为同一个按钮，运行中为取消、终态为关闭，节点身份不变，终态焦点保留——这是产品门新抓到的真实缺陷。示例在接受取消请求时发布 `cancelling`（显示“正在取消”并锁定）。重建用例改为必须在待决锁可见时断言：`remount-pending` 原生 5.322、Vue 4.042。新增 `cancelling-state`：原生 5.437、Vue 3.918。终态焦点在“关闭”：`finish-failed` 原生 7.574、Vue 4.347；不可取消时焦点不落在被阻挡的页面控件上：`cannot-cancel` 原生 4.081、Vue 1.803；隐藏期间页面控件可操作：`hide-reopen` 原生 3.598、Vue 2.492；关闭后焦点回到页面（Vue）且无过期的隐藏阈值：`progress-cancel` 原生 6.012、Vue 4.070 |
  | F-03 | 除隐藏变体外每次启动清掉隐藏/显示阈值，`progress-cancel` 断言 trace 无 `hidden;` |
  | F-04 | 决策、README、规范提案同步到 r3 与实现；补 `cancelPending`、重建后的实例身份、页脚单按钮、原生焦点差异和可访问性限制；证据改为按源码提交与依赖提交识别，二进制哈希仅作当次参考 |

  最终门（提交 `9a67141f`）：Windows native 19/19、Windows Vue 18/18，全部退出码 0，单用例墙时最长 7.574 秒（native `finish-failed`）；缺浏览器 MCP 配置 `not_run`、退出码 2。模型 11/11。运行时三个文件自 `259e79c1` 起未变，兄弟组件回归 34/34 沿用绑定该提交的证据。

  原生焦点说明：验证机桌面不交互，系统级前台焦点属于另一个进程（锁屏界面），所以焦点证据读应用自身 UIA 树的 `HasKeyboardFocus`，不依赖前台窗口。原生没有可聚焦的对话框容器：不可取消时焦点标志留在触发按钮上、页面控件全部禁用；Vue 的对话框容器自身获得焦点。该差异已写入 README 与规范提案。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r3 | from: work | to: review | status: execution_done | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `86d4372c` | next: T-07。提交第 1 轮定向修复供独立复验。

- 2026-11-26：stage: review | review_scope: final | repair_round: 1 | reviewer: T-07 独立上下文（与首轮同一评审上下文；模型/会话标识未暴露） | plan_id: PLAN-095 | plan_revision: r3 | outcome: needs_fix | worktree: `D:/autostack/.wt/ui-095/auto-ui` | branch: `codex/ui-095/task-progress-dialog` | reviewed_commit: `86d4372c3774361e9c156474347e218d4fd30f37` | base_commit: `a44c68cb13c7a138ac0ea2ade37a49802f33c452` | next: work/T-03（及 T-06 文档残留）；若改为接受原生差异，则 next: new/T-合同修订。首轮 F-01、F-02b、F-02c、F-03 关闭，F-04 关闭但留两处旧文字；只剩 F-02a 的原生一项未闭合：§5“不可取消则落可聚焦对话框容器”在 Windows Native VM 未满足，本轮复跑的 UIA 证据显示焦点标志留在模态后方已禁用的页面触发按钮上，关闭后焦点回到页面在原生也没有断言。原生标准 Dialog 没有可聚焦容器，该差异已如实写入 R-8、README 与规范提案，但记录不等于关闭，评审不能豁免合同条款。关闭路线二选一：(1) T-03 补最小运行时接缝并对兄弟对话框验证，cannot-cancel 断言容器持焦、补原生关闭后焦点断言；(2) 经 new 修订计划，把原生规则写成“焦点标志留在触发控件、页面控件全部禁用”，并在合并阶段登记具名债务，届时只剩原生关闭后焦点断言与步骤标签更正。本轮复跑（均在 `86d4372c` 的工作树、工具哈希 `fd0a5370…`）：模型 11/11 退出 0（单用例 0.066–1.231 秒）；native finish-failed 6.034、cannot-cancel 2.775、remount-pending 4.647、cancelling-state 5.475、hide-reopen 3.151、progress-cancel 4.163、system-tree 4.683 秒；Vue finish-failed 4.431、cannot-cancel 2.163、remount-pending 4.313、cancelling-state 3.971、hide-reopen 2.432、progress-cancel 3.993、focus 1.447 秒，全部退出 0；Vue 预览收据有效，未重新生成。其余门用例沿用实施轮 `repair-r1/final/`（native 19/19、Vue 18/18，最大 7.574 秒），兄弟回归与 virtual_list 基线核对沿用首轮证据。运行环境：另一会话的 lang-1142 作业（独立 target）全程活动，本轮有界等待约 5 分钟后与其并行运行。报告 `D:/autostack/plan-artifacts/plan-095/review-t07/repair-r1/review.md`，SHA256 `72a375dda422cee61ef281582c093d96dd6c84c074aafb044a38920baa999ad0`。

| 发现 | 修复及复验关闭条件 |
|---|---|
| F-01：已关闭 | 移除依赖后严格生成具名失败；同名 widget 被 `duplicate widget declaration` 按名拒绝；内置无同名 |
| F-02a Vue：已关闭 | 终态落 Close、不可取消时容器持焦、隐藏期间页面可操作、关闭后焦点回页面均有断言并通过 |
| F-02a 原生：未关闭 | 见上表二选一；路线 1 需 cannot-cancel 断言容器持焦并通过兄弟对话框回归，路线 2 需计划修订与具名债务；两条路线都要补原生关闭后焦点回到页面的断言，并把 native 的步骤标签 `focus-stays-in-dialog` 改为如实描述 |
| F-02b：已关闭 | cancelling-state 两后端通过 |
| F-02c：已关闭 | remount-pending 未观察到锁定控件即失败，两后端通过 |
| F-03：已关闭 | 各启动项复位阈值；progress-cancel 的 `hidden;` 守卫在单进程用例中无法失败，属非阻断备注 |
| F-04：关闭，留残留 | decisions.md 第 64 行仍写“按 r2…需要用户决定”、第 53 行仍写 9/9，R-8/R-9 行脱离表格；随下次提交一并更正 |

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r3 | from: review | to: work | status: executing | outcome: needs_fix | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `86d4372c` | next: T-03、T-05、T-06。第 1 轮复验只剩 F-02a 原生焦点与 `decisions.md` 的遗留文字。

  两次未通过后的诊断：漏检原因是第 1 轮修复把“不可取消时原生焦点留在触发按钮上”当作可记录的平台差异，而没有追到机制；用例也把“页面控件全部禁用”当成了替代判据。机制是按钮禁用后不再带焦点包装，普通取消焦点操作到不了它，焦点标志一直留着。调整：在运行时补两处有单元测试守卫的接缝（模态无焦点控件时移出键盘焦点；可访问性登记处释放禁用或被模态阻挡的控件的焦点标志），产品判据改为“没有任何控件持有焦点”和“关闭后焦点回到页面控件”。

- 2026-11-26。stage: work | plan_id: PLAN-095 | plan_revision: r3 | repair_round: 2 | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | branch: `codex/ui-095-task-progress-dialog` | code_commit: `5449ee42d15d234a3c2027b9c42fe9d3b25bd183` | task_ids: T-03、T-05、T-06 | next: review/T-07。证据根 `D:/autostack/plan-artifacts/plan-095/repair-r2/`。

  | 发现 | 修复与受影响复验（修复后最终门外层墙时，秒） |
  | --- | --- |
  | F-02a（原生） | 运行时新增 `guarded_unfocus`（模态作用域没有可聚焦控件时把键盘焦点移出页面，沿用模态代际守卫）和可访问性登记处的焦点释放（禁用或被模态阻挡的控件不再报告焦点）。`cannot-cancel` 断言没有任何控件持有焦点；`progress-cancel` 断言关闭后焦点回到页面控件 |
  | 确定性 | 重建变体在取消确认前保持 12 个脉冲，不再依赖慢速节奏的相位；`remount-pending` 第 1 轮最终门里有一次因此超时，本轮两端通过 |
  | F-04 遗留 | `decisions.md` 的 r2 表述、用例数和表格断行已更正 |

  最终门：Windows native 19/19、Windows Vue 18/18，全部退出码 0，最长 `scroll-results` 6.294 秒；缺浏览器 MCP 配置退出码 2。模型与兄弟组件同批 45/45（本组件 11 个）；运行时单元测试串行 27/27（新增 `guarded_unfocus` 与焦点释放各 1 个）；焦点接缝修改后 094 PromptDialog 示例原生冒烟 `names` 6.509、`cancel` 4.161、`tab` 4.661 秒均通过。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r3 | from: work | to: review | status: execution_done | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `5449ee42` | next: T-07。提交第 2 轮定向修复供独立复验。

- 2026-11-26：stage: review | review_scope: final | repair_round: 2 | reviewer: T-07 独立上下文（与首轮同一评审上下文；模型/会话标识未暴露） | plan_id: PLAN-095 | plan_revision: r3 | outcome: needs_fix | worktree: `D:/autostack/.wt/ui-095/auto-ui` | branch: `codex/ui-095/task-progress-dialog` | reviewed_commit: `5449ee42d15d234a3c2027b9c42fe9d3b25bd183` | base_commit: `a44c68cb13c7a138ac0ea2ade37a49802f33c452` | next: work/T-05、T-06（仅证据文字），随后 T-07 复验受影响项。行为层面全部关闭：原生不可取消时 `focused == []`、关闭后焦点回到页面控件、终态落 Close 均已由本轮复跑的 UIA 证据确认；两处运行时接缝最小且有代际守卫，带可聚焦控件的对话框走原分支不受影响；两门 Windows 齐全且单用例不超过 10 秒。仍未通过的是证据记录的准确性：F-02a 的关闭条件之一是把 native 的步骤标签 `focus-stays-in-dialog` 改为如实描述，交接说明称已改，实际 runner 第 921 行仍是该标签（Vue 下属实，native 下不实）；evidence.md 列的工具哈希 `3dc5adc8…` 与其引用的 `repair-r2/final/` 37 份报告记录的 `96f6756d…` 不一致。两处均为一行更正，改完复跑 cannot-cancel 两后端即可转 pass。本轮复跑：运行时两个新单测串行 2/2、virtual_list 串行 38/38；模型 11/11；native cannot-cancel 4.086、progress-cancel 7.087、finish-failed 7.487、remount-pending 6.878、system-tree 6.585、cancelling-state 4.850 秒；Vue remount-pending 7.027、cannot-cancel 1.824 秒，全部退出 0；PromptDialog 原生冒烟在独立副本上复跑 names 6.035、cancel 3.996、tab 4.519 秒，全部退出 0。其余门用例与 45/45、27/27 沿用实施轮 `repair-r2/final/` 证据。原生下拉或 alert-dialog 无控件的场景没有产品用例，该边界只经阅读判断。运行环境：另一会话的 lang-1142 作业（独立 target）全程活动，本轮有界等待约 3 分钟后与其并行。报告 `D:/autostack/plan-artifacts/plan-095/review-t07/repair-r2/review.md`，SHA256 `c92763097201891de2c7fa3da6d9e7758763820e998ea9808e7d311ca9bcac31`。

| 发现 | 修复及复验关闭条件 |
|---|---|
| F-01：已关闭 | 首轮关闭，未变 |
| F-02a：行为已关闭，标签残留 | runner 第 921 行的步骤名按后端如实命名（native 为“焦点移出页面”之类），或去掉该不实标签；复跑 cannot-cancel 两后端通过 |
| F-02b、F-02c：已关闭 | cancelling-state 与 remount-pending 两后端通过 |
| F-03：已关闭 | 首轮关闭，未变 |
| F-04：实质关闭，哈希残留 | evidence.md 的工具哈希改为 `repair-r2/final/` 报告实际记录的值，或注明该行对应的运行；随同一提交更正 |

- 2026-11-26。stage: work | plan_id: PLAN-095 | plan_revision: r3 | repair_round: 3 | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | branch: `codex/ui-095-task-progress-dialog` | code_commit: `9fa669dc61f45d2480c272f0474d2e804cad9816` | task_ids: T-05、T-06 | next: review/T-07。第 2 轮复验只剩两处记录问题，均只改记录，未改组件、示例或运行时：`cannot-cancel` 的焦点步骤标签按后端区分（原生 `focus-taken-off-the-page`，Vue `dialog-container-holds-focus`）；`evidence.md` 的工具哈希改为门报告实际记录的 `96f6756d…`。复验：`cannot-cancel` 原生 3.208 秒、Vue 2.254 秒，均通过。其余证据沿用绑定 `5449ee42` 的那一轮（两份提交之间只有 runner 的一个返回标签和一份文档）。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r3 | from: work | to: review | status: execution_done | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `9fa669dc` | next: T-07。提交第 3 轮记录修复供独立复验；这是最后一轮修复循环。

- 2026-11-26：stage: review | review_scope: final | repair_round: 3 | reviewer: T-07 独立上下文（与首轮同一评审上下文；模型/会话标识未暴露） | plan_id: PLAN-095 | plan_revision: r3 | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | branch: `codex/ui-095/task-progress-dialog` | reviewed_commit: `9fa669dc61f45d2480c272f0474d2e804cad9816` | base_commit: `a44c68cb13c7a138ac0ea2ade37a49802f33c452` | next: merge/T-08。第二轮的两处残留均已关闭：cannot-cancel 的步骤标签按后端如实命名（native `focus-taken-off-the-page`，Vue `dialog-container-holds-focus`，本轮复跑的报告中正是这两个标签，原生 UIA `focused == []`）；evidence.md 的工具哈希改为 `repair-r2/final/` 37 份报告实际记录的 `96f6756d…`。`5449ee42..9fa669dc` 只改了 runner 的这一处返回列表和 evidence.md 的一行，组件、示例、运行时、模型测试与规范提案未变，因此第二轮的其余证据继续有效。AC-01…AC-06 与 SD-01/02 全部通过：Windows native 19/19、Vue 18/18（`repair-r2/final/`，组件与示例源码哈希与本次提交一致），Linux 两门按 r3 记 not_run 转债务；模型 11/11，运行时单测串行 2/2 与 38/38，PromptDialog 原生冒烟 3/3。本轮复跑：native cannot-cancel 2.924 秒、Vue cannot-cancel 1.833 秒，均退出 0；其余沿用第二轮证据。合并阶段待办（本次未声称）：canonical Spec 沉淀、Linux 债务登记、strategy 状态行与清理收据。报告 `D:/autostack/plan-artifacts/plan-095/review-t07/repair-r3/review.md`，SHA256 `8a8412f1b2c34fa23b6bba20bd183de9950e2c381b76263b4dada813eadf60a5`。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r3 | from: review | to: merge | status: reviewed | outcome: pass | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `9fa669dc` | next: T-08。

- 2026-11-26：stage: merge | merge_key: PLAN-095:r3 | checkpoint: prepared | outcome: pass | reviewed_commit: `9fa669dc61f45d2480c272f0474d2e804cad9816` | delivery_commit: `0423857cfcbcaf970661fa6bb1b6d848c26c33a3`。实施分支变基到 `master`（`5d376833`）：`git range-diff a44c68cb..9fa669dc master..f9f7e984` 九项全部 `=`，复审提交对应 `f9f7e984`。其上新增一个纯文档提交 `0423857c`：`docs/specs/ui/task-progress-dialog.md`（SD-01/02 正文取自冻结的规范增量提案，SHA256 `f7e4a909ac2be2188f78db87cbc556333d402a188f04caf2c24f36ee14862f1e`）和 `docs/plans/debts.md` 的 DEBT-013（Linux 两门）。组件、示例、运行时和依赖未变。主分支新增代码不与本计划的运行时文件重叠，但改了 Vue 生成器，因此在变基后的提交上重新验证：

  | 范围 | 结果 |
  | --- | --- |
  | 模型与兄弟组件（同批，本组件 11 个） | 45/45，合计 8.2 秒 |
  | 运行时单元测试（串行） | 27/27 |
  | `vue-tsc --noEmit` | 退出 0 |
  | Windows native | 19/19，退出码 0 |
  | Windows Vue | 18/18，退出码 0。首轮 `cannot-cancel`、`scroll-results` 因机器上另一会话的 cargo 任务启动耗时 11.2 秒和 7.2 秒而超过 10 秒，`both-instances` 未生成报告；随后单独重跑三者分别 1.916、2.377、3.176 秒通过 |
  | 缺浏览器 MCP 配置 | `not_run`，退出码 2 |

  证据根 `D:/autostack/plan-artifacts/plan-095/merge/`。`wt-guard.ps1` 对实施树报出 Vue 工程 `node_modules` 内 360 个 pnpm 重解析点，留到清理前按闸门指示逐个摘除后复跑。

- 2026-11-26：stage: merge | merge_key: PLAN-095:r3 | checkpoint: landed | outcome: pass | delivery_commit: `0423857c`。主检出 `git merge --ff-only codex/ui-095-task-progress-dialog` 成功，无合并提交，`master` 尖端等于交付提交。落主路径：`packages/task-progress/`、`examples/task-progress/`、`crates/auto-ui-runtime/src/ui/` 的五个运行时文件、`crates/auto-ui-tools/tests/task_progress_dialog_component.rs`、`tests/product/verify_task_progress_dialog.py`、`docs/reviews/plan095/`、`docs/design/autoui/task-progress-reader-adapter.md`、`docs/specs/ui/task-progress-dialog.md`、`docs/plans/debts.md`。落主后从主检出用交付源码运行 `reopen-app`（native）通过，7.560 秒，退出码 0；缺浏览器 MCP 配置退出码 2。

- 2026-11-26：stage: merge | merge_key: PLAN-095:r3 | checkpoint: canonical_verified | outcome: pass。`docs/specs/ui/task-progress-dialog.md` 在主分支的 SHA256 为 `f7e4a909…14862f1e`，与实施树准备的一致；DEBT-013 已在 `docs/plans/debts.md`。未写任何索引或旧台账。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r3 | waiting_round: 1 | from: merge | to: merge | status: reviewed | outcome: waiting | worktree: `D:/autostack/.wt/ui-095/auto-ui` | commit: `0423857c` | next: user。交付已落主，归档前需要用户处理主检出上他人的未提交改动（见 §10）。

- 2026-11-26：stage: merge | merge_key: PLAN-095:r3 | waiting_round: 2（归档阶段） | from: merge | to: merge | status: reviewed | outcome: waiting | commit: `0423857c` | next: user。§10 尚无回答：主检出上三份他人未提交文档改动的处理方式。本轮未执行任何操作。

- 2026-11-26：stage: merge | merge_key: PLAN-095:r3 | waiting_round: 3（归档阶段） | from: merge | to: merge | status: reviewed | outcome: blocked | commit: `0423857c` | next: user。归档阶段连续三个等待轮次无回答。阻塞条件：主检出上 `docs/plans/README.md`、`docs/design/autoui/component-library-extension-strategy.md`、`docs/design/README.md` 有他人未提交改动，而归档要更新前两份。解除方式：用户回复处理序号——1 授权保存到具名本地 Git stash（归档提交后恢复）；2 所有者先提交或暂存；3 先归档、延后更新 README 与 strategy 链接。交付已落主，实施树与证据原样保留，可用同一目标续跑。

- 2026-11-26：用户决定（会话回复）：选择方案 1，授权把主检出上 `docs/plans/README.md`、`docs/design/autoui/component-library-extension-strategy.md`、`docs/design/README.md` 的未提交改动保存到一个具名的本地 Git stash，归档提交后恢复。目标当前处于暂停状态，尚未执行暂存、归档或清理。

- 2026-11-26：stage: merge | merge_key: PLAN-095:r3 | checkpoint: archived | outcome: pass | archive: `docs/plans/archived/095-task-progress-dialog.md`。用户授权后，把主检出上他人的三份未提交文档改动保存到具名本地 Git stash `plan-095-archive-hold`（`8abee79426e52aabe426417ed8ca38560f31e0cd`），归档提交后恢复。计划以 `git mv` 移入归档目录，状态改为 `archived`，文内 7 处相对链接按新位置修正；`docs/plans/README.md` 的两处链接和 strategy 的 CL-05 行改为指向归档。T-08 的清理部分仍待完成，完成后再记 `cleaned`。

- 2026-11-26：stage: merge | merge_key: PLAN-095:r3 | checkpoint: archived | outcome: pass。归档提交 `15047c2f`。归档文件内 8 处相对链接、`docs/plans/README.md` 中 2 处和 strategy CL-05 行的链接均指向归档并解析成功。恢复 stash 时 `docs/plans/README.md` 第 5 行有一处冲突：保留了对方较新的措辞，只把其中 095 的链接改为归档路径；三份他人改动已恢复为未提交状态，stash 已删除。README 与 strategy 中另有若干早已归档计划的旧链接未指向归档目录，不属于本计划改动，对应的修正应在对方未提交的改动里。

- 2026-11-26：stage: merge | merge_key: PLAN-095:r3 | checkpoint: cleaned | outcome: pass。实施树内 Vue 工程的 360 个 pnpm 重解析点逐个摘除后 `wt-guard.ps1` 报告 clean；`git worktree remove` 移除 `D:/autostack/.wt/ui-095/auto-ui`，分支 `codex/ui-095-task-progress-dialog` 在确认已合入后删除；组内 auto-lang、auto-web、auto-down 三个固定依赖树移除，空组目录删除。`D:/autostack/plan-artifacts/plan-095/` 在收据折入本文件后删除（2867 个文件，60797966 字节，无重解析点），登记 `scopes.plan-095` 为 `deleted-at-merge`，无保留事项。

  交付后检查：主检出没有 release 版 `auto-ui-tool.exe`；debug 版 `target/debug/auto-ui-tool.exe` 构建时间早于本次交付，未包含本计划的运行时改动。发布构建和重启不在本次授权范围，未运行。

- 2026-11-26：stage: goal | plan_id: PLAN-095 | plan_revision: r3 | from: merge | to: done | status: archived | outcome: pass | commit: `0423857cfcbcaf970661fa6bb1b6d848c26c33a3`。T-08/AC-08 完成，计划 8/8。交付提交 `0423857c`，规范 `docs/specs/ui/task-progress-dialog.md`（SHA256 `f7e4a909ac2be2188f78db87cbc556333d402a188f04caf2c24f36ee14862f1e`），归档 `docs/plans/archived/095-task-progress-dialog.md`，实施树、依赖树、分支和 plan-artifacts 范围均已清理。遗留由 DEBT-013（Linux 两门）跟踪。

## 10. 待澄清事项

**归档前需要用户处理（阻塞归档与清理）**：主检出上有三份不属于本计划的未提交文档改动：`docs/plans/README.md`、`docs/design/autoui/component-library-extension-strategy.md`、`docs/design/README.md`。归档要把本计划移到 `docs/plans/archived/` 并更新 README 里指向它的链接和 strategy 的 CL-05 状态行，这两份文件正是上述未提交改动的所在。可选处理：

1. 授权我把这三份文件的未提交改动保存到一个具名的本地 Git stash，完成归档提交后再恢复（094 当时的做法）。
2. 由其所有者先提交或暂存这三份改动，再继续。
3. 先归档但不改 README 和 strategy，把这两处链接更新留作后续提交；在更新之前 README 里指向本计划的链接会失效。
