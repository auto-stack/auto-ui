# AGE Human M1 · V15.5 真人参数底座和眼眶重建

2026-12-17 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [V15.4](age-human-m1-face-v15-4.md)

**结论。** 已用真人同拓扑网格建立 16 维面部形态模型，并在 AGE 上渲染统计面片与迁移后的 F1、M1。前脸重建可以从 22 个点推断更多三维顶点，但把低频形体整体叠加回既有角色会导致跨库回归。完整范围有 48 项超限，本轮采用局部迁移作为复评候选。头发亮度和眼周细节量更接近参考。面部轮廓基本持平，真人感仍受眼神、发根、口周和下颌限制。保持当前引擎与游戏默认预设。

## 看图与本地资产

[交互式复评页](../../artifacts/age-human-m1/face-v15-5-lab/index.html)支持切换两名角色、九组资产、机位、局部放大及发丝微移相位。以下为页面截屏，点击页面中的画面能查看对应的原始图。写实参考沿用上轮内置 imagegen 生成的 [F1](../../artifacts/age-human-m1/face-v15-4-lab/refs/f1.png) 与 [M1](../../artifacts/age-human-m1/face-v15-4-lab/refs/m1.png)。本轮不重新生成参考图。

| 角色 | 逐格复评 | 几何与材质 | 研究资产 |
|---|---|---|---|
| F1 | [正面](../../artifacts/age-human-m1/face-v15-5-lab/f1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-5-lab/f1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-5-lab/f1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-5-lab/f1-right.png) | [统计底座](../../artifacts/age-human-m1/face-v15-5-lab/f1-basis.png) · [迁移](../../artifacts/age-human-m1/face-v15-5-lab/f1-transfer.png) · [无发](../../artifacts/age-human-m1/face-v15-5-lab/f1-bare.png) · [眼睑](../../artifacts/age-human-m1/face-v15-5-lab/f1-lids.png) · [闭眼](../../artifacts/age-human-m1/face-v15-5-lab/f1-blink.png) · [同材质](../../artifacts/age-human-m1/face-v15-5-lab/f1-matched.png) · [眼球材质](../../artifacts/age-human-m1/face-v15-5-lab/f1-eyes.png) · [发丝](../../artifacts/age-human-m1/face-v15-5-lab/f1-fiber.png) | [配方](../../artifacts/age-human-m1/face-v15-5-lab/actors/f1/identity.at) · [完整 GLB](../../artifacts/age-human-m1/face-v15-5-lab/actors/f1/styled/f1.glb) · [无发 GLB](../../artifacts/age-human-m1/face-v15-5-lab/actors/f1/bare/f1.glb) |
| M1 | [正面](../../artifacts/age-human-m1/face-v15-5-lab/m1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-5-lab/m1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-5-lab/m1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-5-lab/m1-right.png) | [统计底座](../../artifacts/age-human-m1/face-v15-5-lab/m1-basis.png) · [迁移](../../artifacts/age-human-m1/face-v15-5-lab/m1-transfer.png) · [无发](../../artifacts/age-human-m1/face-v15-5-lab/m1-bare.png) · [眼睑](../../artifacts/age-human-m1/face-v15-5-lab/m1-lids.png) · [闭眼](../../artifacts/age-human-m1/face-v15-5-lab/m1-blink.png) · [同材质](../../artifacts/age-human-m1/face-v15-5-lab/m1-matched.png) · [眼球材质](../../artifacts/age-human-m1/face-v15-5-lab/m1-eyes.png) · [发丝](../../artifacts/age-human-m1/face-v15-5-lab/m1-fiber.png) | [配方](../../artifacts/age-human-m1/face-v15-5-lab/actors/m1/identity.at) · [完整 GLB](../../artifacts/age-human-m1/face-v15-5-lab/actors/m1/styled/m1.glb) · [无发 GLB](../../artifacts/age-human-m1/face-v15-5-lab/actors/m1/bare/m1.glb) |

## 数据及重建能力

[训练脚本](../../crates/autographics-prototype/tools/human_m1/face_v155_basis.py)使用本地 V6 训练分组。沿用[数据清单及使用范围](../../crates/autographics-prototype/tools/human_m1/face_v6_donors.py)，AST-Face 由 Yaopu Zhao 等发布，[原数据登记](https://doi.org/10.17605/OSF.IO/XK4F6)。40 人的中性网格各 33,390 顶点、66,190 个三角形。固定鼻尖和同序顶点，在联合 XYZ 上求协方差主方向，保留不对称。16 个分量解释训练数据方差的 97.73%，此数值不能解释成还原度。求解使用带正则的稳健最小二乘，每一系数限制在训练标准差 ±2 内。

另 8 人没有参与本轮基底训练。只提供 22 个三维点，排除这些点后以欧氏距离评估同序顶点。按人等权的[留出记录](../../artifacts/age-human-m1/face-v15-5-lab/basis/report.json)如下，单位均为名义毫米。

| 区域 | 平均脸 | 等比缩放平均脸 | 16 维拟合 |
|---|---:|---:|---:|
| 前脸 | 2.864 | 2.614 | 1.589 |
| 面颊 | 2.783 | 2.671 | 0.779 |
| 眼眶 | 2.170 | 1.997 | 1.122 |
| 口周 | 2.252 | 2.099 | 0.877 |

8 个身份来自早期研究，属于本轮的训练留出。只验证了从已知三维点恢复同拓扑网格的能力。F1、M1 是合成的中国成年角色，锚点取自各自绑定模型。AI 写实参考无实测相机、光照或同人扫描配对，未直接从该图推导三维坐标。

**高密度曲面。** 沿用 [V15.1](age-human-m1-face-v15-1.md) 的 Digital Reality Lab [HSRD-100](https://huggingface.co/datasets/digitalrealitylab/HSRD-100) 两份中性面扫及登记，保留 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 来源和本地修改记录。重新读取 LOD0 并核对 V9 前表面，028 与 081 的面部取样范围分别有 314,788 和 190,361 个三角面。以 0.5 mm 间隔提取深度图，分别用 10 个对应点配准，组合局部不同尺度曲率。采样间距不代表传感器精度。原始身份资料、基底和派生网格仍按本地研究用途管理。未将这些资料装入游戏包。

## 从统计面片到可动画角色

[原始面片检查](../../artifacts/age-human-m1/face-v15-5-lab/basis/actors.json)显示了前脸统计网格，它没有完整后脑、眼球、牙齿和骨架。AGE 角色保留原来可动画的拓扑、13 个表情目标、UV 和骨骼。[迁移实现](../../crates/autographics-prototype/tools/human_m1/face_v155_base.py)对平面锚点作薄板样条登记，传递沿深度方向的软组织起伏。区别于直接把三维形变完整地赋给动画网格，当前不能通过该步骤恢复耳后轮廓或任意方向的深度遮挡。

第一轮使用表层距离截断，在鼻翼薄壁上造成面积异常，未进入正式比较。修正后同一投影线用连续位移，共享顶点缝合，眼睑、眼球、睫毛和口缝单独保护。完整范围 `wide` 使用较大幅度的低频与局部位移。局部 `base` 减弱低频偏移，保护下巴并重新调整眶下控制量。后者实际移动 F1 的 20,350 个顶点和 M1 的 20,587 个顶点，最大位移 0.400、0.405 mm。

[迁移损失](../../artifacts/age-human-m1/face-v15-5-lab/basis/transfer.json)以同一 V15.4 登记，测量 AGE 曲面与拟合统计面的平均深度差，单位为名义毫米。表中依次为 V15.4、完整迁移、局部迁移加眼睑。目标曲面参与过拟合，这项诊断没有同人的独立真值。

| 角色 | 面颊 | 眼眶 | 鼻翼 | 下颌 |
|---|---|---|---|---|
| F1 | 2.042 / 1.787 / 2.027 | 1.779 / 1.605 / 1.770 | 3.280 / 2.959 / 3.210 | 3.314 / 2.892 / 3.328 |
| M1 | 2.023 / 1.784 / 2.016 | 2.287 / 2.011 / 2.267 | 3.354 / 3.031 / 3.281 | 3.416 / 3.018 / 3.418 |

完整范围更接近目标面片，但跨库偏差过大。局部版本保留的人物形态变化有限。去掉两份高密度曲面的贡献时，局部模型最大变化为 F1 0.069、M1 0.089 mm。改用零系数平均脸时分别为 0.116、0.058 mm。三维基底拟合的进步并没有等量传到最终角色。

## 扫描回归

[逐人扫描验收](../../artifacts/age-human-m1/face-v15-5-lab/gate.json)重算 3 库各 16 个中性网格。每人每库比较 10 项，保留每项均值增量 0.01 和逐人增量 0.05 的限值。AST 是名义毫米，HUTUBS 是毫米。48 个记录键与 40 + 8 的分组分开。曾用作开发检查，无独立盲测主张。

- 完整范围和局部模式分别加入同一眼睑配方。完整范围 46 项均值降低、14 项增加，48 项触及均值或单人失败条件。即使均值改善，也可能有单人明显退步。
- 局部模式 38 项均值降低、22 项增加，60 项均在容差内。最大均值退步为 F1 在 AST12 的眼眶 0.00912，最大个人增量为 0.01796。主动收紧了迁移量，未放宽阈值。
- [灰模三视角投影](../../artifacts/age-human-m1/face-v15-5-lab/contour.json)的平均绝对误差占头高百分比，F1 1.03672 → 1.03522，M1 0.75818 → 0.75979。六个机位的 CPU 和 AGE 抽样遮罩重合率为 1，仅验证投影一致性。

## 眼睑、眼眶与发丝

[眼睑模块](../../crates/autographics-prototype/tools/human_m1/face_v155_lid.py)用上、下睑缘局部曲线驱动球面滑移、上睑褶皱、下睑隆起和泪沟，睫毛整束随动。保留原有的眼球位置与完全闭眼端点。以下为模型 +X 侧，中央和左右距中心 9 mm 处相对高度用于定义弧度。

| 角色 | 上睑中央弧度，mm | 中央开口，mm | 外侧开口，mm |
|---|---:|---:|---:|
| F1 | 1.086 → 1.812 | 7.797 → 8.282 | 5.464 → 4.560 |
| M1 | 1.119 → 1.775 | 7.221 → 7.622 | 4.346 → 3.499 |

[眼部接触报告](../../artifacts/age-human-m1/face-v15-5-lab/contact/report.json)覆盖 18 个动作时刻和 13 个独立目标。未检出眼周皮肤自交或翻面。闭眼时切换角膜光学响应，统计任一 RGB 通道相差至少 2 的像素，正面、35°、60° 依次为 F1 0 / 5 / 9，M1 0 / 0 / 0。隐蔽眼球与皮肤、睫毛及泪膜与皮肤仍有内部交叠。闭眼光学差异为零也不能证明物理密合。

[发型](../../crates/autographics-prototype/tools/human_m1/face_v155_hair.at)调整发际线、分缝、额角、耳后覆盖及耳前碎发。M1 提高顶部发束。沿用原有发丝着色器。下列[微移结果](../../artifacts/age-human-m1/face-v15-5-lab/stability/report.json)依次为 V15.4 / 新发原材质 / V15.5。每个方向 13 个 0.25 像素相位，测原生相对 2× 超采样亮度残差的帧间变化，越低越稳。

| 角色 | 发际线 | 分缝 | 鬓角 | 耳后 |
|---|---|---|---|---|
| F1 | 5.027 / 5.290 / 4.804 | 3.290 / 3.163 / 3.877 | 9.602 / 8.443 / 7.333 | 2.395 / 2.016 / 2.065 |
| M1 | 3.335 / 2.983 / 2.824 | 5.428 / 5.367 / 5.864 | 5.786 / 6.104 / 6.321 | 4.258 / 2.933 / 2.994 |

## 实机与写实参考逐格检查

[固定窗口测量](../../artifacts/age-human-m1/face-v15-5-lab/reference.json)保留 V15.4 两张图的摘要、眼位和采样区。正面瞳距归一化为 124 个采样点，亮度是编码值加权的 0–255 标度，纹理细节量取两级高斯差值的标准差。每格为 **AI 参考 / V15.4 / V15.5**。观感、几何、亮度分开判断。

| 角色与机位 | 发顶亮度 | 眼周亮度 | 面颊细节量 |
|---|---|---|---|
| F1 正面 | 30.99 / 56.92 / 46.17 | 88.08 / 101.56 / 101.17 | 1.81 / 1.28 / 1.27 |
| F1 斜面 36° | 28.56 / 49.84 / 40.09 | 93.88 / 98.38 / 98.29 | 2.11 / 1.23 / 1.22 |
| F1 左光 | 30.02 / 45.94 / 33.82 | 78.41 / 85.94 / 85.67 | 1.83 / 1.20 / 1.19 |
| F1 右光 | 30.54 / 45.59 / 33.73 | 82.26 / 86.22 / 85.90 | 1.78 / 1.21 / 1.20 |
| M1 正面 | 17.19 / 54.40 / 43.44 | 92.49 / 93.65 / 93.23 | 2.36 / 1.19 / 1.18 |
| M1 斜面 31° | 31.07 / 49.27 / 38.27 | 95.72 / 90.04 / 89.80 | 3.47 / 1.18 / 1.18 |
| M1 左光 | 16.27 / 43.74 / 30.90 | 79.83 / 78.87 / 78.51 | 2.30 / 1.06 / 1.05 |
| M1 右光 | 24.93 / 43.57 / 30.57 | 91.26 / 79.04 / 78.70 | 2.70 / 1.05 / 1.04 |

- 发顶亮度四格平均绝对差 F1 19.55 → 8.43，M1 25.38 → 13.43。两人的发顶依然偏亮，M1 额角有发片边缘，F1 分缝仍过于均匀。
- 眼周细节量差 F1 2.60 → 2.27，M1 3.54 → 3.20。眼周亮度差 F1 7.37 → 7.10、M1 5.00 → 5.13。额外降低虹膜增益和眼白亮度并加深遮蔽后为 3.64 和 6.77，保留在 optics 栏。眼神仍偏固定，面颊的纹理差距没有缩小。
- [主对照](../../artifacts/age-human-m1/face-v15-5-lab/review.json)为 V15.4 无发和造型、完整范围、局部底座、加眼睑的无发、新脸旧发、新发旧图集、新发新材质、眼球材质试验，每组 24 张。全部用冻结 AGE、RTX 4060 Ti、Vulkan、1024² 与原相机、曝光和四套灯光，主对照 2× SSAA。完整输出共 432 条主对照、312 条微移、36 条眼部光学、12 条统计面片记录。重复复拍不另计。AGE 离屏验证未测游戏帧率和毛发物理。

## 资产体积与复现

F1 和 M1 的 Atom 文件分别为 1,345 字节和 1,340 字节，依赖共用 7,182,572 字节的 `basis/local.npz` 及各自的 V15.4 无发绑定模型、工具代码和配方。完整 GLB 为 F1 101,223,288 → 105,101,632 字节，M1 96,793,980 → 100,913,700 字节。没有重做游戏发行包压缩。两套角色都通过了 [Atom 重放](../../crates/autographics-prototype/tools/human_m1/face_v155_identity.py)的逐字节检查。已求出的系数优先于自动求解，单个系数取值区间为 [−2, 2]。自定义组合仍需重新验证几何和表情。

从仓库根目录用 PowerShell 复核。需要旧版研究缓存、固定的 AGE、V6/V9/V12 至 V15.4 记录、原始面扫、Python 科学计算环境和一致的 GPU 驱动。首次建档时，在保留既有输入的单独研究目录中，对各项 V15.5 实验命令将 `--replay` 换成 `--write`，其余还没指定模式的实验步骤加 `--write`。预览、本地导出和单元测试保持原命令。重建已存在资产时核对字节，不覆盖。

```powershell
$t = 'crates/autographics-prototype/tools/human_m1'
$b = 'artifacts/age-human-m1/face-v15-5-lab'
python -B "$t/face_v155_basis.py"
python -B "$t/face_v155.py" --replay
python -B "$t/face_v155_gate.py"
if ($LASTEXITCODE -ne 0) { throw 'Scan regression' }
python -B "$t/face_v155_contour.py"
python -B "$t/face_v155_lid_review.py" --replay
python -B "$t/face_v155_stability.py" --replay
python -B "$t/face_v155_identity.py" --replay
python -B "$t/face_v155_transfer.py"
python -B "$t/face_v155_metrics.py"
python -B "$t/face_v155_review.py"
python -B "$t/face_v155_preview.py"
python -B "$t/face_v155_export.py" "$b/actors/f1/identity.at" "$b/actors/f1/styled/f1.glb"
Push-Location -LiteralPath $t
try {
    $tests = (Get-ChildItem -File -Filter 'test_*.py').BaseName
    python -B -m unittest @tests jaw_test
} finally {
    Pop-Location
}
```

375 项测试通过。预览使用本机 Chrome 和 Playwright，检查两名角色的八类复评入口和 350、780、950、1432 像素视口。模型、参考板和扫描缓存均在本地研究目录，未随代码提交。下一步优先验证真实同人曲面如何迁移到动画拓扑，特别是鼻翼、嘴角、下巴和下睑。维持跨库回归记录，单独评价同人还原。
