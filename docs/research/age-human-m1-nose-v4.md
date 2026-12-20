# AGE Human M1 · 鼻部 V4 实拍重建、分区拟合与近景光照

2026-12-16　[设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [V3 供体基底与精细模型](age-human-m1-nose-v3.md)

## 复评入口

工作区以 `artifacts/age-human-m1/nose-v4-final/` 为准。`nose-v4/` 保留首轮未采用方案，`nose-v4-round2/` 保留 F1 追加试验之前的局部记录。独立包是 `artifacts/age-human-m1/AGE-Nose-04.zip`。解压后直接打开 `index.html`，无需联网。查看原始截图可单击放大。当前输出是 M1 研究样本，H1.8 观感待复评。

| 文件 | 用途 |
|---|---|
| `index.html`、`f1.html`、`m1.html` | 原两名成年角色 F1、M1。六个局部角度及全脸、张口、归零等动作检查。 |
| `studies.html` | A 小巧圆鼻尖、B 宽厚鼻翼、C 高凸下垂鼻尖。直接比较同一张 AI 参考、V3 精细目标和在该拓扑上重拟合的 V4。 |
| `lights.html` | 固定 30° 仰角和光强，对照斜上左、斜上右、顶光、右后上方掠射光。 |
| `evidence.html` | V3 原始、只换几何、只换材质及两者合用。另列两组来自真实照片的形状拟合和 AGE 渲染。 |
| `calibration.json`、`shape.json`、`report.json` | 标定及重建、形状及分项检查、配对截图与文件散列。原始照片和扫描不进包。 |

**采用建议。** 近景光路继续按材质单独启用。M1 和 B 侧貌适合重点复评。F1 原版应保留作为可选方案。B 的鼻翼体量和 A、C 的鼻底没有达到参考观感。AI 图的视角、裁切、皮肤和光源都不完全一致，二维分数不能替代三维距离或人的观感。

## 两套实拍如何验证

采用 Digital Reality Lab 的 [HSRD-100](https://huggingface.co/datasets/digitalrealitylab/HSRD-100)，原始数据按 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 署名。提取配套相机、照片、掩码和局部网格，进行刚体配准、人工二维取点、三角化、稠密匹配和局部参数拟合。原始拍摄标签 [HSR0028-Body-058](https://huggingface.co/datasets/digitalrealitylab/HSRD-100/tree/main/data/HSR0028/HSR0028-Body-058) 和 [HSR0081-Body-014](https://huggingface.co/datasets/digitalrealitylab/HSRD-100/tree/main/data/HSR0081/HSR0081-Body-014) 以下简记为 028 和 081。V3 已用过 028 同姿态、081 的 020 姿态。081 性别元数据互相冲突，仅按采集编号记录。F1、M1 只是各自的参数接收底座。

[输入检查](../../crates/autographics-prototype/tools/human_m1/nose_inputs.py)固定两套清单的 37 和 34 份文件。原始大包在本地按范围取样，输入保留官方地址和 SHA-256。[标定](../../crates/autographics-prototype/tools/human_m1/nose_calibrated.py)读取锁定的 Brown3 XMP。用离地 60～1150 mm 的摄影测量点与 LOD0 OBJ 拟合无缩放刚体变换。1370 mm 以上留出点到局部切平面的中位数与 P95 分别为 0.058 / 0.260、0.045 / 0.216 mm。该指标用于排除坐标错误。

两组共 21 台相机，分辨率 3712 × 5568。分别用 7 台拟合，4 台和 3 台留出。73 个训练像素对和 41 个留出像素对含辅助皮肤标记。孔顶、内角、外角各左右两点按人工标注来三角化。六点到最近扫描面距离中位数分别 0.123、0.229 mm，沿表面滑移的点也可能取得很小读数。

| 拍摄 | 留出机位 | 六点重投影 RMS 中位数，全部 / 合格机位 | 通过检查的左右孔顶 RMS |
|---|---|---:|---:|
| 028 | A02、A03、A11、FA02 | 4.48 / 4.48 px | 2.55 / 3.85 px |
| 081 | A03、A11、B07 | 333.90 / 9.90 px | 5.69 / 7.74 px |

081 的 A11 是离群项。用官方人像掩码在图高前 25% 与后 30% 检查左右轮廓，20 px 一条，153 次边界比较的绝对偏移中位数约 515 px，其他机位中位数均小于 25 px。诊断门槛为 100 px，在发现异常后增加。没有用留出照片反调相机、点位或样本。全部机位误差仍保留全部数据，合格机位统计仅作诊断。

## 由照片恢复可见曲面

[平面扫描实现](../../crates/autographics-prototype/tools/human_m1/nose_stereo.py)采用[多视立体按深度分层匹配的思路](https://www.cv-foundation.org/openaccess/content_cvpr_2014/papers/Sinha_Efficient_High-Resolution_Stereo_2014_CVPR_paper.pdf)。028 固定 A05、A04、A06、A07、AB02，081 固定 B04、A05、A06、B05、B06。先给定鼻尖附近粗框和朝向。平面间距 0.3 mm，从 −36 到 +9 mm，面内采样间距 0.275 mm。在 9 × 9 邻域计算零均值归一化互相关，剔除四个邻机位中最差的一路。四向动态规划抑制离群深度，抛物线插值后用相同的区域统计。支持条件为相关分数大于 0.62 且最优深度未落在两端。跨越 1.25 mm 的网格边不连面。

| 拍摄 | 全区点数 | 全区中位 / P95 / RMS，mm | 支持率 | 支持区中位 / P95 / RMS，mm | 支持区网格顶点 / 面 |
|---|---:|---:|---:|---:|---:|
| 028 | 13,899 | 0.246 / 1.342 / 1.843 | 57.4% | 0.224 / 1.067 / 0.761 | 7,845 / 13,085 |
| 081 | 13,899 | 0.307 / 5.181 / 2.196 | 47.4% | 0.243 / 1.674 / 1.276 | 6,392 / 9,989 |

点到面取 12 个邻近三角形候选中的最近投影，单向统计。支持率是采样点占比。网格仅表达每个投影方向的首层，无法恢复反折的孔壁。坐标配准和诊断用到配套网格，深度选择与本次形状求解没有用它作目标。照片和网格均来自同一摄影测量项目，不能据此推断独立实测精度或新身份泛化。

[向 AGE 转参](../../crates/autographics-prototype/tools/human_m1/nose_photo_fit.py)从 V3 两名成人开始，分别用照片重建面做刚体对齐，固定姿态后对外表面做七轮有界点到切平面求解。用顶点面积、法向一致性与距离加权，保留形状先验。每次只求解 20 个参数。以下距离在同一对齐和固定外表面采样集上测量。

| 映射 | 外表面点 / 有对应点 | 面积加权 RMS，mm | 全部受测点中位，mm | 全部受测点 P95，mm |
|---|---:|---:|---:|---:|
| 028 → F1 | 1,570 / 1,151 | 1.231 → 1.117 | 0.614 → 0.496 | 2.640 → 2.499 |
| 081 → M1 | 1,398 / 1,000 | 1.205 → 1.167 | 0.424 → 0.326 | 2.402 → 2.320 |

两组改善有限。081 的有对应点子集 P95 从 1.852 增至 1.868 mm。照片重建精度和能用程序化参数表达的精度必须分别说明。

## 同一批合成参考的复评

[几何](../../crates/autographics-prototype/tools/human_m1/nose_anatomy.py)从焊接的原环线构造内外侧、穹窿、鼻槛、鼻小柱及孔壁的局部形变。通过样条引导、边界渐退、拉普拉斯和弯曲项进行平滑。支撑控制使部分内外环反向移动。几何控制模拟组织支撑，没有单独建模真实软骨或材料力学。原两人保留原拓扑、UV、绑定、权重、动画、形变位置差分及固定相机。

[搜索与回放](../../crates/autographics-prototype/tools/human_m1/nose_v4_fit.py)沿用 [V3 六视图](age-human-m1-nose-v3.md)和原有参考。以 V3 成人及高密度模型为起点。四个可测机位先作有界探测，再用实际 AGE 图像响应拟合局部步长。每个有效角度采用比例绝对差加 1.72 倍轮廓差及 0.27 倍侧面转角差。另计翼缘间距、孔壁可见投影的约束。成人计入相对原版的退化惩罚。筛选前检查边缘、环线朝向、局部法线与网格。AI 参考无真实相机，四个角度参与调参，下表反映拟合误差。左右 45° 只目视。

首轮 F1、M1 的轮廓均值升至 1.225、1.170。保留原始结果并加入[成人小范围探测](../../crates/autographics-prototype/tools/human_m1/nose_v4_refine.at)。F1 追加 10 个候选未得到更低综合损失，仍保留 12 号。C 的首轮因正面不稳定而中止，改成在所有候选之前冻结原参考与 V3 都能测量的视角，候选不能自行放弃任何一个。C 两次法线转角超限均被剔除。正式搜索的候选计数和入选序号依次为 F1 31/12、M1 21/15、A 13/10、B 13/12、C 16/14。前 21 个 F1 候选复用已验散列与读数。首轮和重试分别保留。

每格为「比例误差 / 轮廓误差」，按 V3 → V4 排列，单位为百分点，越低越好。比例误差使用三个归一化量，轮廓用侧面采样或两孔径向曲线。B 正面参考和 C 正面两版截图分割不稳，未纳入均值。

| 对照 | 正面 | 侧面 90° | 仰视 30° | 鼻底 65° |
|---|---|---|---|---|
| F1 | 0.80/1.10 → 1.02/1.08 | 0.61/0.61 → 0.77/0.78 | 2.33/1.31 → 1.40/1.29 | 0.62/1.20 → 1.37/1.27 |
| M1 | 1.21/1.43 → 1.15/1.11 | 0.45/0.27 → 0.33/0.26 | 1.09/1.19 → 0.78/1.27 | 0.68/1.38 → 0.48/1.22 |
| A | 7.71/2.37 → 3.54/2.33 | 5.98/3.36 → 4.08/3.04 | 2.03/0.82 → 2.00/1.22 | 3.49/1.67 → 3.66/2.47 |
| B | 目视 | 4.14/5.62 → 0.67/1.66 | 0.74/1.06 → 1.38/1.38 | 2.17/1.57 → 2.89/2.01 |
| C | 目视 | 3.05/2.73 → 2.98/2.88 | 5.66/3.27 → 3.73/1.79 | 6.55/1.94 → 6.67/2.76 |

成人 8 组配对，比例 0.973 → 0.912，轮廓 1.061 → 1.035。F1 两项均值都退步约 0.05 个百分点，M1 仰视轮廓退步约 0.08。精细样本 10 组配对，比例 4.152 → 3.160，轮廓 2.440 → 2.155。B 的改善集中在侧面，仰视与鼻底退步。A 的侧面转角差 4.86° → 6.84°，C 的鼻底比例仍差 6.67 个百分点。五组的变化都不能推断到真人身份。

### 边缘与遮挡

[形状回读](../../crates/autographics-prototype/tools/human_m1/nose_v4_shape.py)按内壁与孔缘两组种子的网格测地距离赋权，以 0.1 mm 栅格做深度检测，两代重算。以下是局部环线间距与可见内壁投影，和 V3 旧报告的顶点色标记不可直接对比。间距未测量组织实体厚度。

| 组 | 外侧缘平均间距，mm | 正侧可见内壁，mm² | 仰视可见内壁，mm² | 最大顶点位移，mm |
|---|---:|---:|---:|---:|
| F1 | 1.096 → 1.238 | 0 → 0.06 | 74.67 → 77.27 | 0.325 |
| M1 | 1.047 → 1.164 | 0 → 0.36 | 76.27 → 83.78 | 0.703 |
| A | 0.938 → 1.241 | 0 → 0 | 83.28 → 91.36 | 2.052 |
| B | 0.920 → 1.128 | 0 → 0 | 81.01 → 107.84 | 2.660 |
| C | 1.091 → 1.379 | 0.16 → 0.01 | 66.22 → 60.87 | 1.242 |

几何间距加大不保证孔壁可见。A、B 的 90° 仍完全遮挡标记内壁，C 只剩一个投影样点。近零读数对视角和标记门槛敏感。在全部样本上强求更大投影会带来不自然的孔洞。下一轮应引入低角度实拍的真实遮挡边界，分别约束鼻翼外展、鼻槛内收、鼻小柱与后缘。

### 材质与光照

[烘焙器](../../crates/autographics-prototype/tools/human_m1/nose_portrait.py)产生 1024² 的线性 RGBA 遮蔽、粗糙度、相对薄度与扩散权重，以及程序化 256² 周期微法线。固定种子 814325、法线强度 0.52、扩散强度 1、薄区系数 0.93。使用 [AGE 导入约定](../../crates/autographics-prototype/examples/asset3d/AI.md#v4-近景皮肤材质)和 [WGSL](../../crates/autographics-prototype/src/render3d/lighting_env.wgsl) 的显式开关。参考[实时皮肤散射与透光思路](https://developer.nvidia.com/gpugems/gpugems3/part-iii-rendering/chapter-14-advanced-techniques-realistic-real-time-skin)，实际实现采用局部法线和光向的近似，没有体积积分、全屏扩散或光谱标定。F1、M1 烘焙后 GLB 分别增加 147,476、147,148 字节。每份的引擎纹理预算增加 349,524 字节，两个 GLB 仍约 12.1、11.6 MB。

| 四角度平均比例 / 轮廓，百分点 | V3 | 只换几何 | 只换材质 | V4 合用 |
|---|---:|---:|---:|---:|
| F1 | 1.089 / 1.055 | 1.312 / 1.159 | 1.279 / 1.025 | 1.138 / 1.104 |
| M1 | 0.856 / 1.067 | 0.770 / 1.013 | 0.961 / 1.049 | 0.686 / 0.965 |

材质会改变图像暗区边界。不能用暗区变大推断孔壁变薄。[换灯工具](../../crates/autographics-prototype/tools/human_m1/nose_lights4.py)使用 4096 阴影图、0.5 m 半径，相机目标为阴影中心。棚墙距中心 9 m 且顶高 10 m，斜向灯必须越过墙顶。仰视 30° 固定窗口，逆光孔周梯度 P99 分别为 8.87 → 9.70 与 10.22 → 11.60 灰度级/像素，右翼缘亮度 P95 从 155.86、160.65 降到 136.44、140.01。孔缘更鲜明，局部仍偏暖，材料响应还需对光源和实测皮肤做标定。

独立渲染对照见 `artifacts/age-human-m1/skin-v4-lab/tests.json`。旧角色用新版查看器回放 24 帧逐字节一致。固定 M1 几何时，作用权重为零可屏蔽微法线及薄区开关。斜上光下，阴影图从 512 / 1.85 m 切换到 4096 / 0.5 m，旧材质窗口差异为零，近景分支改变 32,408 个像素，平均绝对差 0.896/255。该实验确认分支生效，不证明皮肤真实性。

## 实机、复现与归档

- Windows、NVIDIA GeForce RTX 4060 Ti、Vulkan。AGE 每帧 768 × 768，SSAA 2。原两人 48 帧，三个精细样本 36 帧，换灯 16 帧，分项对照 16 帧，照片拟合 8 帧。[报告回读](../../crates/autographics-prototype/tools/human_m1/nose_v4_report.py)共检查 124 帧和 288 份工作区证据散列。七个模型均通过原生窗口首帧检查。
- Python 合计 91 个测试、Rust 导入相关 4 个测试通过。Chrome 逐一检查 79 种角度及人物组合，另核对两套单人图集、分项页 40 张原图、放大与手机宽度显示。
- [便携包](../../crates/autographics-prototype/tools/human_m1/pack_nose_v4.py)内 221 个文件，共 129,616,853 字节，SHA-256 为 `16f2309dfb6fb4697bd2ede1de9dd7c6285f49159c20e5166d306870f8082d76`。解压后用包内查看器逐场景复拍，32 个场景 124 帧最大像素 MAE 为 0，表示同机可复现。包包括多组 GLB、对照图和引擎，与单个游戏角色的成本不同。
- 制作用的 Python、Atom 和实拍观测表在仓库工具目录。烘焙样本与 ZIP 位于本地忽略目录。真人数据仅为研究用的独立实验，未替换原两人或三组美术预设。生产系统还需要自动定位、独立身份留出、实测光照与艺术验收。

### 只读复验

在仓库根目录执行。复用已有 V1、V3、multiview、nose-donors 和 nose-calibration 工作区资料。引擎散列为 `302eb141cba94533ffeb572b8dd3fe2d7645850360fd229b7a1d548ea6daec2a`，使用归档副本以免后续重新编译影响回读。

```powershell
$t = 'crates/autographics-prototype/tools/human_m1'
$h = 'artifacts/age-human-m1'
$u = "$h/nose-v4-final"
$exe = "$h/nose-v4-work/age-asset.exe"
$cp = "$h/nose-calibration"
python -B "$t/nose_inputs.py" $cp
python -B "$t/nose_calibrated.py" $cp --check-world
python -B "$t/nose_calibrated.py" "$cp/hsr0081" --check-world
python -B "$t/nose_photo_fit.py" $u --exe $exe
python -B "$t/nose_stereo.py" $u
python -B "$t/nose_v4_shape.py" $u --exe $exe
python -B "$t/nose_lights4.py" $u --exe $exe --verify
python -B "$t/nose_v4_report.py" $u --exe $exe
& $exe view "$u/after/f1.age3d.at" --smoke
```

### 从头生成

在同级新输出目录复现。准备好原 V3 两名成人、三份精细模型、五套 AI 图集和包含基础摄影棚的 multiview 工程。两套相机 [028 清单](../../crates/autographics-prototype/tools/human_m1/calibration/hsr0028/inventory.json) 和 [081 清单](../../crates/autographics-prototype/tools/human_m1/calibration/hsr0081/inventory.json) 包含六份原始 ZIP 的官方链接。若需从本地完整原包提取资料，给 `nose_inputs.py` 追加 `--archives` 和原包目录。此入口只读本地原包。本次验证使用与清单散列一致的范围取样，未下载整套大包。相机新目录用 `nose_calibrated.py` 分别加 `--prepare --write --audit`，已有目录用上面的回读命令。稠密数据可先在新建的相机目录独立重建，再跑转参。已有 `depth.npz` 的工作区可跳过第一段。

```powershell
$out = "$h/nose-v4-repeat"
New-Item -ItemType Directory -Path "$out/studies" -ErrorAction Stop
python -B "$t/nose_stereo.py" $out --depth-only --write
Copy-Item -LiteralPath "$h/nose-v3/refs" -Destination "$out/refs" -Recurse
foreach ($letter in 'a','b','c') {
    Copy-Item -LiteralPath "$h/nose-v3/studies/$letter.png" -Destination "$out/studies/$letter.png"
}
foreach ($name in 'CREDITS.md','NOTICES.md') {
    Copy-Item -LiteralPath "$u/$name" -Destination "$out/$name"
}
python -B "$t/nose_v4_fit.py" $out all --exe $exe
python -B "$t/nose_photo_fit.py" $out --write --exe $exe
python -B "$t/nose_stereo.py" $out --write
python -B "$t/nose_v4_shape.py" $out --exe $exe --isolate
python -B "$t/nose_v4_shape.py" $out --exe $exe --write
python -B "$t/nose_lights4.py" $out --exe $exe
python -B "$t/nose_v4_report.py" $out --exe $exe --write
python -B "$t/nose_v4_review.py" $out
python -B "$t/pack_nose_v4.py" $out "$h/nose-v4-repeat.zip" --exe $exe --replay
```
