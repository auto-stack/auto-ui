# AGE 节点动画播放与片段过渡

`age3d.transform-clips.v1` 在现有 `view-3d` 场景资产行上启用节点 TRS 播放。场景通过 `scene3d.load` 声明受检 `SceneAsset`，以 `instance` 选择节点及其子树。`model3d` 的 `clip`、`playing`、`looping`、`rate`、`fade` 和可选 `seek` / `seek_serial` 均由普通 Auto 表达式提交。组件状态和消息经共同前门、共享 verify 与 AV 求值。用 **[受检 AV 接口](../../../../auto-lang/docs/specs/ace-migration/age-transform-clips-av.md)** 查阅类型与默认值。

## 资源与采样

带 `clip` 的资产行选择节点动画配置，其资源闭包身份为 v2。加载本地 GLB 或 glTF 2.0 及授权根内的依赖，复用 [静态场景资产](scene-assets-and-material-import.md) 的几何、贴图、相对路径及内容校验。不可变几何在同一设备按闭包共享。配置接受最多 128 个节点、16 个片段、128 条动画通道及 8192 个样本，动画预检字节及每实例姿态内存计入原 CPU 预算。片段名称在单个资产内唯一。`LINEAR` 和 `STEP` 复用有界 TRS 采样器。坏轨道、蒙皮、IK、morph 及 `CUBICSPLINE` 拒绝。静态资产行继续使用 v1 准入。

## 播放

- `SceneAssetSession::advance` 提交一次世界 tick。渲染和视图数量独立于世界时钟。实例各自维护片段、时间和过渡。`playing: false` 停止片段与过渡计时，显式 `step` 只推进调用给定的一步。速率须在 0 到 4 之间，单位为每世界秒内的片段秒。
- `seek` 是非负有限秒数，与 i32 `seek_serial` 一起声明。实例首次接纳编号或编号改变时定位当前目标片段。同一编号的重复求值保留时钟。循环在片段末端回到零，单次播放停在末端。长度为零的片段固定采样零秒。
- `fade` 是一个非负有限世界秒数。为零时立即切换，目标从零秒或新 seek 开始。渐变时两个片段在同一 tick 更新，权重为已过世界时间除以时长。位置与缩放线性混合，旋转使用短弧球面插值，然后沿节点层级组合。过渡中再次切换从当前混合姿态开始。

## 发布与恢复

冷加载、编辑事务和作者事件先检查完整候选资产、clip、数值与姿态，再更新图形 surface。坏候选保留已发布画面、AV 事件状态及时钟。世界 tick 使用已接纳的资源。旧会话或旧代候选会被拒绝。修改资源闭包后重新加载重建对应实例时钟。兼容的热编辑保持实例进度。关闭成功后释放资源，存在其他视图时允许移除视图后重试。

产品入口是 `age-scene-player <项目目录> <输出.png> --clips`。可按顺序追加 `--send EVENT`、`--tick SECONDS` 或 `--step SECONDS`。原型和 driver 的 `plan102_clip` 分别验证数学条件和真实 AV/GPU consumer。此交付覆盖公共实现和 AV，AC、A2R 与 AGE 联合验证按各自计划接收。
