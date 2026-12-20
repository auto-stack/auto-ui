# 组件与Store实例所有权（component and store instances）

> PLAN-041 交付合同（SD-01/SD-04）。同型 child 的 model/props/handler
> receiver 按实例归属；store 按 App 实例共享、跨 App 默认隔离；owner 退出
> 只释放自己；迟到回调不重定向。分类：feature ｜ 状态：active ｜ 来源计划：
> docs/plans/041-component-and-store-instance-ownership.md

## 1. 实例身份与状态对象（C-01）

- 实例身份 = `<父实例路径>/<widget名>#<调用位 key | 本帧位置序号>`。调用位
  `key:` prop 存在时身份随 key（keyed 重排保身份）；未 keyed 按本帧位置序
  （旧位置语义，**不承诺任意移动保身份**，§10.2）。
- 每个调用位实例持独立 `GenericInstanceData` 堆对象（`<Child>_State@<token>`）：
  种子集 = resolved props（父传 + 声明默认 + 父同名同步一次性）+ model 默认，
  外加隐藏字段 `__auto_parent`（VmRef→父态对象）与 `__auto_root`（VmRef→App
  根态；root 自引用）。字段集 = model ∪ 声明 props ∪ 种子键 **并集**
  （step-2 定格名单不完整——step-3/4/4b 的追加必须并入，否则 prop 默认字段
  不落实例对象）。
- model 字段仅分配时播种（PLAN-536 T8 纪律延伸：handler 写入跨帧存活）；
  **声明 props 每帧重播种**（值变化才 `bump_path`，PLAN-045 T-02 纪律）。
  相同类型/字段名不是共享理由：plan-320 的同名根态同步通道随合并态退役，
  父→子走 prop 通道、子→父走 emit。
- **msg 型回调 prop**（`on_close: msg`）不进入自有字段集——裸名调用保函数
  符号解析（pre-split 形状）；若被状态改写劫持，链接器解析 `<W>_State.on_close`
  类型化符号 → link 失败（widgets-gallery SettingsPanel 实录）。
- 挂载/卸载 = 帧内登记（`ensure_child_instance` 插入 seen 集）；上一帧在册
  本帧缺席 → 帧末释放（堆 stake 反押、Init 记录清除→重挂载重 Init，os-config
  身份语义按实例成立）。memo 命中跳过子树遍历时以 owner 前缀重放存活标记
  （`memo_hit_replay_instances`，漏标=误释放活动实例）。

## 2. receiver 与派发（C-02）

- 视图读：子视图 builder 的 `override_state_obj_id` 指向实例对象；字段缺失
  回落 root（store/父属字段在根解析，提供链语义）。
- handler 派发：`call_handler_for(widget, event, state_obj_id)` receiver
  参数化；实例限定事件（`DynamicMessage::TypedInst`，实例子树绑定产生）按
  identity 解析实例对象；iced Send 边界经 widget 名内嵌 U+0001 标记过界、
  派发入口剥离（与 `@seq` 装饰同款约定）；MCP 派发面同约定。
- 名字合成派发（`on_with_input_for` / `call_widget_handler`，instance=None）：
  该件名恰有**一个**存活实例 → 路由到它（验收通道真实意图）；0 或 ≥2 个
  存活实例保持 root legacy（歧义不由通道静默裁决）。
- **迟到事件（PLAN-051 修订）**：identity 查找 miss 时，MCP/派发面先按件名做
  存活解析（恰一个存活实例 → 重定向它——视图携带的 `TypedInst.instance`
  是页名而 `child_instances` 键为键控身份，格式脱不再丢合法交互）；
  0 个存活 → 事件丢弃 + 诊断（真迟到）；≥2 个存活 → 丢弃（歧义不静默
  裁决）。进程内 `Component::on` 面保持严格 identity 合同（不重定向
  同名新实例，§5.2 合同 4）。
- 具名边界：parked 在途重入守卫按 `(widget, handler)` fn 名键——同名 handler
  的两个实例不能并发各持一段（pre-existing PLAN-702 语义，未随本包改键；
  需要并发段时另立调度面合同）。

## 3. App 级共享与隔离（C-03）

- **store（VM 轨）**：STORE_GLOBAL + `__module_init` 每 bridge 一次 = 每 App
  一份；跨 App 天然隔离。子件 handler 体内 `store.Method()`/`.store.X` 与
  父属字段统一经 `__state.__auto_root.<f>` 指向共享态（`router.param` 同跳）；
  emit 账面（`__emit_msg`/`__emit_payload`，三写点：桥函数体、空体引号
  handler 两路）同跳落根。派发器消费 emit 槽并调用实际父实例的绑定。父
  handler 同步发出的下一条消息在同一次输入内继续沿该实例的父绑定派发。
  一跳只消费一次，未绑定的消息终止，根处理器结束后清空待发标记。
- 方法归属路由（Plan 370/446）不变；实例不静默分叉 store。
- **store（Vue 轨）**：store composable 呈厂形——state refs/watchers/sibling
  facades/SSE/timer 守卫/accent bootstrap 全部在 `create{Name}Store()` 内
  （每 App 上下文一实例）；`use{Name}Store()` 签名不变，`inject('__autoStoreContext')`
  命中 → `ctx.use(name, factory)`（同 App 单例共享），未命中 → 懒初始化模块
  单例 = **具名 legacy 边界**（无 context 的挂载/纯模块消费；新多 App 路径
  不得依赖它）。`main.ts` 与 gallery `mount()` 工厂 `installAutoStoreContext(app)`
  ——每个 createApp 挂载一个 context；两个同名 App 隔离。
- 显式共享（跨 App 共享 owner）走 context 注入端口（mount 时注入外部
  context）；无隐式跨 App 共享。

- **受检 Iced 路由（PLAN-121）**：应用挂载持有 Store。Store 身份由已解析的包模块
  和声明确定。外壳与路由页在 `Init` 和事件处理前读取应用值，成功的受检帧提交
  Store 变更，并刷新同一应用的其他消费者。页面本地字段随页面重挂初始化。
  页卸载撤销该页的写入资格，应用关闭清除 Store。并行的同名应用各持一份。
  处理期间 Store 版本变化时，旧候选状态以 `ace.desktop.shared-store` 拒绝。
  页面本地字段与 Store 字段同名时，直接字段绑定读取页面值，限定到 Store 的绑定
  仍读取应用值。

- **受检 A2Vue 路由（PLAN-121）**：生成器为 Store 路由选择受检 widget 事件执行体。
  外壳在已有 AutoStoreContext 的应用生命周期中持有受检 Store。独立挂载外壳时也会建立
  应用作用域。页面导入按同一个包模块和声明取值，跨页面只传递值，页面各自拥有文本
  和集合。页面卸载取消请求、计时器和 Store 订阅。应用释放时清空 Store，
  挂载结束后的事件和回报均不能提交。

## 4. 资源与生命周期（C-04）

- 实例释放 = 反押全部字段 stake + `__auto_parent`/`__auto_root` 引用 stake +
  对象 stake；堆对象由常规 RC reaper 回收（id 单调不复用）。
- 播种/重播种配平沿 materialize 协议：`materialize_init_value` 自带容器
  retain，**不得再 `stake_state_value` 叠加**（双押 = 卸载后泄漏，plan841
  compound 实录 rc=2）。
- Tick/订阅（PLAN-654 InstanceTimeSource）与主题 scope（PLAN-031 ThemeScope）
  分属既有机制，不随实例分裂改键；组合验收引 plan033_b1/theme_scope 系。
- **Vue 轨资源 owner（PLAN-057 SD-02 增量）**：store 实例 effect（SSE 连接/
  timer/watcher）在 factory 内经 `__autoOnCtxDispose` 登记进所属 App store
  context；context 按 owner App 记账（`own`/`releaseApp`，`app.onUnmounted`
  钩子与显式 unmount 释放去重），**最后 owner 退出即释放全部 effect 并清
  实例 memo**。legacy 无 context 消费保持 page-lifetime（不释放）——具名
  边界不扩权。运行语义细目见 vue-app-store-live-isolation.md §3。
- 042 正式出口：实例身份串、实例态对象 id、`__auto_parent`/`__auto_root`
  端口、帧登记/释放语义、`child_instance_identities()`/
  `read_instance_state`/`write_instance_state`/`on_with_input_for_instance(_type)`
  即 reload/schema/effect owner 研究可消费的实例描述面；不预发完整 reload 能力。

## 5. 验收锚点

编译到 Rust 的路由根（PLAN-060）：页面 Init 经过根的子消息包装臂派发，
因此初始化产生的 store 更新与普通页面事件一样回写对应 canonical store。
根无自身周期定时器时，将当前 outlet 页的单一定时器间隔及包装后的消息
提供给原生 runner；非活动页不被该入口轮询，无匹配路由返回 None。
根自身定时器优先、每组件仅暴露首个定时器的既有边界不变；这不扩展为
父子多定时器调度器，也不改变 VM 的实例时间源。

- 永久 fixture：`crates/auto-ui-runtime/tests/fixtures/plan041_instances/`
  （同型双计数 keyed a/b + 动态 key 交换 + show_b 条件卸载 + 共享 P041Store）。
- Oracle：`crates/auto-ui-runtime/tests/plan041_instance_ownership.rs` —
  t01 控制 / t02 props+model 隔离+store 共享 / t04 keyed 重排身份 / t04 卸载
  释放+存活续作+迟到丢弃+重挂载全新。
- Vue 厂形契约：`test_plan041_store_factory_and_context_facade`（compiler）。
- **覆盖边界（PLAN-057 更新，如实）**：041 交付时 Vue 轨验收为生成契约级，
  无挂载浏览器运行——该缺口已由 PLAN-057 关闭：浏览器活体隔离与资源退出
  为实证合同，见 docs/specs/runtime/vue-app-store-live-isolation.md（e2e
  入口与其 §5）；本文 Vue 轨生成契约级断言继续有效。
- 兼容面：根桥读面（`read_state`/`read_all_state`）仍 root 锚定；plan370/
  442/622/841/905-8/063/058/musk-p053-8 原义务套件全绿（oracle 更新至实例态
  读取通道，义务本体不变）。

## 6. Reload 提交下的实例迁移（PLAN-056 SD-02 增量）

- 候选提交时旧桥全部存活身份按 `read_instance_state_all` 读出、跨桥重物化
  （`rematerialize_from_old`，容器深拷进新 VM 防悬垂）、`import_child_instance`
  预播种进新桥（parent 先指新根，首帧 `ensure_child_instance` 命中既有记录
  时修正 parent ref 链）。
- 迁移实例的 Init demand 预置 Done——keyed 重排/提交**不重放 Init**（每身份
  每代际一次的 536 挂载语义保持）；卸载重挂仍重 Init。
- 已删除 widget 类型的身份 tombstone：迟到事件丢弃 + 诊断，不重定向/复活。
  未再挂载身份经常规帧扫释放 + tombstone。
- 实例 model 字段 typed 迁移（同名不同类型 = 整候选拒绝保旧）；prop/seed
  键由父通道每帧重播按名保值；新 model 字段按新定义默认补位。
- 旧桥 busy（parked/CPU continuation）时提交被拒保旧、下拍重试。

## 7. 异步续体的实例与宿主归属（PLAN-068 SD01）

- HTTP 与 CPU 分帧续体保留派发时的 receiver 堆 id。子件本地 model 仍写
  自己；`router.push/back` 的隐藏宿主槽经 `__auto_root` 写所属 App，根件
  通过自引用使用同一路径；没有按件名复制路由字段的回落。
- 实例卸载在字段引用释放前取消以其原始 receiver 挂起的任务（含等待凭据、
  栈份额与 busy 镜像），移除该 receiver 的排队写事件；相同文本 key 重挂后
  使用新堆 id，旧请求不能导航根或改变新实例。已完成的前缀副作用不回滚。
- **取消的属主维度（PLAN-079 SD-01 增量，D1 定谳）**：parked 段取消按
  `(fn_name, owner_state_id)` **二元匹配**——`owner_state_id` 为派发时
  receiver 堆 id（7d3a73aa 起 ParkedTask 自有）。实例卸载只取消属主为
  本实例的段；同 fn_name 的其它实例段原样存活（跨实例同名 handler 是
  常态——每张书卡同 fn_name）。取消按 fn_name 全局首匹配的旧语义已废：
  它会错杀活实例的段，受害者为最后活段时 VM 误判"全部结束"→ 会话无
  host 退出请求而自返，或与 `rc_release_task_stack` 清账竞争静默消失
  （七臂 B/C 自返 + run81/86 静默形态根因）。
- 续体成功完成后统一处理路由参数、返回请求和视图 memo 失效；失败后已有
  可见状态也失效重建。状态已写入不等于完成可见投影。
- 永久入口 `tests/plan068_routed_continuations.rs` 使用真实延迟 HTTP、实际 CPU
  让出、路由 child 的实例态和 rendered View 作 oracle；包括双同型实例共享
  Store、跨 App 隔离、卸载/重挂迟到控制。原 `(widget, handler)` 在途重入限制不变。
- PLAN-079 D1 永久反例：`ui::vm_bridge::tests::f2_teardown_cancels_only_owner_
  parked_segments`（两实例同名 handler，A 卸载 → B 段存活 + 无"全部结束"
  误判）与 `f2_multi_instance_random_teardown_keeps_live_segments`（≥8 实例
  随机卸载 N 轮：活段守恒 + 受害者挂载 stake 恰释放一次 + 根态 RC 不被
  teardown 触碰）。

- Send/MCP 消息先按 U+0001 分离件类型与不透明实例地址，再仅在类型段解释
  `@seq`；实例地址内的 `@`、路由斜杠和 key 数据必须原样保留。显式 instance
  参数优先于 carrier，但 carrier 的类型段仍先剥离，不能把地址拼入 handler 名。
  永久反例使用真实 View 绑定产生的路由 HTTP/含@key消息，以及实际 Iced
  生产转换/系统动作入口；仅手传 instance 参数不能替代该 Send 边界覆盖。

## 8. 输入绑定注册与值写投影（PLAN-069 SD-01）

- `input`/`textarea` 的 `value:` 绑定注册键 = **状态字段路径的投影名**，与视图
  读通道同口径：
  - 直 field（`.q`、`input`）→ 裸字段名；
  - 嵌套 store 路径（`.store.q`、`.StoreName.q`——store 字段合并进根态）→
    展平后的根字段裸名；
  - 非 store 别名的真嵌套对象（`.note.title`）**不展平**（保持不注册）。
  绑定事件（oninput/onchange/onenter）首个命中优先，首匹配语义不变。
- 绑定写回顺序与读通道一致：**实例对象优先，实例无该字段回落根态**。页模型
  字段（实例所有）写实例；展平 store 字段（根态合并）写根。
- 一次性键入 = 整体替换该字段值（类型按字段现值保值），不做追加。
- 永久反例：`crates/auto-ui-runtime/src/ui_tests/plan069_synthetic_input_tests.rs`
  （嵌套 store 绑定注册/写入、直 field 对照、二次键入替换、handler 读回同值）。

## 9. 路由导航后的页实例重建与跨导航派发可达（PLAN-081 SD-03）

- **路由导航（含 back/forward）后，routed 页实例完整重建**：导航提交即
  解析目标 route_id 并以新参数发起页实例装载——不沿用旧实例的状态对象，
  不容忍"参数丢失→Init 拉取失败→loaded=false 持久于稳定状态对象"的
  mount-once 语义（T-04c-17 定谳：route param 丢失即永久空页，W-07 原始
  症状）。装载参数守卫 + 失效重派发（T-04c-18）为最低要求。
- **跨导航 handler 派发可达**：导航后的页内 handler（TapParagraph 等）
  经 find_view_by_path 下降必须命中真实节点——视图投影中的锚点/标记件
  （如 ScrollAnchorMark）在枚举层**透传展平**，不得占据子件层级使路径
  下降断链（T-04c-19 四层根因：vnode_converter 与 view_to_vtree 双变体
  对齐后，press 派发 ActionResult、①③⑤ 叶 live 打通）。
- 永久锚点：`crates/auto-ui-runtime` 出口一致性检查器（probe/vtree 路径
  一致）+ 009 消费回归真 harness W-07 五叶与 S06/S07 四叶（t05-run10：
  全绿、零进程死亡，results.json auto sha256 8d7dc2cf…/tool b59d358f…）。

## 10. 受检列表模型与非路由应用 Store（PLAN-120）

- **显式 list 字面量归一**：store prep 取声明 `var <field> list = [ … ]` 的列表
  初值（可跨行），按元素推断 `List<E>`；记录字面量按字段合成记录类型
  （`TabsRow` 这类），个别元素缺某键时由其它同构元素定型。键序不同或同键
  类型冲突保持原样，由 AGE 具名拒绝；既有 `[]T` 与空 `= []` 的归一结果不变。
- **宿主整体填充的无注解列表**：显式 `list` 推不出元素类型、且 handler 里被
  `json.*`/`Http.*`/`fs.*` 的结果整体赋值时，归一到动态空列表（`[]str = []`），
  初值只作装载前占位并去掉；没有整体赋值的同形字段保持原样。执行面按 `Dyn`
  元素解释，记录字段经动态行投影读。
- **非路由应用按包绑定 Store**：入口以 `use <模块>: <Store>`（或别名
  `use store: <Store>`）导入同目录纯 store 单元时，受检视图持有应用级 Store。
  既有路径优先；旧路径派生不出 handler 时由非路由 store lane 接管
  （`Ok(None)` 仍交给普通 lane）。接管用入口原始源装配包单元（调用方传入的
  Vue 组件面 prep 源抹掉了 `use` 行并可能丢弃 store 块），经 `prepare_page`
  后外壳持有 Store；无路由外壳不引入 `vue-router`、不装 Outlet。两个同名应用
  互相隔离，卸载重挂得到新 Store，旧实例的事件拒绝。
- **永久证据**：`p120_explicit_list_literals_are_typed_from_their_initializers`、
  `p120_heterogeneous_list_literals_stay_as_authored`、
  `p120_host_refilled_untyped_lists_become_dynamic`、
  `non_routed_app_that_imports_a_store_owns_an_application_store`（AutoUI）；
  既有应用的生成物前后对照见 PLAN-120 §9。

## 11. Native Rust 静态子组件的回调（PLAN-179 SD-01）

- 同一父组件的各个可持久化静态子组件调用位持有各自的状态字段和消息转发。视图发出的消息派发到对应子实例。
- 子实例依次发出的回调在转发后消费一次。回调按该调用位上绑定的父消息转发，并保留原 payload 类型。未绑定的回调终止于当前实例。编译生成的 Rust 时，非法父消息绑定给出具名诊断。
- 原生静态调用位采用源码位置顺序，循环内多行的状态与 keyed 重排沿已有运行合同。

## 12. Native Rust 多 Store 归属与调用位 key 实例身份（UI-284）

- **多 Store 显式归属与无 store 子件**：`collect_route_store_bindings` 将每个组件文件导入的全部 `(字段别名, store 型名)` 写入 `WIDGET_STORES`（首个为 `"store"`，其余按模块别名）。多 Store 工程中未导入 store 的组件显式登记为空向量，`compile_at_file` 不再覆盖注入最后一个 store（单 Store 工程保留既有默认 `"store"`）。`child_store_sync_pairs` 在 `on()`、`view()`、`__apply_route`、`OutletRoute::Multi` 与循环子件之间按精确别名配对同步，`ensure_child_store_aliases` 为父组件补齐子件所需别名，`state_snapshot()` 遍历全部已注册 store。跨工程重编译前通过 `RustGenerator::clear_project_caches()` 清空全部线程局部表。
- **调用位 `key:` 实例身份与过期消息守卫**：除非子组件显式声明 `key` prop（`component_keeps_key_prop`），否则调用位 `key:` 从构造参数和属性同步中剥离，不污染组件模型字段；普通记录字段（如 `e.key`）保持 JSON 键访问。带 `key:` 的持久子组件拆分为 `__new_uninit` / `__init_after_sync` / `__sync_keyed_children`，持有 `__key_<field>` 与 `__gen_<field>`，消息包装携带 `u64` 代次并在 `on()` 中按 `if __msg_gen == self.__gen_<field>` 丢弃旧 key 的迟到消息；重建时先注入父级 live store 再执行 `__init_after_sync()` 并回写。同名并列子组件各自持有独立字段、代次和消息变体。
- **已知边界**：当前 `__sync_keyed_children()` 在父级 `active_id` 变更时会急切重建并初始化所有动态 keyed 子分支（后续可按条件分支惰性化）。
