# HM08 角色身份、原生表演与外衣

以 [human_identity.age3d.at](human_identity.age3d.at) 为例，同一角色可以保留生成种子，也可以把生成结果固化为能直接编辑的 Atom 参数。所有新选项均为可选项。原来的 `portrait` 表演头像、传统 GLB、旧版人形和世界文件沿用原路径。

## 从种子得到一个角色

```text
mesh(guide) {
    kind: human
    base_mesh: {kind: "hm08", subdivide: true}
    identity: {seed: 628, body: 0.48, face: 0.83, pigment: 0.55}
    shapes: {athletic: 0.54, slender: 0.18}
    features: {cheeks: 0.4, chin: -0.24, nose_width: -0.18}
    native_face: true
    garment: {style: "jacket", ease: 0.010, thickness: 0.0035, hem: 0.954}
    action: {}
}
```

使用 `template: human` 骨架、`fit: guide` 和 `skin: auto`。命令行中输出文件和目录选择新路径。Windows 下在包含示例和程序的目录运行。

~~~powershell
.\age-asset.exe view human_identity.age3d.at
.\age-asset.exe resolve-human human_identity.age3d.at guide character.age3d.at
.\age-asset.exe base-mesh character.age3d.at guide cage
.\age-asset.exe pack character.age3d.at compact.json
.\age-asset.exe check human_identity.age3d.at source-check --ssaa 2
.\age-asset.exe check character.age3d.at editable-check --ssaa 2 --baseline source-check
~~~

`resolve-human` 指定的是配方内的网格名。它合并本地库，展开指定网格的身份，保留其他网格、动作、模块、骨架与场景，写入新的 `.at` 或 `.json`。Rust 调用可用 `Profile::resolve_identity()`。展开后 `identity` 被移除，重复求值不会再应用种子。结果保留 `base_mesh` 的输入比例和未乘比例的 `body`、`face`，运行时再组合一次。项目长期保存建议同时记录生成器版本、HMQ 和 HMS 摘要。展开可以固定参数值，底层生成算法升级仍可能改变最终的几何。

### 输入约定

| 字段 | 含义 |
| --- | --- |
| `identity.seed` | 必填，0 至 4,294,967,295 的整数。每个控制项使用固定编号，服装、动作、镜头与实体顺序不会重新抽样。 |
| `identity.body` | 0–1，影响身高、肩宽、腰围、厚度、臂长和腿长比例。未给 `shapes` 时还会混合两个形态。 |
| `identity.face` | 0–1，影响脸宽、下颌、鼻尖、眼距及未指定的局部特征。 |
| `identity.pigment` | 0–1，在已指定的肤色、发色、虹膜颜色上调节，非零时还会派生显式 `skin_detail` 的纹理种子。发型与 `groom.seed` 独立设置。 |
| `features` | 每项 −1 至 1。颊部 `cheeks`、下巴 `chin`、鼻翼宽 `nose_width`、鼻梁 `bridge`、眉弓 `brow_ridge`、下颌角 `jaw_angle`。显式值优先，包括零。 |

三个身份强度默认均为 1，设为 0 可锁定相应的一组手工值。启用这些功能需要 `base_mesh.kind = "hm08"`。静态身份可省略 `native_face`。如果使用 `identity` 或 `features` 并需要表演，启用 `native_face: true` 并移除 `portrait`。

## 体型增量库

[共享人体数据说明](../../src/asset3d/human/HM08.md) 记录基础网格来源。新增 HMS1 存储五组按控制点编号对齐的位移，分别为运动型 `athletic`、厚实型 `stocky`、修长型 `slender`、曲线型 `curvy` 和宽肩型 `broad`。这是基于 HM08 造型的艺术参数库，不包含人群扫描或医学测量。

每个权重取 0–1。总和小于 1 时剩余权重留给中性体型。总和超过 1 时按比例归一。显式 `shapes` 会完全接管这五项，传 `{}` 可锁定为中性。体型差异先在控制点上求值，沿用原始面和 UV 索引。细分版沿相同的 Catmull–Clark 规则计算增量，按通道延迟缓存。随后应用局部特征、原有体型参数和肌肉修正。姿势表情与这些静态增量分开处理。

## 原生表演

启用 `native_face` 后，渲染保持 HM08 原生头和口腔，同一个控制点拆出的多个 UV 顶点共享对应关系。眼睑和睫毛跟随各自眼缘，口腔追加上下牙弓和舌面。仅开启原生表演会提供 12 个基础目标，加入 `action` 后提供 24 个表情目标。若同时启用 `anatomy`，末尾另有四个关节修正。可以继续用 `expressions`、`performance`、[AU、情绪和语音轨道](ACTION.md)，以及实例的 `set_expression`、`set_facial_pose`、`set_speech_track`。动态表演要求蒙皮绘制。

原生脸与 `portrait` 互斥。未选原生表演的旧版 `expressions` 配方仍走原有头像路径。控制面 OBJ 保留网格本体与原 UV，牙舌、发片、外衣、蒙皮与表情曲线请用 `export-figure` 后接 `rig human` 导出。

## 自动贴合

| 字段 | 范围与单位 |
| --- | --- |
| `garment.style` | `vest` 背心，默认值。或 `jacket` 长袖夹克。 |
| `ease` | 0.003–0.024 米，默认 0.011。内衬与体表的参考间隙。 |
| `thickness` | 0.001–0.008 米，默认 0.004。面料与内衬的参考间距。 |
| `hem` | 0.93–1.075 米，默认 0.982。在 1.8 米参考姿态上的下摆高度。 |
| `color`、`yoke`、`trim` | 外层、肩部和滚边的线性 RGB，各分量为 0–1。 |

先在变形后的人体三角形上裁出边界、肩线、口袋和门襟，再构造外层、内衬和封边。新增点按重心坐标混合体表权重，合并后保留最强四项。衣身随骨架运动，`cloth` 可以另外启用独立披风模拟。当前支持这两种内置版型，暂无任意外部服装自动缝制、全局碰撞或通用布料解算。

`age-asset pack` 输出中的 `stats.garment_fits.guide` 包含采样点、增量顶点/三角面、封边前的边界段数、UV 接缝点数、法向间隙和平均厚度。间隙是最终静止姿态中内衬点相对对应体表三角形的法向投影。它不能保证任意姿势、任意外套间没有穿插。应再检查深蹲、挥手、抬臂、袖口、下摆与腋下。

## 复现五人实机检查

从仓库根目录执行。检查脚本以项目内示例为源，不依赖其他演示的输出。

~~~powershell
$exe = ".\crates\autographics-prototype\target\release\age-asset.exe"
node docs/research/age-identity-check.mjs $exe identity-check
node docs/research/age-identity-gallery.mjs identity-check
~~~

打开 `identity-check/index.html` 查看十套服装、五张身份特写、两侧眨眼、开口与回读。检查器比对同一角色换装前后的完整控制面和关节定位点、跨角色的面与 UV 拓扑、七组同机位画面和 GLB 表情曲线。截图每边以两倍分辨率渲染后缩小。实际预览分辨率由窗口决定。
