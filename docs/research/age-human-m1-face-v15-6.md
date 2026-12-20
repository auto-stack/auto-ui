# AGE Human M1 · V15.6 面部动作、同人复测与肤质

2026-12-20 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [V15.5](age-human-m1-face-v15-5.md)

**本轮判断**　F1、M1 的面颊细节和发顶亮度更接近参考，F1 在闭眼斜视角不再出现上轮测得的角膜亮点。微笑预测在统计面片上有明显收益，转回完整绑定头后，M1 的嘴角动作变化很小。下巴、发际线和目光仍显人工。保留局部迁移作为研究候选，等待人工复评。引擎和游戏默认角色保持原样。

## 看图

[打开 AGE 交互对照](../../artifacts/age-human-m1/face-v15-6-lab/index.html)可切换 F1 中国成年女性和 M1 中国成年男性、灯光、表情、局部放大和微移相位。首页依次展示 AI 写实参考、V15.5 和 V15.6 新材质。判断脸型请另看同材质和无发两栏。[两名真实受试者的同人验证](../../artifacts/age-human-m1/face-v15-6-lab/paired/index.html)独立成页。

| 角色 | 写实参考与两版 AGE | 结构与动作 | 外观检查 | 本地研究资产 |
|---|---|---|---|---|
| F1 | [正面](../../artifacts/age-human-m1/face-v15-6-lab/f1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-6-lab/f1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-6-lab/f1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-6-lab/f1-right.png) | [同材质](../../artifacts/age-human-m1/face-v15-6-lab/f1-matched.png) · [无发](../../artifacts/age-human-m1/face-v15-6-lab/f1-plain.png) · [微笑](../../artifacts/age-human-m1/face-v15-6-lab/f1-smile.png) · [闭眼](../../artifacts/age-human-m1/face-v15-6-lab/f1-blink.png) · [统计面片](../../artifacts/age-human-m1/face-v15-6-lab/f1-basis.png) | [面颊](../../artifacts/age-human-m1/face-v15-6-lab/f1-skin.png) · [发丝](../../artifacts/age-human-m1/face-v15-6-lab/f1-fiber.png) · [眼球](../../artifacts/age-human-m1/face-v15-6-lab/f1-eyes.png) · [微移](../../artifacts/age-human-m1/face-v15-6-lab/f1-jitter.png) | [Atom](../../artifacts/age-human-m1/face-v15-6-lab/actors/f1/color.at) · [头模](../../artifacts/age-human-m1/face-v15-6-lab/actors/f1/color/f1.glb) · [无发](../../artifacts/age-human-m1/face-v15-6-lab/actors/f1/skin/f1.glb) · [表情面片](../../artifacts/age-human-m1/face-v15-6-lab/basis/f1/f1.glb) |
| M1 | [正面](../../artifacts/age-human-m1/face-v15-6-lab/m1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-6-lab/m1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-6-lab/m1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-6-lab/m1-right.png) | [同材质](../../artifacts/age-human-m1/face-v15-6-lab/m1-matched.png) · [无发](../../artifacts/age-human-m1/face-v15-6-lab/m1-plain.png) · [微笑](../../artifacts/age-human-m1/face-v15-6-lab/m1-smile.png) · [闭眼](../../artifacts/age-human-m1/face-v15-6-lab/m1-blink.png) · [统计面片](../../artifacts/age-human-m1/face-v15-6-lab/m1-basis.png) | [面颊](../../artifacts/age-human-m1/face-v15-6-lab/m1-skin.png) · [发丝](../../artifacts/age-human-m1/face-v15-6-lab/m1-fiber.png) · [眼球](../../artifacts/age-human-m1/face-v15-6-lab/m1-eyes.png) · [微移](../../artifacts/age-human-m1/face-v15-6-lab/m1-jitter.png) | [Atom](../../artifacts/age-human-m1/face-v15-6-lab/actors/m1/color.at) · [头模](../../artifacts/age-human-m1/face-v15-6-lab/actors/m1/color/m1.glb) · [无发](../../artifacts/age-human-m1/face-v15-6-lab/actors/m1/skin/m1.glb) · [表情面片](../../artifacts/age-human-m1/face-v15-6-lab/basis/m1/m1.glb) |

## 1　身份与表情分别建模

沿用 [V15.5](age-human-m1-face-v15-5.md) 的 16 维中性身份基底。[动作学习](../../crates/autographics-prototype/tools/human_m1/face_v156_motion.py)使用 40 份配对的 AST-Face 中性与 AU12 微笑表面，先在额头刚性配准，再从嘴角、上下唇、两侧鼻翼的六个三维位移估计动作强度和 18 维残差。输入需要实测或绑定头提供驱动点。这里没有从单张照片识别表情。

[统计面片](../../crates/autographics-prototype/tools/human_m1/face_v156_shell.py)带独立 GLB 权重动画，实测中性、半程、峰值和回落两个角度。直接使用预测位移会使 F1、M1 分别有 126、122 个三角形反向。改用归一化体积平滑，在下巴渐退，按导出浮点精度求每个三角形相对原法线投影面积二次式在整个权重区间的最小值。两名角色都用 3.3 mm 平滑，最小比为 0.675、0.666。这个检查不覆盖远隔三角形间的自交。其他头模需要时逐步扩大滤波半径并衰减动作，8 人组中一人降低到 80% 强度。

[原预测](../../artifacts/age-human-m1/face-v15-6-lab/basis/report.json)与[平滑后复测](../../artifacts/age-human-m1/face-v15-6-lab/basis/filtered.json)按人等权，排除稳定区及距六个观测点 3 mm 以内的顶点。误差是同拓扑位移向量的欧氏距离，使用 AST 模型名义毫米。另在固定代码和权重后，用[历史 V10 两组共 14 人](../../artifacts/age-human-m1/face-v15-6-lab/basis/confirmation.json)复核。与本轮训练和 8 人组无重合。历史资料曾被研究使用，不能声称是全新盲测。

| 分组和区域 | 平均动作 | 仅调强度 | 六点条件预测 | 导出平滑后 |
|---|---:|---:|---:|---:|
| 留出 8 人 · 面部 | 3.870 | 4.213 | 2.706 | 2.796 |
| 面颊 | 3.796 | 4.412 | 2.694 | 2.653 |
| 口周 | 3.676 | 3.389 | 1.512 | 1.890 |
| 鼻翼 | 2.318 | 2.269 | 1.053 | 1.117 |
| 另测 14 人 · 面部 | 3.672 | 3.883 | 2.650 | 2.762 |
| 面颊 | 3.509 | 3.925 | 2.571 | 2.593 |
| 口周 | 4.198 | 3.750 | 1.451 | 1.734 |
| 鼻翼 | 2.647 | 2.514 | 1.127 | 1.240 |

14 人中，平滑后相对平均动作有 11 人整脸改善，3 人退步，14 人口周均改善。统计面片只有前脸，缺少眼球、牙齿和后脑。表中数值不能用作完整角色或同步实拍动画的误差。

## 2　把三维形变送到绑定头

[迁移器](../../crates/autographics-prototype/tools/human_m1/face_v156_rig.py)用三维薄板样条和 12 邻点表面法向残差构建间隔 3 mm 的体积场。对中性顶点和 13 个动作端点取同一映射的差，重算法线方向。在微笑端点额外叠加局部修正。保持原有拓扑、牙齿、眼球和绑定。局部版本保护唇中线、耳际和外轮廓。[参数](../../crates/autographics-prototype/tools/human_m1/face_v156_rig.at)保留两组范围，方便重跑失败对照。

| 角色 | 位移超过 0.01 mm 的顶点数 | 各轴最大绝对位移 mm | 最大合位移 mm | 微笑额外修正峰值 mm |
|---|---:|---|---:|---:|
| F1 | 18,927 | 1.259 / 1.018 / 1.263 | 1.636 | 0.690 |
| M1 | 18,652 | 1.056 / 0.686 / 1.510 | 1.693 | 0.652 |

[迁移残差](../../artifacts/age-human-m1/face-v15-6-lab/basis/transfer.json)沿用 V15.4 固定二维登记。[重点区域](../../artifacts/age-human-m1/face-v15-6-lab/basis/regions.json)按同一组射线比较绑定头与统计面片，口角用半径 3 至 9 mm 的环带，动作列比较峰值与中性的深度变化。这里的目标参与拟合，数据只反映迁移损失。下表均为 V15.5 → V15.6 的名义毫米。

| 区域 | F1 中性 | M1 中性 | F1 深度变化误差 | M1 深度变化误差 |
|---|---|---|---|---|
| 鼻翼 | 3.210 → 2.885 | 3.281 → 2.825 | 未测 | 未测 |
| 眼眶 | 1.770 → 1.721 | 2.267 → 2.228 | 未测 | 未测 |
| 下颌两侧 | 3.328 → 3.288 | 3.418 → 3.374 | 未测 | 未测 |
| 嘴角 | 1.022 → 0.918 | 0.855 → 0.812 | 2.669 → 2.372 | 2.613 → 2.609 |
| 下巴中央 | 4.275 → 4.262 | 7.796 → 7.780 | 0.262 → 0.221 | 0.715 → 0.631 |
| 下睑区 | 1.148 → 1.115 | 1.769 → 1.727 | 0.241 → 0.231 | 0.329 → 0.316 |

[48 份历史中性面扫回归](../../artifacts/age-human-m1/face-v15-6-lab/gate.json)包含 AST 两组和 HUTUBS 一组，每组 16 人。不同库按其原有单位单独比较，均值退步限 0.01，单人退步限 0.05。完整迁移虽有 49 项均值改善，也有 49 项触发至少一条上限，说明个体差异不可忽略。局部迁移 60 项均在限内，51 项均值改善、9 项微退。[灰模轮廓](../../artifacts/age-human-m1/face-v15-6-lab/contour.json)两人均轻微退步，按头高计 F1 1.035% → 1.042%，M1 0.760% → 0.774%。

## 3　用同一个人的扫描与照片复核

[独立实验代码](../../crates/autographics-prototype/tools/human_m1/face_v156_paired.py)沿用两名既有 HSRD 中性受试者的摄影机标定。两人和 F1、M1 的合成身份分开。两版求解均关闭 V15.5 里来自这两份扫描的局部起伏先验，保留历史登记和系数。五折空间分块分别求解，汇总每人 7,842 条留出射线。第 2 折还用异常值替换隐藏深度，验证解不变。照片只评第 2 折，材质、灯光与相机保持历史配置。采用独立静态求解器，未把测试身份回填到角色配方。

| [同人数据](../../artifacts/age-human-m1/face-v15-6-lab/paired/report.json) | 旧求解器 | 加 XYZ | 变化 |
|---|---:|---:|---:|
| [028](../../artifacts/age-human-m1/face-v15-6-lab/paired/028.png) 深度 MAE，mm | 0.576 | 0.509 | −11.6% |
| [081](../../artifacts/age-human-m1/face-v15-6-lab/paired/081.png) 深度 MAE，mm | 0.599 | 0.523 | −12.8% |
| 6 机位局部亮度相关性 ZNCC，越高越好 | 0.239 | 0.226 | 退步 |
| 6 机位亮度 MAE | 30.010 | 30.038 | 退步 |
| 虹膜投影误差，占原照脸宽 % | 1.115 | 1.069 | 改善 |
| 14 点平均投影误差，占原照脸宽 % | 1.178 | 1.191 | 退步 |

另保留 V15.2 画面基线，ZNCC 为 0.246。实拍照明没有做辐射标定。几何误差改善与照片误差改善要分别判断。本轮没有引入全新受试者，也没有同时具备实拍、表情和动态面扫的新序列。

## 4　眼睑、头发与肤色

[眼睑](../../crates/autographics-prototype/tools/human_m1/face_v156_lid.py)调整上睑覆盖、外侧渐窄、下睑支撑和外眼角闭合，并使睫毛跟随。[闭眼检查](../../artifacts/age-human-m1/face-v15-6-lab/contact/report.json)比较开启与关闭角膜响应后任一 RGB 通道差达到 2 的像素。F1 正面、35°、60° 从 0 / 5 / 9 降至 0 / 0 / 0，M1 保持全零。18 个姿态与 13 个独立端点未发现皮肤翻面、自交。另对 [F1](../../artifacts/age-human-m1/face-v15-6-lab/actors/f1/contacts.json) 和 [M1](../../artifacts/age-human-m1/face-v15-6-lab/actors/m1/contacts.json) 各查 59 个姿态，口腔交叠计数为零。眼球与皮肤内部仍相交，M1 皮肤与眼周附属结构的峰值相交对数从 426 增至 476。闭眼光学测试通过不能证明内部完全分离。

[发束](../../crates/autographics-prototype/tools/human_m1/face_v156_hair.py)调整曲线分缝、额角衔接和细发束收尖。[微移](../../artifacts/age-human-m1/face-v15-6-lab/stability/report.json)在 13 个相机位置、间隔 0.25 像素，检查原生与 2× 超采样图像残差的逐帧变化。分缝误差 F1 3.877 → 3.484、M1 5.864 → 4.821。发际线反向变化，F1 4.804 → 5.527、M1 2.824 → 3.378。F1 鬓角也从 7.333 增至 7.817。微移组皮肤和眼球固定，单独看发束。没有测毛发物理。

[肤色](../../crates/autographics-prototype/tools/human_m1/face_v156_skin.py)有三组实机对照。上轮面颊中一块反照率乘数已接近纯白。直接提亮使亮部饱和，面颊细节量差从 0.662 / 1.592 变成 0.845 / 1.932。减弱散射后仍有 0.822 / 1.920。[线性肤色配方](../../crates/autographics-prototype/tools/human_m1/face_v156_color.at)将宽范围提亮移到线性顶点颜色，贴图保留亮暗余量，叠加原有色素的中频变化。结果为 0.190 / 0.995。眼球和唇缝有保护范围，AO 和金属通道保持不变。三组检查网格位置、形变、动画与实机遮罩。此项未修改渲染器，也没有在截图上后期修图。

### 八格逐一复评

[测量明细](../../artifacts/age-human-m1/face-v15-6-lab/scores.json)按 **AI 参考 / V15.5 / V15.6 线性肤色版** 排列。沿用 V15.4 的 [F1](../../artifacts/age-human-m1/face-v15-4-lab/refs/f1.png) 和 [M1](../../artifacts/age-human-m1/face-v15-4-lab/refs/m1.png) 四格图。每格按瞳距统一采样，亮度范围 0 至 255，细节量是两级高斯差值的标准差。原图未标定，指标描述局部明暗，无法代表身份相似程度。

| 角色与机位 | 发顶亮度 | 眼周亮度 | 面颊亮度 | 面颊细节量 |
|---|---|---|---|---|
| F1 正面 | 30.99 / 46.17 / 41.82 | 88.08 / 101.17 / 100.01 | 157.88 / 156.88 / 161.59 | 1.81 / 1.27 / 1.74 |
| F1 斜面 36° | 28.56 / 40.09 / 36.30 | 93.88 / 98.29 / 97.74 | 154.48 / 140.30 / 144.86 | 2.11 / 1.22 / 1.66 |
| F1 左光 | 30.02 / 33.82 / 29.00 | 78.41 / 85.67 / 84.65 | 138.30 / 131.96 / 136.43 | 1.83 / 1.19 / 1.68 |
| F1 右光 | 30.54 / 33.73 / 29.00 | 82.26 / 85.90 / 84.90 | 146.50 / 132.64 / 137.16 | 1.78 / 1.20 / 1.70 |
| M1 正面 | 17.19 / 43.44 / 39.55 | 92.49 / 93.23 / 94.03 | 151.54 / 143.51 / 149.56 | 2.36 / 1.18 / 1.79 |
| M1 斜面 31° | 31.07 / 38.27 / 36.21 | 95.72 / 89.80 / 90.63 | 143.86 / 128.85 / 134.82 | 3.47 / 1.18 / 1.76 |
| M1 左光 | 16.27 / 30.90 / 26.62 | 79.83 / 78.51 / 79.21 | 122.15 / 118.72 / 124.25 | 2.30 / 1.05 / 1.65 |
| M1 右光 | 24.93 / 30.57 / 26.21 | 91.26 / 78.70 / 79.39 | 144.80 / 119.18 / 124.74 | 2.70 / 1.04 / 1.65 |

四格平均绝对差中，发顶亮度 F1 8.43 → 5.29，M1 13.43 → 9.78。眼周亮度 F1 7.10 → 6.17，M1 5.13 → 4.78。面颊亮度 F1 8.84 → 6.13，M1 13.02 → 8.29。仍要注意 F1 正面面颊偏亮、M1 右光面颊偏暗、F1 眼周细节差 2.27 → 2.46，以及正面眼部高光位置误差 4.01 → 4.12。图中下颌转折、露白、发根和嘴角仍可见造型痕迹。

## 5　实机、体积与复现

[实机记录](../../artifacts/age-human-m1/face-v15-6-lab/review.json)共 1,102 帧次，含历史对照和重复画面，不重复累计验证重放。冻结的 AGE 离屏渲染器使用 RTX 4060 Ti 与 Vulkan。主组为两人各 15 个版本、每版本 24 帧，共 720 帧，1024²、四种灯光、2× 超采样。另有微移 312、眼部探针 36、统计面片 16、实拍对照 18。实拍组为 1152²。保留同图集换脸、换发及新材质前后对照。未测试游戏帧率。

[Atom 重放器](../../crates/autographics-prototype/tools/human_m1/face_v156_export.py)使用 JSON 兼容的 Atom 子集。identity.at 重放原肤色的无发与带发头，color.at 重放新肤色的两种头模，两人共 8 个 GLB 对照文件逐字节一致。color.at 分别只有 1,516 和 1,518 字节，但须同时具备 V15.5 无发 GLB、身份登记、7,182,572 字节身份库、7,002,452 字节动作库及工具与材质配方。完整造型 GLB 从 F1 105,101,632 增到 106,193,784 字节，M1 从 100,913,700 增到 101,978,676 字节。此轮未压缩发行包，不能按单份配方大小计算游戏体积。

原始研究来源沿用 [V15.5](age-human-m1-face-v15-5.md) 的本地资料和归属。Yaopu Zhao 等 [AST-Face](https://doi.org/10.17605/OSF.IO/XK4F6) 公开层使用无纹理标准化网格。当前记录没有明确的再发行授权。Digital Reality Lab [HSRD-100](https://huggingface.co/datasets/digitalrealitylab/HSRD-100) 的扫描用于局部曲面和同人评测，保留 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 归属与加工说明。HUTUBS 使用 V14 的既有扫描回归记录。数据、拟合权重、研究资产与实拍对照保留在本地，未加入游戏包。

从仓库根目录执行。依赖本机 V6、V9、V10、V12 至 V15.5 研究缓存、原始配对数据、冻结渲染器、科学计算环境和匹配的 GPU 驱动。首次建档时保留历史依赖，将下面 V15.6 实验的 `--replay` 换成 `--write`，其余实验命令加 `--write`，预览、单独导出和测试保持原命令。已有证据按字节复核。确认组锁定预测器代码与基底摘要，历史记录不随新算法改写。

```powershell
$t = 'crates/autographics-prototype/tools/human_m1'
$b = 'artifacts/age-human-m1/face-v15-6-lab'
python -B "$t/face_v156_motion.py"
python -B "$t/face_v156.py" --replay
python -B "$t/face_v156_gate.py"
if ($LASTEXITCODE -ne 0) { throw 'Scan regression' }
python -B "$t/face_v156_shell.py" --replay
python -B "$t/face_v156_confirmation.py"
python -B "$t/face_v156_transfer.py"
python -B "$t/face_v156_regions.py"
python -B "$t/face_v156_contour.py"
python -B "$t/face_v156_lid_review.py" --replay
python -B "$t/face_v11.py" --step audit --out "$b"
python -B "$t/face_v156_stability.py" --replay
python -B "$t/face_v156_skin.py" --replay
python -B "$t/face_v156_skin.py" --portrait --replay
python -B "$t/face_v156_skin.py" --color --replay
python -B "$t/face_v156_export.py"
python -B "$t/face_v156_metrics.py"
python -B "$t/face_v156_paired.py" --replay
python -B "$t/face_v156_review.py"
python -B "$t/face_v156_preview.py"
python -B "$t/face_v156_export.py" --recipe "$b/actors/f1/color.at" --out "$b/verification"
Push-Location -LiteralPath $t
try {
    $tests = (Get-ChildItem -File -Filter 'test_*.py').BaseName
    python -B -m unittest @tests jaw_test
} finally {
    Pop-Location
}
```

392 项测试通过。复评页用 Playwright Chromium 测试了两个角色、各对照标签、原图解码及 350、780、950、1432 像素视口。逐项解码 230 组角色画面，检查同人复测页六个机位及联动放大，均通过。

**下一步 V15.7**　优先处理 M1 笑时嘴角、两人下颌中央和下睑。以固定机位分解形体、反照率和灯光误差，加入发际线微移限制。需要未参加过调参且取得使用许可的新身份同步面扫和实拍，分别覆盖中性、微笑及闭眼。
