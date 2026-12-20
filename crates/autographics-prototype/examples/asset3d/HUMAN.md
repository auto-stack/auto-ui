# Human v1 人物与动作

继续制作可换装、可切换细节层级的角色时，参见 [P2](P2.md)。这里的 v1 示例仍按原参数加载。

从 [六人实验场](human_lab.age3d.at) 开始。在 Windows 工具包根目录运行以下命令。仓库中对应的程序在本 crate 的 `target/release`，示例在 `examples/asset3d`。

```powershell
.\age-asset.exe view human_lab.age3d.at
.\age-asset.exe skeleton human_lab.age3d.at
.\age-asset.exe check human_lab.age3d.at my-review
```

Tab 切换镜头，空格暂停或继续，拖动鼠标环绕，滚轮缩放。检查目录中的 `report.html` 给出逐镜头统计和截图。

## 最小配方

保存为 `worker.age3d.at`。坐标以米为单位，+Y 向上、+Z 向前、+X 对应角色左手。每个实例可选不同动作。

```text
recipe {
    version: 1
    mesh(guide) {
        kind: human
        outfit: field
        body: {height: 1.76, shoulders: 1.04, arm_length: 1.02, waist: 0.99, depth: 1, leg_fraction: 0.51}
        face: {hair: "sweep", smile: 0.37, brow: 0.1, iris: [0.08, 0.32, 0.25]}
    }
    material(workwear) {
        roughness: 0.68
    }
    rig(operator) {
        template: human
        fit: guide
    }
    module(guide) {
        rig: operator
        clip: wave
        part {
            mesh: guide
            material: workwear
            skin: auto
        }
    }
    root {
        module: guide
    }
    shot(front) {
        eye: [0.4, 1.3, 3.2]
        target: [0, 0.94, 0]
        fov: 39
        time: 0.55
    }
}
```

| 控制 | 取值 | 说明 |
|---|---|---|
| `body.height` | 1.52～2.08，默认 1.80 | 标称身高，实际发顶随发型变化 |
| `shoulders`、`arm_length` | 0.86～1.16、0.87～1.14 | 肩部宽度与臂长倍率，默认 1 |
| `waist`、`depth` | 0.84～1.20、0.85～1.18 | 腰围、前后厚度倍率，默认 1 |
| `leg_fraction` | 0.47～0.56，默认 0.52 | 骨盆高度与标称身高之比 |
| `face.width`、`jaw`、`nose` | 0.90～1.12、0.75～1.25、0.65～1.35 | 脸宽、下颌宽、鼻部突出程度，默认 1 |
| `eye_spacing` | 0.056～0.071，默认 0.064 | 1.8 米基准下的瞳距，随整体缩放 |
| `skin`、`iris`、`hair_color` | 线性 RGB 三元组，分量 0～1 | 皮肤、虹膜、头发的基础颜色 |
| `hair` | `sweep`、`crop`、`shaved` | 侧梳、短发、剃发 |
| `smile`、`brow`、`blink` | 前两项 -1～1，闭眼量 0～1 | 静态造型，动作中用眼球与下颌骨控制视线及下颌 |
| `outfit` | `field`、`transit` | 野外工作服和橙色夹克 |

### 拓扑和权重

同一衣装和发型下，改变身材保留顶点顺序、三角形索引、UV 与基础权重。躯干、袖子和裤腿在袖窿和裆部共享边界位置与权重。图集为身体、头、手、服装配件保留四块区域，头部主曲面独占其中的大块空间。更换发型或衣装会增减独立组件，不应跨版本或跨组件布局拷贝整组顶点增量。

胸前口袋与饰条投影到躯干的前表面，通过三角形重心坐标转移权重。关节、服装和附件随后采用同一个体型映射。衣装包含覆盖身体的外层，没有另外储存一套完整内层模型。当前只适配内置版型，没有任意外来服装的自动缝合、布料碰撞或毛发动力学。眼睑、头发、拉链等使用独立曲面，接缝及敞口可能让 `mesh-audit` 报告 `boundary_edges`。分区图集也不会替外来网格做自动 UV 展开。

默认 `skin: auto` 按模板使用四权重数据。`smooth` 和 `rigid` 会显式改用通用权重求解，独立手指与面部建议保留 `auto`。旧版 `technician` 和 `humanoid` 仍使用 22 节点模板。

## 骨架、动作与地面

70 个节点包括 40 个手指节点，其中 30 个可动指节和 10 个末端定位点。左右锁骨独立，前臂扭转辅助骨分担腕部旋转，肘膝辅助骨采用相邻骨骼姿势的半角旋转。眼球与下颌分别为 `left_eye`、`right_eye`、`jaw`。使用 `skeleton` 查看完整骨名。内置 `idle`、`walk`、`wave`、`grip`、`squat`，空字符串表示绑定姿势。

单独控制手指或视线时，在世界文件的 `entity` 内添加例如 `joint_rotations: {left_eye: [0, -4, 0], right_eye: [0, -4, 0], left_index_proximal: [0, 0, -20]}`。偏移使用局部 XYZ 角度，每轴 -360～360。它叠加在当前动作及重定向之后，影响子骨和挂接，不影响共享相同模型的其他实体。避免用末端偏移破坏已经计算好的脚底接触。

自定义人体动作可在 `clip` 内声明 `foot_ik: {stride: 0.55, lift: 0.106, ground: [0.12, 0]}`。左右地面高度以骨架局部空间计，限 ±0.4 米。`stride` 为每周期向 +Z 前进距离，范围 0～1.2 米，`lift` 为摆动期抬脚高度，范围 0～0.35 米。两者均默认 0。标准 `walk` 在 1.8 米默认体型上每 1.2 秒前进 0.55 米，按腿长调整。脚部求解接管大腿、小腿与足部旋转，脚底保持水平。短时动作混合、重定向及用户额外施加的关节旋转可能影响接触。

游戏宿主在 `animate` 前调用以下 Rust API。传入的高度由宿主查询地形或碰撞体，系统不自动进行射线检测。`set_foot_ground` 作用于实体选中的主骨架，`None` 恢复动作自带的高度。`set_joint_rotation` 的 `None` 恢复实体配方中的偏移。`reset` 清除实例临时覆盖。

```rust
world.set_foot_ground("guide", Some([0.12, 0.0]))?;
world.set_joint_rotation("guide", "left_eye", Some([0., -6., 0.]))?;
world.animate(seconds)?;
let fingertip = world.joint("guide", "left_index_tip")?;
```

直接使用 `Rig` 时，`foot_cycle(clip)` 返回步态参数及周期，`sample_on_ground(clip, time, [left, right])` 接受左右地面。原地步行动作需要宿主按 `stride / duration` 乘以播放速度沿局部 +Z 移动实体。应用世界缩放时也要同步缩放位移。播放静止展台上的走路循环不包含世界位移。

## 导出、共享和复测

```powershell
.\age-asset.exe export-figure human_lab.age3d.at kai_field kai.static.glb
.\age-asset.exe rig human kai.static.glb kai.glb
.\age-asset.exe mesh-audit kai.glb
.\age-asset.exe motion-budget kai.glb
.\age-asset.exe validate kai.glb
.\age-asset.exe view kai.glb
```

静态 GLB 的 `extras` 包含基模参数和关节坐标。`rig human` 重新生成模板并核对顶点、索引和分区，再写入权重、逆绑定和 30 Hz 动作。应使用相同版本的工具。它只携带所选静态网格及内置动作，外部配方的自定义轨道、场景材质和实体覆盖需在世界中保留。编辑过拓扑的外部模型可以沿用 `rig humanoid` 的通用模板流程，已有蒙皮直接导入。

对于 Blender 多动作角色，按 [动作库指南](MOTION_LIBRARY.md) 提取后，让每个实体引用 `model.agemotion`，并把同目录的 `model.glb` 一并交付。库与网格通过哈希绑定，只用于匹配的模型。两名角色可共享一份网格和全部片段，分别选用不同动作。

在仓库中从本 crate 根目录复测。验证脚本使用 Node 内置模块和本机 GPU，最后一个可选参数指向 Godot 示例仓库中的 GDQuest Mannequiny 原始 GLB，脚本验证样本哈希并保留署名。若省略该参数，只检查 AGE 自有模板。输出目录必须尚未创建。

```powershell
$cli = ".\target\release\age-asset.exe"
$src = "D:\github\godot-demo-projects\3d\ragdoll_physics\characters\mannequiny.glb"
node ../../docs/research/age-human-check.mjs $cli target/human-review $src
```

`summary.json` 包含六人场景的渲染统计、打包与重载的像素差、三个导出模型的网格与动作检查、足底误差和可选动作库统计。鞋底统计覆盖每个导出关键帧及相邻中点，行走按预期前进距离补偿后测量支撑期偏差。这个指标只覆盖测试姿态与采样时刻。
