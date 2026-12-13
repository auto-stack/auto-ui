# AGE：M2最后缺口与M3首轮预研

2026-11-05，设计v1。用户询问两AG计划后距M2多远并授权规划下一步；本轮只规划，不实施/建树/创建agent。M2与M3/M4定义沿既有决议。

## M2完成条件与本轮源码核查

AG020是目录更名维护任务，不增加M2功能，不是M2完成前置。AG021原合同已承担M2-01..10、G-M01..09和原两游戏/12项22入口47变体兼容/离线/独立final的收口；只有原必需门真正关闭才能认领M2，不能用两份Plan archived代替。

048 delivery cd1e161a、049 delivery b7f01267、019 delivery3daf2eb均已落主/归档；本轮观察auto-ui e02ca9f8、ag-examples f44f7e8。049 canonical node-mixed-ui-2d-3d.md（SHA前16=8967cc6c8cf87f0a）明确不支持非root def区域、区域条件隐藏/卸载代次等；AG021 G-M07与AC-04仍要求这些寿命行为。048/049 final记录均为实现同会话，未见独立上下文补证。

实际源码还显示：driver `src/node_mixed.rs::parse_mixed_artifact`拒绝非root；`enqueue_region_click`按区域名和实例0派发；`node_mixed_host.rs::MixedHost`持固定s2d/s3d，`absorb/refresh_mounts`依赖REGION2/REGION3及固定layout key，尚非任意作者区域/组件实例驱动的公共装配；这些是静态观察，本轮未跑新反例。不能由旧夹具绿推导改名/重复实例/挂卸已支持。

新增[UI054](../../plans/054-age-mixed-regions-components-and-lifecycle.md)补M2真实缺口：metadata驱动区域装配、普通use组件实例、条件挂卸/代次、布局输入/原生证据，保现有profile和旧源身份；完整最小链先证后实现，并在独立final对新候选及复用048/049必需能力重新核验，不倒签旧记录。尚未实施的[AG021 r2](../../../../age-examples/docs/plans/archived/021-age-mixed-ui-2d-3d-application.md)增加054前置，G-M01..09/AC与原预算分母保持，不能以缩样例绕过缺口。

M2剩余还有原生编辑OS20/34、旧runner/历史来源与批门等具名边界，沿019 canonical保留。AG021 T-06逐条说明“当前必需”“可证等价复用”“历史保留/另owner”的证据和依据；缺少必需证据不称完成，不自动批准豁免。M1标签映射等历史身份不得重打或改SHA来造关闭。AG021实际交付且全部必需门齐后可收M2，不需等国风游戏、three.js扩展或M4。020在此后的既定维护窗口另行实施。

## 预算单位与支持域

048/049当前UI profile是1000 VM steps/回调、累计100k、8实例、32元素/def、4文字槽×64B、队列64；049区域4/def、8场景元素/区域、边长640。新054拟在不提高旧额前提下约束应用活区域总量至4，支持实例化/挂卸，不凭每实例复制额度。旧公共game profile的32credits/物理32/128行等独立保持；VM steps、服务credits、CPU时长与GPU资源不是同一单位。最终支持/错误/容量映射在054 T-02冻结，兼容/超界负控须真执行，不静默抬额或隔帧省业务。

## M3首轮：现在规划，可并行准备

| 合同 | 责任与输出 | 执行边界 |
|---|---|---|
| UI054 | M2混合区域组件/寿命/原生接线补齐，独立核验实际候选 | 先完整链先证，不扩完整生产UI/Schema；AG021正式消费等其交付 |
| [UI055](../../plans/archived/055-age-m3-topdown2d-feasibility-and-capacity.md) | 已交付有界研究：通用对象无地面最小链 bounded-go；完整铺地图元与角色35-credit组合 no-go | [实际边界与AG022输入](../../specs/auto-graphics/topdown2d-feasibility.md)；不认领M3产品能力 |
| [AG022](../../../../age-examples/docs/plans/archived/022-age-m3-farming-slice-and-threejs-inventory.md) | 国风种田首个可玩切片合同/素材许可与2DHD选项；固定three.js目录逐项差距/owner/依赖/首批候选 | 只读引擎；可独立盘点，最终容量建议消费055结果，不制造游戏实现/三维效果或另取一串ID |

UI取号时主.next-id仍050，但主archive已有050/051，注册UI052树里有本仓052/053在途合同；本轮排除外仓OS同号，独占锁下核主/归档/各注册树本地号后取054/055，next056。AG取022，next023。不覆盖052/053或替其簿记。

本批均仅规划。055和022的准备不等待054/AG021/020；正式M3产品能力发布仍按既定阶段/合同核M2收口，研究/候选不是授权绕过M2。M4 AutoUI/ACE融合等待Schema成熟且旧编译器替换实际启动；不在本批扩旧手写UI parser成生产全量UI。新M3预研输出不进入AG021验收，也不改变AG020时机。

现场末次更新：AG021原实施方已记录T-01/02准备完成（executing/r2/2-10），唯一ag-021树存在、T-03等待054；本轮未创建或接管该树。其报告049布尔文字高槽越界/子场景依赖父UI重绘两问题，已纳入054 T-01核实及T-02/05关闭，暂不以本会话新实测认证。原准备进度/材料和记录保留，导航按此现场更新；本批054/055/AG022仍仅规划。

2026-11-05 UI055交付更新：本页055链接已指向同号研究归档；[当前可行性与容量结论](../../specs/auto-graphics/topdown2d-feasibility.md)给出通用无地面原型 bounded-go、完整铺地图元/角色同回调交互 no-go，以及数组编码与原预算边界。055的规划状态已由实际研究收据替代；AG022/058及M2依赖仍按各自合同和实交付判断，不将研究当完整产品能力。
