# AGE 2D Phase 12 架构设计：RPG 内容生产中台 & AI 辅助编辑工作台 (`Studio 7.0`)

- **状态**: 已冻结（Phase 12 基准规范）
- **关联路线图**: [age-2d-godot-parity-roadmap.md](./age-2d-godot-parity-roadmap.md)
- **实施计划**: `PLAN-259` (`auto-ui`), `PLAN-127..129` (`age-examples`)

---

## 1. 架构决策冻结 (`D-2D-38` .. `D-2D-42`)

### `D-2D-38`：可视化剧本对话图 (`DialogueGraph2d`)、静态拓扑检查与 AI 双语人设扩写 (`AiDialogueAssistant`)
- 定义 `PortraitEmotion`（`Neutral | Happy | Angry | Sad | Surprised | Thinking`）、`DialogueCondition`（`FlagSet | FlagEquals | MinGold | HasItem | QuestStage`）与 `DialogueGraphEffect`（`SetFlag | AddGold | GiveItem | StartQuest | AdvanceQuest | PlayVoice`）。
- 定义 `DialogueGraphNode`（说话人、立绘纹理/矩形、表情、台词、语音片段、镜头焦点/缩放、条件分支 `choices`、线性后继 `next_node`、编辑器画布坐标 `pos_hint`）与 `DialogueGraph2d`；提供确定性 `validate()` 检查缺失入口、悬空引用、BFS 不可达孤立节点、空台词/说话人及无出口死循环。
- 定义 `AiDialogueAssistant` 提供离线确定性人设扩写 (`expand_persona`) 与 EN/ZH 双语台词润色 (`polish_bilingual`)，支持编辑器一键预览与脚本导出。

### `D-2D-39`：多阶段分支任务 DAG (`QuestDag2d`) 与动态小地图航点追踪
- 定义 `QuestObjectiveDef`、`QuestBranchRule`（`flag_key/flag_value -> target_stage`）、`QuestStageDef`（含终局标记 `is_terminal`、奖池 `reward_gold/reward_items`、目标区域与航点坐标）与 `QuestDagDef`。
- `QuestDagDef::validate()` 进行入口存在性、阶段引用有效性及 DFS 有向环路检测。
- `QuestDagTracker` 统一管理活跃阶段、目标计数、条件分支跳转、领奖结算及 `active_waypoints(zone)`；`window2d` 将当前区域的活跃任务航点实时渲染为世界空间金色菱形标与 Minimap 金色标记。

### `D-2D-40`：声明式技能时间轴资产 (`SkillTimelineDef`)
- 定义 `SkillEventKind`（`SpawnSlashArc | SpawnProjectile | AoeBurst | ApplyStatus | Hitstop | CameraShake | PlaySfx | SpawnTelegraph`）与按时间偏移触发的 `SkillTimelineEvent` 列表。
- `SkillRuntimeState` 维护法力/耐力消耗、法力恢复、技能冷却与多个并行施法进度，在 `Window2dSession` 固定步长中精确派发投射物轨迹、AOE 冲击波、Hitstop 顿帧与状态施加。

### `D-2D-41`：装备词条/套装系统 (`EquipmentLoadout2d`) 与保底掉落表 (`LootTable2d`)
- 定义 `EquipSlot::{Weapon, Head, Chest, Legs, Accessory}`、`ItemRarity::{Common, Uncommon, Rare, Epic, Legendary}`、`ItemAffix`、`EquipmentItemDef`（含可选 `PaperDollRig` 染色/贴图偏移）与 `SetBonusDef`（按套装件数阈值聚合激活词条）。
- `EquipmentLoadout2d::effective_stats(&base, &sets)` 将基础面板、装备基础属性、随机词条与激活套装加成汇总后直接接入 `StatBlock2d` 伤害与防御结算，并通过 `apply_to_paper_doll` 同步换装外观。
- `LootRoller2d` 基于确定性 SplitMix64 PRNG 与按掉落表维护的 `pity_counters`，在未命中高稀有度累计达到 `pity_threshold` 时强制触发不低于 `pity_min_rarity` 的保底掉落。

### `D-2D-42`：PBR-2D 四通道材质辅助生成 (`generate_pbr2d_pack`) 与 `AGE Studio 7.0`
- 在 `render2d::lit_sprite2d` 中新增 `Pbr2dMaterialPack` 与 `generate_pbr2d_pack(diffuse, bump_strength, emissive_luma_threshold)`：由漫反射 RGBA 确定性生成同尺寸 `normal`（Sobel 切线法线）、`height`（Alpha×亮度高度图）、`roughness`（局部梯度微表面粗糙度）与 `emissive`（高亮度阈值自发光提取）四张贴图。
- `age-2d-studio` 升级至 **AGE Studio 7.0**：支持 `AddDialogueNode`、`ValidateDialogueGraph`、`AiAssistDialogue`、`SaveDialogueGraphJson`、`AddQuestDag`、`SaveQuestDagJson`、`AddSkillTimeline`、`SaveSkillsJson`、`GeneratePbr2dPack` 并在中心视口渲染对话节点图连线与任务航点叠加层。
