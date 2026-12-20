# AGE Human M1 面部 V11 · 成年双人近景

2026-12-16 · [系统设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [V10 基线](age-human-m1-face-v10.md)

**本轮最明确的进步在唇线和侧面下巴。** 同一材质、灯光和无发条件下，F1 和 M1 的正面及侧面更接近成人参考。换成完整造型后，F1 的正面仍改善，M1 的正面略退，二人的原 45° 斜面均退步。眼周反光明显减少，眼睛的图像比例仍不稳定。H1.8 保持待人工复评。

## 查看实机结果

- [同机位审阅页](../../artifacts/age-human-m1/face-v11-lab/index.html)支持正面、侧面、五档斜面、材质对照、局部放大和灯光切换。[原始成人参考图](../../artifacts/age-human-m1/face-v9-lab/surface/refs/adult-face.png)来自前期 AI 灰模图集。
- [11.3 秒动态对照](../../artifacts/age-human-m1/face-v11-lab/movie/age-v11-motion.mp4)采用上排 F1、下排 M1，左 V10、右 V11。前 8.1 秒按相同时间采样。其后左栏停在中性，右栏展示四个新动作。视频无音轨。
- [眼部五组对照](../../artifacts/age-human-m1/face-v11-lab/eye/study/index.html)和[双档实机复评](../../artifacts/age-human-m1/face-v11-lab/runtime/index.html)可分别核查眼部光学和自动选档。[本机复评工程包](../../artifacts/age-human-m1/AGE-Face-11-local.zip)只含两个合成角色的 Atom 和 AF9 资产，需使用 V11 版 AGE。
- [完整测量](../../artifacts/age-human-m1/face-v11-lab/comparison.json)、[角度扫描](../../artifacts/age-human-m1/face-v11-lab/angles/report.json)、[颊宽敏感性](../../artifacts/age-human-m1/face-v11-lab/width.json)和[证据清单](../../artifacts/age-human-m1/face-v11-lab/evidence.json)保存在本机研究目录。

## V11.1 同一条件下比较

[基线清单](../../crates/autographics-prototype/tools/human_m1/face_v11.at)固定合成角色 F1、M1 的无发文件、带发文件、旧镜头和成人参考的摘要。本次没有使用 028、081 的真实身份和照片代替这两个角色。原成人图为无发、非标定的中性灰模，只能比较投影比例和轮廓。没有同一人物的真实发型、肤色或表演真值。

[实机程序](../../crates/autographics-prototype/tools/human_m1/face_v11.py)按七组条件重拍。旧镜头、灯光、曝光、背景与动作时间均来自 V10。在新引擎上重新加载旧 GLB，逐图核对原存档。每帧 1024 × 1024，2× SSAA，Vulkan，RTX 4060 Ti。

| 目录 | 脸部几何 | 材质与发型 | 比较目的 |
|---|---|---|---|
| old | V10 | V10，无发 | 原始基准 |
| geometry | V11 | 完整保留 V10 的无发材质 | 仅替换位置、法线与对应的形变增量 |
| features | V11 | 新眼唇，原有皮肤，无发 | 眼周和唇部外观的贡献 |
| bare | V11 | 新眼唇和皮肤，无发 | 肤色与光学层的贡献 |
| styled10 | V10 | 原完整造型 | 旧带发基准 |
| groom10 | V11 | 新脸与旧发型 | 分开发型和脸部变化 |
| styled | V11 | 新脸与新发型 | 最终角色 |

同材质组核对纹理、UV、顶点色、材质声明和采样器的散列。几何组另核对拓扑、位置、法线、关节权重与原九路形变。无发的前四组在左前光、右前光和掠射光下各复拍一张。另设一套共同的四灯棚拍环境用于近看，不混入原机位分数。

### 逐人结果

[测量程序](../../crates/autographics-prototype/tools/human_m1/face_v11_compare.py)沿用 V8 的固定检测器和轮廓规则。正面及斜面为 13 个特征比例相对参考图的平均绝对差，以颊宽百分点计。侧面按鼻尖回退轮廓与头高计算，单位为头高百分点。数值越小越好。发型改变头高，带发侧面只看原帧。不同单位不合并。

| 角色和角度 | V10 无发 | 仅换几何 | 新眼唇 | V11 无发 | V10 带发 | 新脸旧发 | V11 带发 |
|---|---:|---:|---:|---:|---:|---:|---:|
| F1 正面 | 0.681 | **0.517** | 0.615 | 0.642 | 1.269 | 1.122 | 0.730 |
| F1 45° | **4.383** | 4.611 | 4.629 | 4.930 | 4.395 | 4.554 | 5.748 |
| F1 侧面 | 0.853 | 0.665 | 0.663 | **0.664** | — | — | — |
| M1 正面 | 0.718 | **0.575** | 0.579 | 0.733 | 0.934 | 0.943 | 1.034 |
| M1 45° | 3.574 | 3.437 | **3.434** | 3.584 | 4.858 | 6.065 | 7.466 |
| M1 侧面 | 0.491 | 0.415 | 0.414 | **0.415** | — | — | — |

**为何斜面偏差这么大？** 参考图的估计偏航分别约 −23.4° 和 −26.4°，V10 无发的 45° 实机投影被检测为 −32.7° 和 −36.4°。这是图像检测器的估计角与物理相机角的区别。M1 在 45° 下保持实际脸部几何不动，加入新发型就使检测颊宽由 425.4 变成 363.4 像素。只把分母固定到无发宽度，其带发误差由 7.466 变为 4.663。旧带发版同法复算是 4.206，仍有退步。F1 复算后为 4.040 → 5.270。不能把差距全部归因于颊宽变化。

看过主结果后做了[相机敏感性复查](../../crates/autographics-prototype/tools/human_m1/face_v11_angles.py)。在 25、30、35、40、45 度中仅依据 V10 无发估计偏航与参考的差值选择，两个角色均选择了 30°。这个角度下 F1 无发从 1.913 降至 1.760，M1 从 0.917 降至 0.625。带发仍分别由 2.992 增至 3.167、由 1.061 增至 1.402。复查没有改写 45° 基准。

## V11.2 眼睛、嘴唇和下巴

[眼部模块](../../crates/autographics-prototype/tools/human_m1/face_v11_eye.py)在原网格上重做眼球后退、睑缘和眼角过渡、睫毛、眉毛支撑带及泪线。着色器增加虹膜纤维、瞳孔过渡、眼睑遮光、巩膜色差和泪膜反射。沿用 `age_eye_optics_v1`，V10 使用 y=0.045 的旧 UV 岛，V11 使用 y=0.125 的独立区域。V11 折射与平面虹膜对照的 U 中心分别为 0.80 和 0.90。保留 V10 原渲染路径。

| 独立眼部近景 | F1 | M1 |
|---|---:|---:|
| 固定窗内亮度超过 180 的像素，V10 → 只换眼部几何 → V11 | 498 → 585 → 79 | 314 → 415 → 69 |
| 闭眼中央最大间距，V10 → V11，模型毫米 | 0.114 → 0.110 | 0.108 → 0.096 |
| 无发正面眼周比例误差，V10 → 只换几何 → V11 | 0.449 → 0.406 → 0.644 | 0.677 → 0.659 → 1.039 |

高亮数来自 369 × 139 窗，包含皮肤和睫毛。反光减少主要来自材质，不能据此声称形状更准。中央闭合按每眼 57 个位置测量。眼球与皮肤相交峰值仍有 1,456 和 1,569 对，M1 的眼球与眼部细节最多 27 对。闭眼睫毛、眉毛支撑边缘和泪阜仍需复查。相交计数不能直接换算成可见穿入面积。

[唇颏模块](../../crates/autographics-prototype/tools/human_m1/face_v11_lip.py)用连续位移场调整唇珠、上下唇突度、唇线、下颌宽度和颏唇沟。通过局部粗糙度、遮蔽和接触槽着色法线减少银白反光。嘴角左、右以角色自身方向命名，新增时刻为 8.50、9.30、10.10、10.90 秒。原九路动作时间和权重保持不变，新增四路分别独立起落。

| 无发版，V10 → V11 | F1 | M1 |
|---|---:|---:|
| 正面口部比例误差 | 0.668 → 0.168 | 0.377 → 0.135 |
| 侧面口部轮廓误差 | 0.931 → 0.725 | 0.825 → 0.406 |
| 侧面下巴轮廓误差 | 1.398 → 0.427 | 0.470 → 0.216 |
| 正面下颌比例误差 | 0.966 → 1.111 | 0.949 → 0.656 |
| 唇缝附近低彩度亮点像素 | 179 → 2 | 263 → 25 |

亮点统计使用固定 128 × 24 像素窗，显示亮度大于 70 且蓝通道大于红通道的 86%。两人各 30 个关键帧与 29 个中点中未检出口腔穿插、皮肤自交、翻面或退化。检测排除共面接触与共享顶点，不能保证任意组合或连续时间下无碰撞。M1 近看仍有细小亮边。

## V11.3 皮肤和头发

[光谱读取](../../crates/autographics-prototype/tools/human_m1/face_v11_spectra.py)采用 [NIST 参考皮肤反射率](https://www.nist.gov/publications/reference-data-set-human-skin-reflectance)的[公开数表](https://catalog.data.gov/dataset/reference-data-set-of-human-skin-reflectance)，读取 100 组样本的三次重复测量和均值。用 [CIE 1931 二度观察者](https://cie.co.at/datatable/cie-1931-colour-matching-functions-2-degree-observer)及 [D65](https://cie.co.at/datatable/cie-standard-illuminant-d65) 在 380～780 nm 的加权积分转到线性 sRGB。CIE 数表从固定的 [colour-science 0.4.7](https://pypi.org/project/colour-science/0.4.7/) wheel 读取数据字面量，未安装或执行包代码。原始文件及 wheel 摘要固定在脚本中。

[皮肤配方](../../crates/autographics-prototype/tools/human_m1/face_v11_skin.at)分别指定亮度目标 0.392 和 0.318。这是造型选择，与性别或群体统计无关。取最近 12 组样本的通道中位数作为底色约束，F1 约为 (0.535, 0.361, 0.282)，M1 约为 (0.465, 0.284, 0.209)。反射率包含多种光学贡献，未测得两位合成人物各自的绝对漫反射、油脂或色卡。不能据此把成片称为经过逐人实拍标定的皮肤。

[皮肤编译](../../crates/autographics-prototype/tools/human_m1/face_v11_skin.py)在 2K 底色、1K 光学图和重复使用的 256² 法线图中生成区域色差、细小色素点、毛孔、胡茬及粗糙度变化。[着色器](../../crates/autographics-prototype/src/render3d/lighting_env.wgsl)用 `age_dermis_v1` 控制近景散射、暗部暖色过渡和高光。三向光下，相同几何和眼唇的皮肤前后对照中，颊部 RGB 平均绝对差 F1 为 2.61～3.01，M1 为 3.44～3.85，均按 8 位通道计。差值只表示光学效果可测。

[头发模块](../../crates/autographics-prototype/tools/human_m1/face_v11_hair.py)用连续梳流面、分缝根丝、鬓发和独立碎发代替大块相互交叉的前发，使用纵向 UV 控制各向异性反射。第一版发根埋入头皮形成额头三角空白，终版重排前排引导线并补入短根丝。F1 发缝仍偏直，鬓角有亚像素锯齿。发型刚性随头，未加入物理摆动。

## V11.4 分级、复验和重放

直接套用 V10 粗脸拓扑时，F1、M1 中档嘴唇分别出现 28、20 对自交。因此本轮中档保留完整面部，减少发束。两档在 59 个时刻的口眼结果逐项一致。网格同时加载，贴图共享。对照包尺寸与显存需要分开评估。

| 角色 | 高清三角形 | 中档三角形 | 高清 GLB | 高清 AF9 | 中档补丁 |
|---|---:|---:|---:|---:|---:|
| F1 | 319,596 | 239,344 | 82.60 MB | 17.32 MB | 0.656 MB |
| M1 | 313,710 | 233,218 | 81.47 MB | 15.90 MB | 0.650 MB |

[本机 ZIP](../../artifacts/age-human-m1/AGE-Face-11-local.zip)共 34,539,608 字节，不含引擎、参考图与实验资料。两人四种选档模式共 48 帧，自动档与显式同档 GLB 像素一致。解包后 12 帧均与存档一致。两档网格驻留，降低包体没有同比减少峰值内存。研究包限本机复评。

主流程按 7 组共渲染 242 张标准帧，全部重拍一致。另有三向光 24 张、斜角 50 张、眼部 40 张、棚拍 24 张。部分镜头为复用条件的重拍。视频使用 776 张原生渲染，20 fps，226 帧。主页面在 Chrome 检查 116 个状态、链接、缩放、视频和移动宽度。217 项 Python 单测、80 项 Rust 资产测试及 8 种错误输入检查通过。

### 本机命令

在仓库根目录运行。已有记录按只读方式复核。查看两个解包场景时，将命令中的场景路径指向相应目录的 `entities.age3d.at`。

```powershell
$t = "crates/autographics-prototype/tools/human_m1"
$l = "artifacts/age-human-m1/face-v11-lab"
python -B "$t/face_v11.py"
python -B "$t/face_v11.py" --step replay
python -B "$t/face_v11_compare.py"
python -B "$t/face_v11_angles.py"
python -B "$t/face_v11_eye_review.py"
python -B "$t/face_v11_studio.py"
python -B "$t/face_v11_video.py" verify
python -B "$t/face_v11_runtime.py" --replay
python -B "$t/pack_face_v11.py"
python -B "$t/face_v11_runtime_review.py" --check-errors
python -B "$t/face_v11_review.py"
& "$l/runtime/age-asset.exe" view "$l/runtime/f1/patch.age3d.at"
```

另建实验时，准备既有 V8～V10 基线、同版本视觉检测环境、V11 着色器构建的 AGE 程序，以及 `face-v11-lab/spectra/nist.txt` 和 `colour_science-0.4.7-py3-none-any.whl`。入口选择隔离的 `--work` 目录并运行 `face_v11.py --step all`。上面各复评脚本按顺序用 `--write` 新建记录。视频依次执行 `v10`、`v11`、`encode` 和 `verify`，使用 PyAV 及 Pillow。新环境的原帧可能因驱动而不同，应保存独立证据。

下一步优先建立可见轮廓、几何投影与图像检测的独立测量，针对 45° 的颊宽及眼周误差补足真实相机约束。随后处理眼神、睑缘可见交叠、碎发抗锯齿和实拍多光照校准。
