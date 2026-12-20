# AGE Human M1 · 面部 V15.3 头发、轮廓和眼睑接触

2026-12-17 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [V15.2 材质实验](age-human-m1-face-v15-2.md)

**结论。** 两名角色与各自三视角灰模的轮廓差距均缩小，F1 正面下颌和 M1 匹配斜面改善最明显。两人正面闭眼未再测到眼球光学差异，F1 斜面仍有残留。头发前缘和耳际的微移抖动下降，两人鬓角与 F1 分缝退步。最终候选含睫毛根部随动，等待人工复评。不改默认预设。

## 本机复评入口

[交互式对照页](../../artifacts/age-human-m1/face-v15-3-lab/index.html) · [发丝微移逐帧检查](../../artifacts/age-human-m1/face-v15-3-lab/stability/index.html) · [测量归档](../../artifacts/age-human-m1/face-v15-3-lab/review.json)

| 角色 | 与参考和 V15.2 逐项对比 | 睫毛修正后的模型 |
|---|---|---|
| F1 | [正面](../../artifacts/age-human-m1/face-v15-3-lab/f1-front.png) · [斜面 36°](../../artifacts/age-human-m1/face-v15-3-lab/f1-match.png) · [侧面轮廓](../../artifacts/age-human-m1/face-v15-3-lab/f1-profile.png) · [同脸换发](../../artifacts/age-human-m1/face-v15-3-lab/f1-groom.png) · [闭眼](../../artifacts/age-human-m1/face-v15-3-lab/f1-lids.png) | [完整造型](../../artifacts/age-human-m1/face-v15-3-lab/final/f1/styled/f1.glb) · [无发](../../artifacts/age-human-m1/face-v15-3-lab/final/f1/bare/f1.glb) |
| M1 | [正面](../../artifacts/age-human-m1/face-v15-3-lab/m1-front.png) · [斜面 31°](../../artifacts/age-human-m1/face-v15-3-lab/m1-match.png) · [侧面轮廓](../../artifacts/age-human-m1/face-v15-3-lab/m1-profile.png) · [同脸换发](../../artifacts/age-human-m1/face-v15-3-lab/m1-groom.png) · [闭眼](../../artifacts/age-human-m1/face-v15-3-lab/m1-lids.png) | [完整造型](../../artifacts/age-human-m1/face-v15-3-lab/final/m1/styled/m1.glb) · [无发](../../artifacts/age-human-m1/face-v15-3-lab/final/m1/bare/m1.glb) |

表中 PNG 为复评页截屏。点击各栏原图可打开无后期调色的 AGE 帧。当前两人仍为中国成年形象的合成角色。使用已有 AI 灰模，未生成新的选角图。灰模无头发且眼睛睁开，仅用于形体参考。造型、头发与闭眼的评判依据分开。

## 固定对照

[构建入口](../../crates/autographics-prototype/tools/human_m1/face_v153.py)使用 V15.2 的 AGE 程序、皮肤、眼球、发丝图集和工作室。GPU 为 RTX 4060 Ti，Vulkan，1024²、2× SSAA。每套模型 18 张棚灯，加上左、右、掠射三向光各两张。相同相机下没有重新估计角度或缩放模型。

| 路径 | 含义 |
|---|---|
| `actors/<角色>/old` 与 `prior` | V15.2 无发与完整造型。与历史共同的 56 帧及遮罩逐字节核对。 |
| `shape` 与 `bare` | 仅改头部轮廓，然后加入闭眼和眼位跟随。中性几何相同。 |
| `control` 与 `styled` | 在同一新脸上逐点沿用旧发和换成新发，验证头部全部顶点属性、材质、三角形与 13 个表情目标的前缀。 |
| `final/<角色>/bare`、`control`、`styled` | [睫毛跟随集成](../../crates/autographics-prototype/tools/human_m1/face_v153_finish.py)。只改 blink 的睫毛位置增量，非闭眼帧及遮罩与初版一致。 |

共 852 条分组渲染记录，包括初版 288、睫毛修正版 144、眼睑光学与跟随 72 + 36、发丝微移 312。包含不同组重复的对照画面，未计调试试拍。复拍核对通过。CPU 轮廓和深度投影独立核对 AGE 主体遮罩，最低 IoU 为 0.999970。该值验证投影一致性，不能用作角色相似度。

## 轮廓与参考差距

[形变场](../../crates/autographics-prototype/tools/human_m1/face_v153_shape.py)在 V15.2 无发底座上用 12 个有界参数分别调节颞部、颧颊、下颌、眉弓、鼻梁、口部和下巴。保护眼球及唇缝附近的相对位置，法线随各个形变目标重定向。最大顶点位移 F1 为 2.923 mm，M1 为 2.447 mm。初版更大幅度拟合对灰模的斜面更接近，但 AST 的面颊和下巴误差明显扩大，因此收紧了幅度。

[测量脚本](../../crates/autographics-prototype/tools/human_m1/face_v153_measure.py)复用 V11 的头高和投影基准，保留 V12 起固定的轮廓窗口。沿三角形边与水平行求交，测水平边界的平均绝对差，占头高的百分比。正面测双侧下颌，斜面测远侧眶、颊、下颌，侧面测眉弓、鼻、唇和下巴。每个参考机位均用于拟合，不能称为独立身份验证。

| 角色 | 正面 | 匹配斜面 | 侧面 | 三个机位等权平均 |
|---|---:|---:|---:|---:|
| F1 | 1.085 → 0.460 | 1.402 → 0.953 | 2.207 → 1.697 | 1.565 → 1.037 |
| M1 | 0.893 → 0.891 | 0.805 → 0.449 | 1.178 → 0.934 | 0.959 → 0.758 |

- F1 侧面鼻部 3.351 → 2.662，仍是最大局部缺口。眉弓 2.740 → 1.983。斜面颊部 2.119 → 1.541。
- M1 正面基本持平。侧面口唇 1.883 → 1.299，下巴 1.808 → 1.190，鼻部反而从 0.663 增至 0.740。斜面眶部 1.313 → 0.534。
- 另在 AGE 内按左右 45° 渲染。现有 31°、36° 的灰模不适合作为这两个方向的 45° 真值。合成网格左右近似对称，不能据此证明像真人。

## 发型与稳定性

[发型生成器](../../crates/autographics-prototype/tools/human_m1/face_v153_hair.py)使用[确定性种子和样条参数](../../crates/autographics-prototype/tools/human_m1/face_v153_hair.at)，改造额角、分缝、耳上层次和自由发绺。仍为骨骼绑定发片，局部可见束状边缘和鬓角线条。F1 完整 GLB 100,771,188 → 96,694,296 字节，M1 97,703,188 → 92,944,968 字节。此处统计烘焙模型，未重新生成压缩游戏包。

[发丝微移报告](../../artifacts/age-human-m1/face-v15-3-lab/stability/report.json)使用 13 个位置，相邻间隔 0.25 像素，正面与侧面各复拍原生和超采样帧。下表为相邻帧采样误差变化的亮度均方根，越小越稳。每格依次为 V15.2、新脸旧发、V15.3。

| 角色 | 前缘 | 分缝 | 鬓角 | 耳际 |
|---|---:|---:|---:|---:|
| F1 | 8.204 / 8.209 / 5.512 | 2.204 / 2.204 / 3.871 | 10.700 / 10.817 / 12.346 | 4.645 / 4.645 / 4.356 |
| M1 | 3.972 / 3.974 / 3.092 | 5.974 / 5.974 / 5.842 | 7.970 / 7.971 / 8.368 | 6.914 / 6.914 / 5.016 |

F1 前缘局部细节标准差 7.964 → 6.284，分缝 2.171 → 3.465。M1 前缘为 3.697 → 4.065。抖动降低可能伴随细节减少。该试验衡量静态发型的采样稳定性，没有验证毛发动力学。

## 眼睑与睫毛

[眼睑记录](../../artifacts/age-human-m1/face-v15-3-lab/contact/report.json)通过相同几何下切换角膜 V2 响应，统计 RGB 最大通道差至少 2 级的像素。它是眼球可见性的代理，不足以证明组织密合。通过 18 个动作时刻的局部三角形测量另查接触与翻面。

| 角色 | 正面闭眼 | 35° 闭眼 | 60° 闭眼 | 闭眼睑缘纵深 RMS，mm | 皮肤与附件相交峰值，旧版 / 初版 / 随动版 |
|---|---:|---:|---:|---:|---:|
| F1 | 38 → 0 | 9 → 4 | 10 → 6 | 0.01022 → 0.00649 | 440 / 857 / 367 |
| M1 | 17 → 0 | 17 → 0 | 4 → 0 | 0.02009 → 0.00638 | 497 / 972 / 442 |

[根部随动](../../crates/autographics-prototype/tools/human_m1/face_v153_lid_guard.py)让每束睫毛跟随附近 5 个表面点的距离加权位移，保留整束形状。在初版结果之后追加，属于开发修正。全闭时上睫毛与皮肤交叉 F1 493 → 3，M1 470 → 0。仍有泪膜与皮肤、眼球内部交叉。上睫毛根至最近皮肤三角形的平均无符号距离 F1 为 0.146 / 0.358 / 0.216 mm，M1 为 0.146 / 0.702 / 0.270 mm。最终值仍大于旧版，不能声称完全贴合。F1 将闭时差异像素 606 / 408 / 441。详见[跟随复测](../../artifacts/age-human-m1/face-v15-3-lab/contact-guard/report.json)与[根部距离](../../artifacts/age-human-m1/face-v15-3-lab/contact-guard/root-distance.json)。

## 既有真人头模回归

[分组数据](../../artifacts/age-human-m1/face-v15-3-lab/panels.json)沿用先前的 48 份资料，候选在观察结果后收紧了范围。均为已见样本，不能据此证明在人群中的泛化。对齐鼻尖后测量同高度的三维支撑或面颊窗口。保留各库量纲差异，分开报告。

- HUTUBS 16 人，双侧 45° 平均偏差 F1 7.388 → 7.600，M1 7.610 → 7.411 mm。颊部 F1 9.308 → 8.970，M1 9.622 → 7.999 mm。侧面 F1 3.673 → 4.241，M1 3.670 → 3.164 mm。
- 两组 AST 各 16 人，双侧 45° 偏差分别为 F1 4.723 → 4.858、3.016 → 3.332，M1 4.277 → 4.662、2.706 → 3.087 名义毫米。M1 颏部退步也较明显。角色外形与专属灰模更接近，不意味着更接近任意其他人物。

**后续。** 优先复核 F1 的鼻梁与侧面闭合、两人的发缝和鬓角闪烁、睫毛离肤，再用未参与开发的同人多角度与动态资料验证。保留既有跨库退步记录。

## 复现条件与命令

从仓库根目录运行。需要本地 V9 灰模、V11 至 V15.2 的基准机位和研究缓存、扫描资料、V15.2 冻结的 AGE 可执行文件和对应的 Python 环境。模型和实机截图位于本机 artifacts 目录，未随源码提交。逐字节复拍使用同一硬件和驱动。复评页的 PNG 预览由浏览器另行截取。

下列命令用于复拍并核对已有归档。新建实验档案时，在独立副本中将各步的 `--replay` 改为 `--write`，其余 `face_v153*.py` 命令也追加 `--write`，保留 `--distances`。不要覆盖原始对照。

```powershell
$t = 'crates/autographics-prototype/tools/human_m1'
python -B "$t/face_v153.py" --replay
python -B "$t/face_v153_measure.py"
python -B "$t/face_v153_panels.py"
python -B "$t/face_v153_lid_review.py" --replay
python -B "$t/face_v153_lid_guard.py" --replay
python -B "$t/face_v153_lid_guard.py" --distances
python -B "$t/face_v153_finish.py" --replay
python -B "$t/face_v153_stability.py" --replay
python -B "$t/face_v153_review.py"
Push-Location -LiteralPath $t
try {
    $tests = (Get-ChildItem -File -Filter 'test_*.py').BaseName
    python -B -m unittest @tests jaw_test
} finally {
    Pop-Location
}
```

本轮 341 项 Python 测试通过。实机验证使用 AGE 离屏渲染，未测试游戏内实时帧率。
