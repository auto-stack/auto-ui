# AGE 自动建骨、蒙皮与贴图

新建角色先看 [角色制作与验证](CHARACTER.md)。其中包括参数化工装、网格诊断、部件分区、动画压缩和 Blender 对照测试。

[检修员](humanoid.age3d.json) · [救援犬](quadruped.age3d.json) · [越野车](vehicle.age3d.json) · [三人 4K 演示](crew.age3d.json)

## 在 AGE 中直接使用

先选定形体，确保静态模型方向正确。以米为单位，Y 朝上，+Z 朝前，角色自身的左侧为 +X。示例的 `figure` 只生成无骨网格、法线、顶点色和 UV。下面的完整配方按几何范围拟合人形骨架，调整左肘，自动分配顶点权重，并播放挥手。

```json
{
  "version": 1,
  "meshes": {"suit": {"kind": "figure", "plan": "humanoid"}},
  "materials": {"shell": {"color": [1,1,1], "roughness": 0.5}},
  "rigs": {
    "worker": {
      "template": "humanoid", "fit": "suit",
      "landmarks": {"left_forearm": [0.48, 1.37, 0]}
    }
  },
  "modules": {
    "actor": {
      "rig": "worker", "clip": "wave",
      "parts": [{"mesh": "suit", "material": "shell", "skin": "auto"}]
    }
  },
  "root": [{"module": "actor"}],
  "shots": [
    {"name":"start", "eye":[1,1.1,3.1], "target":[0,0.91,0], "fov":40},
    {"name":"bend", "eye":[1,1.1,3.1], "target":[0,0.91,0], "fov":40, "time":0.7, "motion":true}
  ]
}
```

| template | 标准静态姿势 | 节点数，含末端 | 内置动作 |
|---|---|---:|---|
| humanoid | 双臂左右展开的 T 姿，两脚分开 | 22 | walk 1.2 秒、wave 2 秒 |
| quadruped | 犬类站姿，四足分开，尾朝后 | 24 | walk 1.2 秒 |
| vehicle | 四轮车，轮组与车身独立 | 11 | drive 2 秒，前轮转向，四轮旋转 |

- `fit` 引用静态网格的原始局部空间。建议把整体变换放在模块实例上，保持源网格部件的变换为单位矩阵。若拟合用的网格比最终模型简单，仍可将它单独指定为参考体。打包时会保留拟合所需的定义。
- `landmarks` 可省略。键是关节名，值是模型包围盒内的**绝对坐标**。例如 left_forearm 定位左肘，left_hand 定位腕关节。只校正手腕时，必要时连同手指末端一起调整。`skeleton` 打印的 offset 是相对父关节的坐标。
- 可在模板 rig 中添加 `clips`，同名动作会覆盖默认值。也可直接使用已知的 `bones` 和 `clips`。省略 clip 可检查绑定姿势。动作均为原地循环，位移、地面 IK 和碰撞由宿主处理。
- `skin` 仅用于带 rig 模块里的直接网格，不能与 `bone` 同用。单独的眼镜、工具箱和硬壳等可继续用 `bone` 挂接。运动物体优先使用随网格移动的 UV。
- `auto` 在检修员工装上按部件分配刚性与柔性权重。自定义骨架缺少所需关节时，配方退回通用绑定。普通人体和四足在没有分区时平滑混合。四足模式按肩宽扩展脊柱的影响范围，减少前腿牵拉躯干的现象。在带四轮关节的车上，按索引连通部件的中心和尺寸分配车身与轮组。轮轴附近的装饰件仍需检查归属。`rigid` 强制每个索引连通部件随最近关节整体移动。若车轮和车身焊在一起，先拆开网格连接。多片式车轮允许轮胎、辐条与轮毂各自独立。
- `smooth` 根据顶点到骨段的距离查找最近骨段，只混合相邻骨段，按距离衰减保留至多四项并归一化。动画时使用当前关节矩阵乘绑定姿势逆矩阵，在网格局部空间做线性混合。相同网格、骨架、局部变换和模式的多个角色复用权重，独立保存动作相位和骨骼矩阵。
- 这是按形体比例初始化的工具。偏离模板的体型、弯曲的初始姿势、紧贴躯干的四肢、宽松衣服和近距离交叠可能串权或穿插。弯曲处需要足够的网格环线。面部、独立手指、毛发、肌肉保形与布料模拟需要专门制作。无法通过增加贴图分辨率解决这些问题。

## 导出可交换的动画模型

在解压后的工具目录运行。第二条命令也可直接使用自有的静态 GLB。输出必须使用新文件名。

```powershell
.\age-asset.exe figure humanoid worker.glb
.\age-asset.exe rig humanoid worker.glb worker-motion.glb
.\age-asset.exe skeleton examples/humanoid.age3d.json
.\age-asset.exe check examples/humanoid.age3d.json audit
```

可在 `rig` 命令末尾加一个校正文件，内容例如 `{"left_forearm":[0.48,1.37,0]}`。文件上限 64 KiB。选择模板和校正点由调用者负责，工具不会自动判断种类或方向。

输入为单场景、一个根节点、一个静态网格的 GLB 2.0。先应用对象变换，保持节点为单位变换。允许多三角图元、多个材质和共用 POSITION。需要 float VEC3 位置和稠密访问器，所有数据和图片内嵌于一个 BIN。请先解压压缩网格并移除已有蒙皮、动画和变形目标。CLI 限制 128 MiB、100 万顶点和 300 万个索引。导出保留源几何、UV、材质和图片，附加骨架、逆绑定矩阵、JOINTS_0、WEIGHTS_0 与按 30 Hz 采样的动画。

Rust 可直接调用 `agp::asset3d::binding::auto_bind` 处理顶点和三角索引，`rig_glb::bind_glb` 处理已有 GLB。导出的 GLB 可供其他工具使用。AGE 配方继续保存形体参数和模板名，无需同时分发 GLB。`view` 和 `check` 可以直接读取模型，或通过[统一实体清单](WORLD.md)把它与程序资产混合。

## 独立烘焙 2K 与 4K

```powershell
.\age-asset.exe bake examples/vehicle.age3d.json studio 2048 concrete-2k
.\age-asset.exe bake examples/vehicle.age3d.json studio 4096 concrete-4k
.\age-asset.exe bake examples/crew.age3d.json finish 4096 weave-4k
```

指定带 preset 的材质名和新目录。输出 `albedo.png` 按 sRGB 采样，`normal.png` 为线性切线空间法线，`orm.png` 为线性贴图，RGB 分别是环境遮蔽、粗糙度、金属度。`maps.json` 记录 GPU、分辨率、文件字节数和原始 RGBA 的 SHA-256。输出包含烘焙时的 tint，实例颜色、倍率和 UV 重复由宿主应用。

烘焙使用程序化纹理和高度场，不需要模型或云服务。可复用贴图不会自动展开 UV，也不会推断人物专属肤色、脸部细节、衣物图案或几何遮蔽。输入质量相同时，高分辨率主要改善近景采样。建议先用 256 或 512 试材质，再为特写选分辨率。三人样例为验证共享与变形，整套装束共用织物材质，包含护具和面罩。正式角色宜分开制作布料和硬质部件。

判断纹理精度时，还需看覆盖面积。例如一块 256 像素的织物铺满 5 厘米，每米约 5120 个纹素。4K 铺满 40 米就只剩约 102 个纹素。固定重复次数时，提高分辨率不会自动增加织物股数。可以同时调整 UV 密度和材质图案的尺度。

| 三张 RGBA8 方图 | CPU 原始像素 | 含全套 mip 的纹理估算 |
|---|---:|---:|
| 2048 | 48 MiB | 约 64 MiB |
| 4096 | 192 MiB | 约 256 MiB |

4K 按 16 块生成，用全图坐标及相邻一圈像素计算边缘法线。分块降低临时显存，CPU 仍有同步回读和最终三张完整图。场景可直接写 `"size":4096`。当前每个场景对去重后的 PBR 三图和 mip 总计限 256 MiB，因此一组 4K 加纯色材质可用，另一组独立纹理会超限。单独 `bake` 不改变场景分辨率和游戏包体。

## 一次复核四个示例

在 Windows 工具包根目录使用 PowerShell，给出一个新目录。

```powershell
.\Verify-Rigs.ps1 -Output review-01 -ExportMaps
```

脚本生成三对静态和动画 GLB，分别对四份源配方与独立包截图，比较同机位画面并写出 `results.json`。可选的 `-ExportMaps` 额外输出 2K、4K 织物贴图。比较源配方和独立包只检验打包一致性。检查历次美术修改时，应另用 `check --baseline` 指向已人工确认的上一版截图。

从源码运行时，在 autographics-prototype 目录执行以下命令。

```powershell
cargo build --locked --release -j 1 --bin age-asset
.\examples\asset3d\Verify-Rigs.ps1 -Exe .\target\release\age-asset.exe -Examples .\examples\asset3d -Output .\target\review-01
```
