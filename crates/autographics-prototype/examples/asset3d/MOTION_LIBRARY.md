# 多个动作共用一份角色模型

若角色的每个动作单独都能通过 AGE 的动画预算，合在一个 GLB 里却超限，可用 `motion-library` 将它们拆成一份模型和一份动作库。模型和动作库必须放在同一目录，文件名主干保持一致。

## 生成与检查

以下命令假定 PowerShell 当前目录已有 `age-asset.exe` 和待处理的 `actor.glb`。先查看 `clips[]` 中各动作的 `fits_after_reduction`，再输出到尚未创建的目录。

```powershell
.\age-asset.exe motion-budget actor.glb
.\age-asset.exe motion-library actor.glb character
.\age-asset.exe validate character/model.agemotion
.\age-asset.exe view character/model.agemotion
```

- `character/model.glb` 保留静止网格、材质、贴图、节点、蒙皮、逆绑定矩阵与形变目标，去掉动画。单独加载它可检查绑定姿势。
- `character/model.agemotion` 是游戏使用的入口。文件只保存动作名称、目标节点、插值方式、时间、变换和形变权重等数据，引用同名的 `.glb`。修改模型后应从带动画的源文件重新生成整对文件。

命令写出后用 `World::load` 重新加载。报告的 `source_bytes` 是原文件大小，`model_bytes` 和 `library_bytes` 是生成的两份文件大小，`total_bytes` 是合计。每个动作的 `bytes` 只计自身片段。CPU 解码估算值 `motion_cpu_bytes` 不包含网格、贴图和显存。

## 在世界清单中使用

把以下示例存为与 `character` 平级的 `entities.age3d.at`。将动作名替换为提取报告 `clips[].name` 里的实际名称。省略 `clip` 会播放动作库的第一段，显式写 `clip: ""` 回到绑定姿势。

```text
world {
    version: 1
    entity(lead) {
        asset: "character/model.agemotion"
        clip: "idle_root.001"
    }
    entity(peer) {
        asset: { source: "character/model.agemotion", type: "model" }
        clip: "run_root.001"
        position: [1.5, 0, 0]
        phase: 0.2
    }
}
```

两个实体共享同一模型和已解码的动作库，各自维护姿势、相位与过渡。JSON 使用相同的 `asset.source` 和 `clip`。模型的挂点、材质覆盖和动作重定向仍按 [World 文档](WORLD.md) 处理。游戏运行时，在模拟时钟的同一时间基准上调用以下接口。

```rust
// 在动作切换时调用一次，过渡时长单位为秒。
instance.play("lead", "run_root.001", now, 0.18)?;
// 每帧推进，包括过渡期间。
instance.animate(now)?;
```

CPU 侧用 `import::load(root, "character/model.agemotion")`，通过 `clip_names()` 枚举和 `sample_phase(DeformPhase)` 采样。普通 GLB 与动作库都支持这两个方法。公开字段 `animation` 仅表示 GLB 内嵌动画，动作库的基础模型没有内嵌动画。

```powershell
.\age-asset.exe validate entities.age3d.at
.\age-asset.exe bundle entities.age3d.at packed
.\age-asset.exe validate packed/entities.age3d.json
```

同一路径重复引用只加载一次。检查 `unique_assets`、`cache_hits`、`motion_libraries`、`motion_clips` 和 `motion_bytes`。打包和导出 Atom 时，模型与动作库都原样复制，加载后若源文件发生变化，需重新加载再打包。

## 适用范围与预算

输入须为带动作的 GLB 2.0，使用单个内嵌 BIN、内嵌图像、密集浮点动画数据和 LINEAR 或 STEP 插值。CUBICSPLINE 请先在制作工具中烘焙。缩减沿用 `optimize-motion` 的局部误差阈值，保留非默认常值轨、必要的首末键和动作时长。形变权重与节点 TRS 一同计费。动作库不会自动重新绑定到另一套骨架。

| 范围 | 限制 |
| --- | --- |
| 原生单个 GLB | 合计 16 个动作、128 通道、8192 个通道采样 |
| 每个库内动作 | 128 通道、8192 个通道采样 |
| 每份动作库 | 1–64 个动作，合计 ≤4096 通道、≤131072 个通道采样 |
| 资源 | 库 ≤16 MiB，两文件合计 ≤128 MiB，库的解码估算 ≤24 MiB |
| 每个 World | 去重后的库合计 ≤4096 个动作、解码估算 ≤64 MiB |

加载时核对配套 GLB 的 SHA-256 和动作数据校验值，再逐片段检查名称、长度、节点索引、采样时间、数值和形变维度。动作全部在加载阶段解码，切换不重新载入模型。任何一段仍超限时，生成会失败并提示动作名。若只需单个动作，可改用 `optimize-motion actor.glb run.glb --clip "run_root.001"`。
