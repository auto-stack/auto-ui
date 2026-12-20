# AGE Human M1 · V15.7 下颌、嘴角、视线与光照还原

2026-12-20 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [V15.6](age-human-m1-face-v15-6.md)

**结论**　个人拟合版把下巴中央深度残差降低约六成，微笑时嘴角的三维运动误差降低约三成。相同形体换灯也能明显改变观感。历史同人实拍的六个留出机位均有改善。个人版仍有 41 项跨人回归超限，旧灰模侧面轮廓也有退步。轮廓保护版满足原限值，但保留原下巴。两版都用于本地研究，尚待人工复评。未替换 AGE 或游戏的默认资产。

## 复评入口

[四栏实机对照](../../artifacts/age-human-m1/face-v15-7-lab/index.html) · [同步表情回放](../../artifacts/age-human-m1/face-v15-7-lab/motion/index.html) · [同人实拍六机位](../../artifacts/age-human-m1/face-v15-7-lab/paired/index.html)

F1、M1 分别为中国成年女性和男性合成角色。第一组依次显示 AI 参考、V15.6、V15.7 原灯、V15.7 拟合光照。推荐先看无发正侧面，再拖动时间轴检查嘴角，最后在同一机位看光照变化。原图沿用 V15.4 的 [F1](../../artifacts/age-human-m1/face-v15-4-lab/refs/f1.png) 和 [M1](../../artifacts/age-human-m1/face-v15-4-lab/refs/m1.png)，未重新生成参考或修饰截图。

| 角色 | 写实参考与实机 | 几何和材质 | 表情和眼部 | 本地资产 |
|---|---|---|---|---|
| F1 | [正面](../../artifacts/age-human-m1/face-v15-7-lab/f1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-7-lab/f1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-7-lab/f1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-7-lab/f1-right.png) | [同材质](../../artifacts/age-human-m1/face-v15-7-lab/f1-same.png) · [无发](../../artifacts/age-human-m1/face-v15-7-lab/f1-naked.png) · [下颌](../../artifacts/age-human-m1/face-v15-7-lab/f1-jaw.png) · [保护版](../../artifacts/age-human-m1/face-v15-7-lab/f1-guard.png) | [眼神](../../artifacts/age-human-m1/face-v15-7-lab/f1-eyes.png) · [闭眼](../../artifacts/age-human-m1/face-v15-7-lab/f1-blink.png) · [侧视](../../artifacts/age-human-m1/face-v15-7-lab/f1-gaze.png) · [微笑](../../artifacts/age-human-m1/face-v15-7-lab/f1-smile.png) · [嘴角](../../artifacts/age-human-m1/face-v15-7-lab/f1-mouth.png) | [个人配方](../../artifacts/age-human-m1/face-v15-7-lab/actors/f1/dense.at) · [保护配方](../../artifacts/age-human-m1/face-v15-7-lab/actors/f1/guard.at) · [灯光](../../artifacts/age-human-m1/face-v15-7-lab/illumination/f1/lights.at) · [头模](../../artifacts/age-human-m1/face-v15-7-lab/actors/f1/hero/f1.glb) · [无发](../../artifacts/age-human-m1/face-v15-7-lab/actors/f1/dense/f1.glb) |
| M1 | [正面](../../artifacts/age-human-m1/face-v15-7-lab/m1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-7-lab/m1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-7-lab/m1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-7-lab/m1-right.png) | [同材质](../../artifacts/age-human-m1/face-v15-7-lab/m1-same.png) · [无发](../../artifacts/age-human-m1/face-v15-7-lab/m1-naked.png) · [下颌](../../artifacts/age-human-m1/face-v15-7-lab/m1-jaw.png) · [保护版](../../artifacts/age-human-m1/face-v15-7-lab/m1-guard.png) | [眼神](../../artifacts/age-human-m1/face-v15-7-lab/m1-eyes.png) · [闭眼](../../artifacts/age-human-m1/face-v15-7-lab/m1-blink.png) · [侧视](../../artifacts/age-human-m1/face-v15-7-lab/m1-gaze.png) · [微笑](../../artifacts/age-human-m1/face-v15-7-lab/m1-smile.png) · [嘴角](../../artifacts/age-human-m1/face-v15-7-lab/m1-mouth.png) | [个人配方](../../artifacts/age-human-m1/face-v15-7-lab/actors/m1/dense.at) · [保护配方](../../artifacts/age-human-m1/face-v15-7-lab/actors/m1/guard.at) · [灯光](../../artifacts/age-human-m1/face-v15-7-lab/illumination/m1/lights.at) · [头模](../../artifacts/age-human-m1/face-v15-7-lab/actors/m1/hero/m1.glb) · [无发](../../artifacts/age-human-m1/face-v15-7-lab/actors/m1/dense/m1.glb) |

## 1　下颌与嘴角的迁移损失

[下颌映射](../../crates/autographics-prototype/tools/human_m1/face_v157_jaw.py)使用 V15.6 统计面片和 V15.4 固定登记。先剔除面片开边命中后表面的射线，再按局部一致性平滑深度差。只在下半脸延伸到皮下，三维映射同时控制前后、收宽与抬升。把同一映射施加于中性位置和 13 个动作端点，再计算相对位移与法线。F1、M1 最大合位移为 4.767、5.997 mm。保留原眼眶、牙齿、头发和皮肤纹理。

[原始测量](../../artifacts/age-human-m1/face-v15-7-lab/regions.json)按 V15.6 的固定射线计算。表中每格为 V15.6 → V15.7 个人稠密版。单位是模型名义毫米。目标面片参与了求解，这里只反映迁移精度。

| 检查项 | F1 | M1 |
|---|---:|---:|
| 中性下巴中央，464 条射线 | 4.262 → 1.614 | 7.780 → 2.682 |
| 中性下颌两侧 | 3.288 → 2.040 | 3.374 → 2.477 |
| 微笑峰值下巴中央 | 4.289 → 1.591 | 8.389 → 3.239 |
| 中性嘴角，445 条射线 | 0.918 → 0.817 | 0.812 → 0.779 |
| 微笑峰值嘴角 | 2.192 → 1.865 | 2.486 → 1.718 |
| 嘴角从中性到微笑的深度变化 | 2.372 → 1.787 | 2.609 → 1.619 |
| 嘴角同一批顶点的三维位移误差 | 1.658 → 1.125 | 1.602 → 1.093 |

**为何保留两种动作算法**　[稀疏版](../../crates/autographics-prototype/tools/human_m1/face_v157_smile.py)将嘴角深度变化误差压到 1.762 / 1.198，但三维运动误差反而升到 2.001 / 1.879。固定射线会从嘴唇切换到牙齿或口腔，也测不到切向滑动。[最终稠密版](../../crates/autographics-prototype/tools/human_m1/face_v157_smile_dense.py)对局部表面建立对应，以 78% 平滑三维位移和 22% 锚点引导融合，再校正可见深度。用中性模板上口角 3 至 9 mm 环带的固定可见顶点，按三角形面积加权检查。[F1](../../artifacts/age-human-m1/face-v15-7-lab/actors/f1/vectors.json) 1,194 个顶点，[M1](../../artifacts/age-human-m1/face-v15-7-lab/actors/m1/vectors.json) 1,201 个顶点。角度与目标均来自现有模型，尚缺同步真人动态实拍。

最终模型只替换稀疏版的微笑位置和法线目标。核对反照率、材质、其他形变和中性实机帧。受影响三角形在整个微笑权重区间的最小相对投影面积比为 0.429 / 0.545。个人版与保护版各做 59 个姿态的[口腔检查 F1](../../artifacts/age-human-m1/face-v15-7-lab/actors/f1/hero/contacts.json)及[口腔检查 M1](../../artifacts/age-human-m1/face-v15-7-lab/actors/m1/hero/contacts.json)，无已测口腔交叠、退化和翻面。牙齿过齐，露齿与唇缘转折仍显生硬。

### 为什么不能直接把个人拟合设为默认

[跨人检查](../../artifacts/age-human-m1/face-v15-7-lab/regression.json)使用历史两组 AST 和一组 HUTUBS，各 16 人，按库与角色分别比较 10 项。沿用均值增量 0.01 与逐人增量 0.05 的上限，AST 以名义毫米计，HUTUBS 以毫米计。不同来源分开计算。

| 方案 | 超限项 | 观察 |
|---|---:|---|
| 个人拟合 | 41 / 60 | 27 项均值改善，27 项均值退步。均值改善也可能触发个体上限 |
| 只固定下巴 | 2 / 60 | 两人在 HUTUBS 的侧面轮廓仍超限 |
| 轮廓保护 | 0 / 60 | 限制静态改动在嘴角旁。原扫描项目在容差精度内不变，微笑三维误差仍降至 1.121 / 1.088 |

[旧灰模三视角](../../artifacts/age-human-m1/face-v15-7-lab/contour.json)平均轮廓差占头高比例，F1 1.042% → 1.106%，M1 0.774% → 0.934%。侧面分别为 1.716% → 1.869%、0.982% → 1.464%。下巴前移更贴近统计面片，同时偏离旧灰模。轮廓保护版下巴中央仍为 4.262 / 7.780。个人拟合、跨人稳定性和旧造型延续是三个需要分别验收的目标。

## 2　双眼聚焦与角膜

[眼部实现](../../crates/autographics-prototype/tools/human_m1/face_v157_eye.py)让左右眼围绕各自中心朝同一目标旋转，收敛说话与微笑引起的漂移，保留主动侧视。以正面相机深度为目标，另有 F1 3.69°、M1 3.83° 的美术视轴补偿。虹膜、眼白、角膜高光与注视方向分开调整。没有实测生理视轴。

[眼部复核](../../artifacts/age-human-m1/face-v15-7-lab/eye/report.json)在 59 个时刻测得最大双眼分离量从 1.150 → 1.069 mm、1.188 → 1.104 mm。18 个姿态与 13 个独立端点未发现皮肤自交或翻面。闭眼正面、35°、60° 切换角膜响应，任一通道差至少 2 的像素均为零。内部皮肤与眼球相交峰值 F1 1,450 → 1,448，M1 1,508 → 1,510。该光学检查只说明已测角度下没有可见角膜亮点。眼睑拓扑本轮沿用旧版。

## 3　AI 写实参考与实机逐格对照

[四灯光源拟合](../../crates/autographics-prototype/tools/human_m1/face_v157_lights.py)以旧版带发 GLB 采集基础环境和四个方向的单位响应。每张正面图在相对瞳距坐标取 28 块面部亮度，做近似逆响应、稳健加权和非负强度拟合。原相机和曝光保持一致，斜面复用棚灯正面解，未参与求解。AI 光照没有实测标定。以下[实测数值](../../artifacts/age-human-m1/face-v15-7-lab/scores.json)为 **参考 / V15.6 / V15.7 原灯 / V15.7 拟合光照**，亮度范围 0 至 255。

| 角色和机位 | 面颊亮度 | 眼周亮度 | 发顶亮度 |
|---|---|---|---|
| F1 正面 | 157.9 / 161.6 / 161.6 / 155.9 | 88.1 / 100.0 / 99.0 / 97.4 | 31.0 / 41.8 / 41.8 / 34.9 |
| F1 斜面 36° | 154.5 / 144.9 / 144.9 / 150.7 | 93.9 / 97.7 / 97.0 / 98.4 | 28.6 / 36.3 / 36.3 / 31.6 |
| F1 左光 | 138.3 / 136.4 / 136.4 / 138.1 | 78.4 / 84.7 / 83.8 / 85.8 | 30.0 / 29.0 / 29.0 / 28.8 |
| F1 右光 | 146.5 / 137.2 / 137.2 / 142.4 | 82.3 / 84.9 / 84.0 / 89.2 | 30.5 / 29.0 / 29.0 / 30.3 |
| M1 正面 | 151.5 / 149.6 / 149.6 / 154.0 | 92.5 / 94.0 / 93.5 / 98.3 | 17.2 / 39.5 / 39.5 / 41.4 |
| M1 斜面 31° | 143.9 / 134.8 / 134.8 / 155.4 | 95.7 / 90.6 / 90.2 / 97.3 | 31.1 / 36.2 / 36.2 / 41.7 |
| M1 左光 | 122.1 / 124.3 / 124.3 / 133.0 | 79.8 / 79.2 / 78.7 / 85.5 | 16.3 / 26.6 / 26.6 / 31.0 |
| M1 右光 | 144.8 / 124.7 / 124.7 / 141.4 | 91.3 / 79.4 / 78.9 / 91.4 | 24.9 / 26.2 / 26.2 / 30.8 |

- F1 四格面颊亮度平均绝对差从 6.133 降至 2.509。眼周原灯从 6.168 降至 5.307，换灯反而升至 7.029。发顶从 5.286 降至 2.116。
- M1 面颊从 8.293 降至 7.066，右光改善，斜面与左光退步。眼周原灯从 4.778 升至 4.978，拟合后降至 3.315。发顶从 9.778 升至 13.887。发片感依然明显。
- 正面眼部高光位置误差按同一瞳距尺度计算，F1 4.115 → 4.386 → 0.328，M1 4.019 → 3.739 → 1.007。数值依次对应旧版、新版原灯与新版新灯。不能将换灯收益全部归给眼球模型。

## 4　同人实拍与独立机位

[光照求解器](../../crates/autographics-prototype/tools/human_m1/face_v157_paired.py)固定两位 HSRD 受试者在 V15.6 的中性几何、光学、材质和机位。与 F1、M1 分开验证。分别用 [028](../../artifacts/age-human-m1/face-v15-7-lab/paired/028.png) 的 A05、AB02 和 [081](../../artifacts/age-human-m1/face-v15-7-lab/paired/081.png) 的 A05、B05 拟合七个方向的等效光源，再在 028 的 A02、A03、A11、FA02 和 081 的 A03、B07 验证。每人两台标定机位和六个面区等权，评估机位照片不进入求解。历史人物在以往研究中出现过。这里不主张新身份盲测、真实灯具识别或绝对照度测量。

| [六机位均值](../../artifacts/age-human-m1/face-v15-7-lab/paired/report.json) | V15.6 原灯 | 仅曝光 | 多方向光源 |
|---|---:|---:|---:|
| 局部亮度平均绝对差 | 30.038 | 27.853 | 16.182 |
| 亮度偏差 | −16.704 | −12.633 | −0.788 |
| 明暗相关性 ZNCC，越高越好 | 0.226 | 0.226 | 0.476 |
| 14 点误差占原照脸宽 | 1.191% | 1.173% | 1.111% |
| 虹膜误差占原照脸宽 | 1.069% | 1.078% | 1.320% |

六个机位的亮度绝对差与明暗相关性都改善。下巴亮度误差 29.54 → 7.78，口唇 30.13 → 13.58，眼周 38.04 → 32.51。额头相关性 0.590 → 0.452。虹膜检测偏差增加说明定位仍受反光影响。没有用检测结果改动眼球几何。

## 5　验证与资产成本

[审核清单](../../artifacts/age-human-m1/face-v15-7-lab/review.json)含原灯 432、重布光 88、稠密和保护版 60、角色光照探针 10、眼部 36、同人训练 36、同人评估 18，共 680 帧次。另有[同步回放](../../artifacts/age-human-m1/face-v15-7-lab/motion/report.json) 120 帧次。共计 800 帧次，含历史基线与重复姿态，重放校验不再累计。采用冻结的 AGE、RTX 4060 Ti、Vulkan、2× SSAA。角色为 1024²，实拍组为 1152²。表情页用 AGE 直接渲染的 15 个非等距时刻，按三倍时间间隔慢放，未测游戏帧率。

[导出器](../../crates/autographics-prototype/tools/human_m1/face_v157_delivery.py)的 dense.at 和 guard.at 为 Atom 的 JSON 兼容子集。个人配方 F1 927 字节、M1 925 字节，另需共用 V15.6 无发、带发头模、统计面片和工具代码。带发 GLB 为 106,193,600 和 101,978,632 字节。两位各三份导出结果经配方重建逐字节一致。单独验证了 F1 的命令行导出。配方体积不能作为发行包体积。

数据来源与限制沿用 [V15.6](age-human-m1-face-v15-6.md)。Yaopu Zhao 等 [AST-Face](https://doi.org/10.17605/OSF.IO/XK4F6) 的标准化匿名曲面用于身份和动作，当前记录没有明确的再发行授权。Digital Reality Lab [HSRD-100](https://huggingface.co/datasets/digitalrealitylab/HSRD-100) 用于同人姿态登记和重新布光，保留 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 归属及处理记录。HUTUBS 沿用 V14 的跨人验证资料。研究数据、配方、生成权重和头模保留在本机，不随游戏发行。

### 重放命令

从仓库根目录执行。依赖既有 V6 至 V15.6 缓存、配对研究数据、冻结的 AGE、对应 GPU 和 Python 科学计算环境。首次建档时将以下 V15.7 实验命令的 `--replay` 换成 `--write`，未指定动作的实验脚本加 `--write`。预览、单独导出和测试保持原命令。原有文件按字节校验。

```powershell
$t = 'crates/autographics-prototype/tools/human_m1'
$b = 'artifacts/age-human-m1/face-v15-7-lab'
python -B "$t/face_v157_lights.py" --replay
python -B "$t/face_v157.py" --replay
python -B "$t/face_v11.py" --step audit --out "$b"
python -B "$t/face_v157_delivery.py" --replay
python -B "$t/face_v157_gate.py"
if ($LASTEXITCODE -ne 0) { throw 'Protected head regression' }
python -B "$t/face_v157_regions.py"
python -B "$t/face_v157_contour.py"
python -B "$t/face_v157_metrics.py"
python -B "$t/face_v157_eye_review.py" --replay
python -B "$t/face_v157_paired.py" --replay
python -B "$t/face_v157_paired_preview.py"
python -B "$t/face_v157_motion.py" --replay
python -B "$t/face_v157_review.py"
python -B "$t/face_v157_preview.py"
python -B "$t/face_v157_delivery.py" --recipe "$b/actors/f1/dense.at" --out "$b/verification"
Push-Location -LiteralPath $t
try {
    $tests = (Get-ChildItem -File -Filter 'test_*.py').BaseName
    python -B -m unittest @tests jaw_test
} finally {
    Pop-Location
}
```

408 项测试通过。Playwright Chromium 在四种视口下检查审阅页、六个实拍机位与表情页，解码 118 组静帧对照和 120 张表情画面，检查慢放和暂停。

**下一步 V15.8**　用经授权的同一身份多角度表情扫描与同步实拍，同时约束下颌正侧面、口周三维运动和唇颏沟。优先查清旧灰模侧面与统计面片的目标冲突，再推进牙列、笑时眼睑联动和发际线动态稳定性。
