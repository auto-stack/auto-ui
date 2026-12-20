# 静态模型的 UV 展开与四边形重拓扑

在 AGE 3D 中，`retopo` 可以为静态三角模型新增一套独立 UV，把适合配对的相邻三角面合成四边面，并为标准 T 姿势人形估算关节位置。原文件保持不变。需要减少运行时面数时，先用 `topology` 做边折叠，再展开 UV。

## 从静态角色到可播放的 GLB

以下示例假设 `age-asset` 已加入 PATH。请使用空工作目录，命令中的输出文件和重拓扑目录都应当是新路径。

```powershell
age-asset figure humanoid rest.glb
age-asset mesh-audit rest.glb
age-asset retopo rest.glb prepared --all-quads
Get-Content prepared/report.json
Get-Content prepared/landmarks.json
age-asset rig humanoid prepared/mesh.glb actor.glb prepared/landmarks.json --skin geodesic
age-asset validate actor.glb
age-asset view actor.glb
```

使用自己的模型时从第二条命令开始。自动绑定需要单场景、单个单位变换的网格根节点，网格可以有多个材质图元。先在建模工具中应用缩放、旋转和平移。自动推断假定 Y 向上、+Z 向前、+X 对应角色左侧。

| 文件 | 内容与用途 |
|---|---|
| `mesh.glb` | 保留场景节点、材质、嵌入图片和原纹理坐标。每个四边形沿局部第 0、2 个顶点的连线三角化，可继续导入 AGE。 |
| `mesh.obj` | 可编辑的多边形网格。每个图元一个组，包含位置、生成的 UV 和法线。使用网格局部坐标，不展开场景实例，不带材质库、贴图和动画。 |
| `landmarks.json` | 推断成功时是 `rig humanoid` 可直接读取的 22 个三维位置。无法识别时为 `{}`。 |
| `report.json` | 包括三角面、四边形、UV 图岛、尺寸和人体推断诊断。 |

### 如何判断处理结果

- `input_triangles` 与 `clean_triangles` 的差值来自退化面和重复面清理。只有位置及属性都相同的顶点才会合并。UV 接缝、法线断开及材质图元边界保留。
- 默认模式只配对共享边方向相反、接近平面且能形成质量合格的凸四边形的三角面。`paired_quads` 和 `unpaired_triangles` 记录配对结果。OBJ 中允许存在未配对三角面。
- `--all-quads` 在存在未配对三角面时，沿整张网格的边统一取中点，每个三角面变成三个四边面，每个已配对四边面变成四个。这样相邻面使用一致的边分段。已全为四边面时不会再次细分。`subdivided` 表示是否执行过这一步。
- `quads` 和 `triangles` 是输出 OBJ 的面数。`output_triangles` 是 GLB 中实际渲染的三角面数，等于两倍 `quads` 加 `triangles`。全四边形模式可能显著增加文件大小。它保留原形状和配对对角线，不会重新设计眼口、肘膝等关节附近的布线。
- 顶点编号发生变化后，原有按行号绑定的 AGE 区域和专用人形模板提示会失效。`dropped_binding_hints` 列出导出时移除这些提示的网格。原角色文件仍可用于模板编辑。

### 新 UV 的位置和边界

所有图元共享一张 UV 图集。算法从相邻面扩展局部平面投影，检查朝向与凸多边形重叠，再按统一比例排列图岛。每个图岛最多 96 个多边面。曲率大、法线断开或独立零件多的模型会产生更多图岛。

`uv_set` 是新增通道编号。若原模型只有 `TEXCOORD_0`，生成的坐标位于 `TEXCOORD_1`，原贴图继续使用原坐标。可用新通道做后续烘焙。工具不会自动转换旧贴图或生成新的纹理图片。OBJ 的 `vt` 始终使用生成的坐标。若旧材质引用缺失的 UV，处理会报错。

`uv_area` 是生成的 UV 在单位方块内的投影面积之和。`padding` 默认值 0.002，表示每个图岛包围矩形单侧留白占纹理边长的比例。对 2048 像素图集，每侧约 4.1 像素，相邻图岛合计至少约 8.2 像素。若无法装入图集，可以拆分资源，或使用 Rust API 中的 `Options.padding` 调整边距，范围为 0.00001 至 0.05。

### 标志点推断

先检查 `report.json` 的 `anatomy.supported` 和 `reason`。工具根据双侧水平手臂、躯干、头部、腿和脚的截面估算骨架。只对单网格对象做推断。`confidence` 反映外形和姿势与假设的匹配程度，不代表关节定位准确率。

宽松服装、背包、道具、局部顶点特别密集或不对称站姿都会影响估计。手指和面部控制点不在这套骨架范围内。可在绑定前手工修正 `landmarks.json` 中的绝对坐标。空对象表示没有可用估计，此时直接传给 `rig` 会采用常规比例模板。详见[绑定与动作](RIGGING.md)。

## 支持范围

接受自包含 GLB 2.0，使用单一内嵌 BIN、稠密访问器、三角形列表和嵌入图片。拒绝外部依赖、现有骨骼或动作、形变目标、压缩图元和不支持的扩展。已有动画角色可通过[混合场景](WORLD.md)直接加载。四边形细分时，新增顶点由源三角面或共享边插值获得，遇到相反切线方向或法线无法正常插值时需要先拆开接缝。

单文件上限为 128 MiB，JSON 块最大 4 MiB。最多 20 万个输入三角面，每个图元最多 15 个输入顶点属性，输出不超过 100 万个顶点和 100 万个三角面。GLB 和 OBJ 各自最多 128 MiB。极细三角面转换成单精度坐标后若会翻转或坍缩，工具会中止并指出图元或面编号。

后续的 `--skin geodesic` 单独限制为 30 万个顶点和 150 万个索引，即 50 万个三角面。全四边形细分后请检查 `output_vertices` 和 `output_triangles`。超过绑定预算时，先对原始静态文件执行 `age-asset topology rest.glb lighter.glb 0.5`，再处理 `lighter.glb`。0.5 表示目标保留比例，实际值取决于接缝和边界约束。

## 独立验收

在仓库根目录运行。第二次执行请换新的输出目录。

```powershell
$exe = ".\crates\autographics-prototype\target\release\age-asset.exe"
node docs/research/age-p4-retopo.mjs $exe .\retopo-demo
node docs/research/age-p4-retopo.mjs $exe .\retopo-external .\custom-t-pose.glb
```

脚本只修改副本，先移除已有的 AGE 绑定提示，再执行全四边面重拓扑。它检查 GLB 的 UV 朝向、图岛间距、面积与内部重叠，核对 OBJ 四边面和关节标志点，然后执行 `geodesic` 自动绑定。在同一台相机下捕获两种步态，使用 `--ssaa 2` 按每边两倍大小渲染和检查可见性，再缩小到 1024 × 1024 像素比较动作变化。脚本需要在具有可用图形设备的主机上运行。结果见输出目录中的 `summary.json`、`actor.glb` 和 `check/report.html`。
