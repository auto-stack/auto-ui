# AGE 角色制作与验证

本文记录早期的头盔工装与单动作工具。需要脸部、手指、脚底接触或多个独立动作时，参阅 [Human v1](HUMAN.md) 和 [共享动作库](MOTION_LIBRARY.md)。两种工装模板都可继续使用。

在本 crate 的根目录使用 Release 版 `age-asset`。参数和资产用 Auto 静态 Atom 表示。[六人实验场](character_lab.age3d.at) 展示三种身材和两款工装。所有部件随角色一次绘制提交蒙皮数据，独立角色可以播放不同时间的动作。

```powershell
cargo build --locked --release --bin age-asset
$age = ".\target\release\age-asset.exe"
$scene = "examples/asset3d/character_lab.age3d.at"
& $age view $scene
& $age check $scene target/lab-review
& $age skeleton $scene
```

## 选用参数化工装

以下代码可以放入 `recipe`，再用 `module` 引用这个网格和骨架，给直接网格部件指定 `skin: auto`。完整写法见六人实验场。

```text
mesh(worker) {
    kind: technician
    outfit: survey
    body: {height: 1.82, shoulders: 1.04, arm_length: 1.02, leg_fraction: 0.51, depth: 0.95}
}
rig(worker) {
    template: humanoid
    fit: worker
}
```

| 字段 | 范围或选项 | 默认 | 含义 |
|---|---|---|---|
| `outfit` | `survey`、`rescue` | `survey` | 测绘背包或救援气瓶，包含相应配色和硬件 |
| `body.height` | 1.5 至 2.1 | 1.8 | 含头盔的静止高度，单位米 |
| `body.shoulders` | 0.85 至 1.15 | 1 | 肩轴以内的横向宽度倍率，影响躯干及头部 |
| `body.arm_length` | 0.85 至 1.15 | 1 | 肩轴以外的横向长度倍率 |
| `body.leg_fraction` | 0.46 至 0.55 | 0.51 | 骨盆离地高度占整体身高的比例 |
| `body.depth` | 0.85 至 1.2 | 1 | 前后厚度倍率 |

同款工装改变体型时保持顶点顺序、三角索引和 UV，关节使用同一套静止空间映射，法线使用局部逆转置变换。两款工装共用主体，在末尾添加不同硬件，整网格的顶点总数可以不同。骨架依然是 22 个关节，内置 `walk` 和 `wave`。`rig.landmarks` 可以覆盖自动定位的关节。

图集按已定义的局部 UV 岛顺序排入 32 × 32 格，每格在 2K 下每侧留 4 像素。这种布局的像素密度不均，适合验证位置稳定性。旧的 `kind: figure` 仍使用原平铺 UV。当前模板是穿工装的风格化检修员，尚无独立人体解剖基网、通用服装贴合、面部或分指控制。不要把它用于任意人物自动重拓扑。

## 静态模型和部件分区

```powershell
& $age export-figure $scene rescue_core worker.static.glb
& $age mesh-audit worker.static.glb
& $age rig humanoid worker.static.glb worker.glb
& $age validate worker.glb
& $age check worker.glb target/worker-review
```

`export-figure` 只生成指定网格的静态局部几何、顶点色、UV、基础材质与绑定提示。场景变换、自定义材质、动作和配方级关节覆盖没有写入静态模型。`rig` 继续使用 [单根静态 GLB 的输入条件](RIGGING.md)。目标文件必须为新文件。

`mesh-audit` 对每个图元独立统计索引连通性、精确位置分组后的连通性、边界、非流形边、重复与退化三角形、UV 和原始权重异常。报告中的 `by_position` 仅用于诊断，不焊接几何。`reuse_hint` 检查完全重复的 UV 三角形和面积总量，不能发现所有局部交叠。旧研究脚本使用微米网格和另一种连通统计，两组数字不应直接相减。开口、接缝和未引用的极点顶点也会产生警告。

AGE 生成的人形在 `meshes[0].extras.age_binding_v1` 保存部件名、顶点范围、参与关节和可选校正点。`mesh-audit` 的 `bindings[0].hints` 可以保存为外部 Atom 文件。普通 GLB 没有这些提示时，继续按骨段距离初始化。只想校正关节时，沿用旧的关节坐标表。若文件带 `plan` 键，则整份替换内嵌提示。以下为结构示例，顶点范围需要按自己的模型填写。

```text
{
    plan: humanoid
    landmarks: {left_forearm: [0.48, 1.37, 0]}
    regions: [
        {name: buckle, first: 0, count: 96, bones: [pelvis]},
        {name: sleeve, first: 96, count: 350, bones: [chest, left_upper_arm, left_forearm]}
    ]
}
```

执行 `age-asset rig humanoid source.glb result.glb hints.at`。`first` 从 0 开始，多图元按不同 POSITION 访问器首次出现的顺序拼接，共用访问器只计算一次。每段覆盖完整三角形，区间不能重叠。单关节固定整个部件，多关节限定平滑搜索，未指定的顶点继续使用通用算法。每段最多 16 根骨，最多 4,096 段，CLI 校正文件上限 64 KiB。车辆使用原有轮组算法。

Rust 代码可调用 `SkinBinding::bind_regions` 或 `rig_glb::bind_glb_with_hints`。仅传入位置和索引的 `binding::auto_bind` 无法知道语义标签。配方中的 `smooth` 与 `rigid` 仍可显式选择不使用分区的旧行为。

## 已有动画的 Blender GLB

```powershell
& $age mesh-audit actor.glb
& $age motion-budget actor.glb
& $age optimize-motion actor.glb actor-run.glb --clip run_root.001
& $age validate actor-run.glb
& $age view actor-run.glb
```

- `motion-budget` 无需通过完整导入。先读 `fits`、`issues` 和 `fits_after_reduction`，再查 `clips` 内的片段和轨道。片段的可行性按单独导出计算。诊断命令退出码 0 表示读完报告，不能代表资产可用。
- AGE 仍限制一份 GLB 最多 16 段、128 个通道和 8,192 个通道采样点。若整份减帧能通过，可省略 `--clip`。否则明确选取一个片段。输出保留静态网格和材质，多个单动作文件会重复占用模型空间。
- 优化器面向单内嵌 BIN、稠密浮点 LINEAR 或 STEP 曲线，保留动作时长和非默认常量值，删除冗余静止轨。局部关键点误差容限为 `1e-5`，静止抖动判定容限为 `1e-6`。局部误差不保证蒙皮顶点误差，输出仍需 `validate` 和画面检查。CUBICSPLINE、稀疏访问器或无法安全重排的扩展需从制作工具重新导出。
- 两个诊断工具和优化器均使用内嵌 GLB，文件上限 128 MiB，JSON 块上限 4 MiB。世界加载仍可使用常规 glTF 与外置资源。

## 一键复测

在 crate 根目录执行。需要 Node 和支持图形渲染的设备，输出目录必须尚不存在。省略最后一个参数可单独验证自有的程序模型。

```powershell
$reference = "D:\github\godot-demo-projects\3d\ragdoll_physics\characters\mannequiny.glb"
node ../../docs/research/age-character-check.mjs $age target/character-review $reference
& $age view target/character-review/mixed/entities.age3d.at
```

[验证脚本](../../../../docs/research/age-character-check.mjs) 重建三个样例，逐帧检查三个硬件的边长变化、静止姿势回代误差及权重和。它会独立渲染源配方和打包结果，以相同机位比较五张截图。可选 Blender 参考输入固定为 [GDQuest Mannequiny](https://github.com/godotengine/godot-demo-projects/tree/4e29fc322925582b3b528571cc139b1990860157/3d/ragdoll_physics/characters)，用 SHA-256 确认样本。脚本只读取本机文件，保留原作者和 CC BY 4.0 声明。输出中的 `mixed` 目录可以独立使用，包含一名 Atom 检修员、一名提取跑步动作的 Blender 角色、一名由 AGE 导出再绑定的 GLB 检修员。

[动作对比脚本](../../../../docs/research/age-motion-compare.mjs) 适用于样例的单蒙皮网格节点、稠密 TRS 动作和一致的顶点顺序。对原关键帧时刻和相邻中点计算世界空间四权重蒙皮误差，默认拒绝最大偏差超过 1 mm 或时长差超过 1 微秒的输出，不评估面部 Morph。站台按采样最低点一次调整角色高度，不会逐帧锁脚。遮罩和截图对比仍需配合人工检查脚底、肩肘、腰带及前臂配件。

包含本地参考模型的动作导入测试可单独运行。

```powershell
$env:AGE_MOTION_GLB = $reference
cargo test --locked --test asset3d_motion_budget -- --ignored
```
