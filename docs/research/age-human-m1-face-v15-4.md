# AGE Human M1 · V15.4 中国成年角色多光照复评

2026-12-17 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [V15.3 对照](age-human-m1-face-v15-3.md)

**本轮结论。** F1、M1 的肤色起伏和胡茬更容易辨认，鬓角和耳际在相机微移时更稳。原棚灯下仍可见发束过于整齐、眼白偏亮、下睑偏直以及嘴角横沟。AI 参考与 AGE 之间仍有明显的造型和光照差距。保留 `styled` 作为动态复评候选，`finish` 作为深色发丝试验，游戏默认预设未更新。

## 本机看图

[交互式复评页](../../artifacts/age-human-m1/face-v15-4-lab/index.html)支持切换角色与机位、查看局部、交换顺序和拖动微移帧。页面中的 AGE 图像均链接到原始输出。下列 PNG 是页面预览，原始画面未进行后期调色。

| 角色 | 参考与主对照 | 灯光与分项 | GLB |
|---|---|---|---|
| F1 | [AI 四格](../../artifacts/age-human-m1/face-v15-4-lab/refs/f1.png) · [正面](../../artifacts/age-human-m1/face-v15-4-lab/f1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-4-lab/f1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-4-lab/f1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-4-lab/f1-right.png) | [无发](../../artifacts/age-human-m1/face-v15-4-lab/f1-bare.png) · [同材质](../../artifacts/age-human-m1/face-v15-4-lab/f1-matched.png) · [发丝](../../artifacts/age-human-m1/face-v15-4-lab/f1-fiber.png) · [高光](../../artifacts/age-human-m1/face-v15-4-lab/f1-light.png) · [眼神](../../artifacts/age-human-m1/face-v15-4-lab/f1-eyes.png) · [微移](../../artifacts/age-human-m1/face-v15-4-lab/f1-jitter.png) | [动态候选](../../artifacts/age-human-m1/face-v15-4-lab/actors/f1/styled/f1.glb) · [无发](../../artifacts/age-human-m1/face-v15-4-lab/actors/f1/bare/f1.glb) · [注视片段](../../artifacts/age-human-m1/face-v15-4-lab/portrait/f1/styled/f1.glb) |
| M1 | [AI 四格](../../artifacts/age-human-m1/face-v15-4-lab/refs/m1.png) · [正面](../../artifacts/age-human-m1/face-v15-4-lab/m1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-4-lab/m1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-4-lab/m1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-4-lab/m1-right.png) | [无发](../../artifacts/age-human-m1/face-v15-4-lab/m1-bare.png) · [同材质](../../artifacts/age-human-m1/face-v15-4-lab/m1-matched.png) · [发丝](../../artifacts/age-human-m1/face-v15-4-lab/m1-fiber.png) · [高光](../../artifacts/age-human-m1/face-v15-4-lab/m1-light.png) · [眼神](../../artifacts/age-human-m1/face-v15-4-lab/m1-eyes.png) · [微移](../../artifacts/age-human-m1/face-v15-4-lab/m1-jitter.png) | [动态候选](../../artifacts/age-human-m1/face-v15-4-lab/actors/m1/styled/m1.glb) · [无发](../../artifacts/age-human-m1/face-v15-4-lab/actors/m1/bare/m1.glb) · [注视片段](../../artifacts/age-human-m1/face-v15-4-lab/portrait/m1/styled/m1.glb) |

## 证据分工和固定条件

1. 用内置 imagegen 工具生成两幅 1254 × 1254 写实参考板，每格 627 × 627。输入为上轮 [F1](../../artifacts/age-human-m1/face-v15-3-lab/f1-front.png) 和 [M1](../../artifacts/age-human-m1/face-v15-3-lab/m1-front.png) 正面对照。左侧灰模提供脸部结构，右侧造型提供发型和构图。四格依次为正面中性光、朝画面左侧的目标斜面、正面左侧光和正面右侧光。两名角色都设定为中国成年人。[完整提示词与图像摘要](../../crates/autographics-prototype/tools/human_m1/face_v154.at)可追溯本次生成意图。重复输入提示词不能保证逐像素重现。
2. 基准为 V15.3 的 `final` 睫毛修正版。使用 V15.2 冻结的 AGE 程序、RTX 4060 Ti、Vulkan、1024²、2× SSAA。沿用棚灯、左光、右光、掠射光，每组 18 + 2 + 2 + 2 帧。每组都比对世界、相机、模型和输出摘要。两代 AGE 的同名机位共用相机与灯光。AI 生成图存在身份漂移，姿态、眼位、镜头和光照没有实测标定。
3. 原有灰模负责正面、斜面与侧面轮廓。F1 的匹配机位为 36°，M1 为 31°。原三视角平均轮廓残差以头高百分比计，F1 为 1.036741 → 1.036720，M1 为 0.758184 → 0.758184。[六机位复测](../../artifacts/age-human-m1/face-v15-4-lab/contour.json)中 CPU 与 AGE 无发遮罩在抽样网格上的最低 IoU 为 1.0。该值只检查投影流程。
4. 48 份既有真人中性头模用于测量分库误差增量。扫描没有与参考图同人配对，不能用来证明 F1 或 M1 的身份还原度。

## 逐项拆分

| 组 | 来源 | 可检查的变化 |
|---|---|---|
| old、prior | V15.3 final 下的 bare、styled | 上版无发与完整发型 |
| shape | 在 old 上修改鼻翼、鼻唇沟、眶下、颧颊和口角 | 旧材质的软组织几何 |
| bare | shape 加入皮肤与眼球材质，衰减眉毛末端 | 无发的表面外观 |
| control | shape 加回原发型 | 保持旧发与材质，观察新脸 |
| matched | shape 加入新发束 | 与 control 共用纹理图集、同一张脸，发丝顶点色和 UV 随新发束生成 |
| styled | bare 加新发型与发丝纹理 | 与 matched 几何、绑定和表情一致，完整外观候选 |
| finish | 只调整 styled 发丝图块 | 深色、高反差静帧试验，保留其微移退步 |

[复评记录](../../artifacts/age-human-m1/face-v15-4-lab/review.json)含 384 条主对照、90 条补充灯光表情、416 条微移记录，共 890 条。分组中含重复视图，复拍对照和试验调参图未重复计数。额外做了 12 帧独立眼球材质试验。实机验证使用 AGE 离屏渲染，未测游戏场景帧率或独立发丝动力学。

## 与写实参考逐格对比

[测量程序](../../crates/autographics-prototype/tools/human_m1/face_v154_metrics.py)以人工记录的双眼或近侧眼为基准，统一至每正面瞳距 124 个采样点。局部亮度是 RGB 编码值按 0.2126、0.7152、0.0722 加权的 0–255 标度。细节量为标准差，先对亮度做 0.55 和 2.25 个采样点的两级高斯滤波并相减。以下三元组的顺序均为 **AI 参考 / V15.3 / V15.4 动态候选**。面颊细节接近只表示该尺度纹理强度相近。皮肤噪声也可能增大此值。

| 角色与机位 | 发顶平均亮度 | 面颊细节量 | 眼周平均亮度 |
|---|---:|---:|---:|
| F1 正面 | 30.99 / 62.63 / 56.92 | 1.81 / 0.74 / 1.28 | 88.08 / 99.62 / 101.56 |
| F1 斜面 | 28.56 / 54.35 / 49.84 | 2.11 / 0.78 / 1.23 | 93.88 / 97.01 / 98.38 |
| F1 左光 | 30.02 / 51.48 / 45.94 | 1.83 / 0.66 / 1.20 | 78.41 / 84.29 / 85.94 |
| F1 右光 | 30.54 / 50.68 / 45.59 | 1.78 / 0.67 / 1.21 | 82.26 / 84.56 / 86.22 |
| M1 正面 | 17.19 / 59.74 / 54.40 | 2.36 / 0.73 / 1.19 | 92.49 / 92.40 / 93.65 |
| M1 斜面 | 31.07 / 55.19 / 49.27 | 3.47 / 0.72 / 1.18 | 95.72 / 89.16 / 90.04 |
| M1 左光 | 16.27 / 49.14 / 43.74 | 2.30 / 0.63 / 1.06 | 79.83 / 77.78 / 78.87 |
| M1 右光 | 24.93 / 48.50 / 43.57 | 2.70 / 0.61 / 1.05 | 91.26 / 77.94 / 79.04 |

[八格原始测量](../../artifacts/age-human-m1/face-v15-4-lab/reference.json)中，面颊细节量与参考的平均绝对差 F1 1.17 → 0.66、M1 2.04 → 1.59。眼周平均亮度差 F1 5.71 → 7.37、M1 5.50 → 5.00。发顶亮度差 F1 24.76 → 19.55、M1 30.78 → 25.38。发束内部的细节差反而由 0.97、1.37 升到 1.47、2.00。

F1 的下巴仍尖，鬓角发绺过于平行，颊部不如参考饱满。M1 额发偏平，耳后可见头皮，眼下起伏不足。两人存在下睑过直、鼻翼和口角明暗生硬的问题。虽然毛孔更明显，眼睑形状和发际线的连续性仍影响观感。

## 软组织与真人扫描验收

软组织局部形变覆盖 F1 的 4,679 个、M1 的 4,787 个皮肤顶点，纵深最大改动为 0.741 和 0.632 mm。中性位及 13 个单独表情目标的局部检查未发现新增三角形翻面。该检查不涵盖所有混合表情下的自交。

[初版检查](../../artifacts/age-human-m1/face-v15-4-lab/pilot-tissue/gate-initial.json)有三项超过预设限值，分别为 AST12 两人和 AST13 的 M1 面颊。保留原阈值，颊部体积补偿参数设为 F1 0.029、M1 0.085 mm。[最终检查](../../artifacts/age-human-m1/face-v15-4-lab/gate.json)对每人每库各 10 项核算，既约束均值增量 ≤ 0.01，也约束任意单人单项增量 ≤ 0.05。HUTUBS 单位为毫米，AST 是名义毫米。不同库之间不混算距离。

| 库 | F1 平均误差退步项 | M1 平均误差退步项 | 最大均值增量 | 最大单人增量 |
|---|---:|---:|---:|---:|
| AST12 | 4 / 10 | 4 / 10 | 0.00514 | 0.03431 |
| AST13 | 3 / 10 | 4 / 10 | 0.00249 | 0.02865 |
| HUTUBS | 0 / 10 | 0 / 10 | 0 | 0.00377 |

60 项均在容差内，15 项平均误差降低，30 项持平，15 项微增。两名角色在三组眶部窗口均有微小改善。方向合并项与独立方向项有重叠，统计数不能视作 60 个独立样本。已用这些数据调整候选参数，保留独立资料验证的需求。

## 眼神和光源

以虹膜径向色素、扇区、角巩膜缘和泪膜粗糙度控制光学响应。独立切换眼球材质时，F1 与 M1 闭眼正面图不变，主灯横移后高光分别移动 18 和 19 像素。[固定棚灯亮点记录](../../artifacts/age-human-m1/face-v15-4-lab/pilot-eye/final/reference.json)在每眼瞳孔上半窗测量超过亮度 128 的加权亮点重心。两眼取均值，再计算与 AI 正面参考的二维欧氏距离，单位为瞳距百分比。

| 角色 | V15.3 棚灯 | V15.4 棚灯 | V15.3 补光 | V15.4 补光 |
|---|---:|---:|---:|---:|
| F1 | 3.92 | 4.01 | 0.43 | 0.45 |
| M1 | 4.08 | 4.03 | 0.98 | 0.93 |

两代都受益于较靠近镜头轴线的点光源组合。高光位置改善主要来自布光。额外灯组也改变了曝光，不能把差异完全归给光源位置。灯组没有模拟真实面光源面积。原版 F1 斜面闭眼少量光学残留、睫毛根部离肤等问题此次未重新求解。

[人像片段](../../crates/autographics-prototype/tools/human_m1/face_v154_portrait.py)在独立 GLB 中使用 11.3 秒的表情权重序列，固定头部方向、微调睑裂、扫视、眨眼和嘴角。两代使用相同动作信号，以离散时刻复拍。仅影响补充组，未改主对照的动画。

## 发丝稳定性与大小

[微移实测](../../artifacts/age-human-m1/face-v15-4-lab/stability/report.json)与[深色试验](../../artifacts/age-human-m1/face-v15-4-lab/stability/finish.json)使用正面和侧面 13 个相机相位，间隔 0.25 像素。按相邻帧的原生与超采样亮度残差变化求均方根，越低越稳。下表顺序为 V15.3 / V15.4 动态候选 / 深色试验。

| 角色 | 发际线 | 分缝 | 鬓角 | 耳际 |
|---|---|---|---|---|
| F1 | 5.512 / 5.027 / 5.643 | 3.871 / 3.290 / 3.407 | 12.346 / 9.602 / 10.897 | 4.356 / 2.395 / 2.630 |
| M1 | 3.092 / 3.335 / 3.977 | 5.842 / 5.428 / 6.464 | 8.368 / 5.786 / 6.706 | 5.016 / 4.258 / 4.870 |

动态候选有七个区域较旧版更稳，M1 发际线退步。与同材质新发型相比，两人的发际线和鬓角均退步。F1 分缝细节标准差 3.465 → 2.730，降低闪烁伴随细节损失。[深色试验](../../artifacts/age-human-m1/face-v15-4-lab/finish-reference.json)将发顶亮度差降至 11.67、16.57，但八个区域的微移指标都比动态候选差，未作为首选。

完整 GLB 为 F1 96,694,296 → 101,223,288 字节，M1 92,944,968 → 96,793,980 字节。新增发束带来体积成本。这是展开的研究模型大小，未测发行包压缩率。

## 复现

需要本机已有的 V9 灰模、V11 至 V15.3 研究缓存、AST 和 HUTUBS 原始资料、相同的 AGE 可执行文件、Python 科学计算环境及显卡驱动。AI 参考板放在 `artifacts/age-human-m1/face-v15-4-lab/refs`，须保留本次生成的 PNG。模型、图片和扫描缓存均在本机，未随源码提交。

已有记录用下列 PowerShell 命令复拍核验。第一次在独立研究目录建立 V15.4 档案时，除最后的 unittest 和预览外，将各步 `--replay` 换成 `--write`，其余未指定模式的研究命令追加 `--write`。不要覆盖原有文件。复评程序再核对最终无发模型、分库验收、渲染记录与参考图测量。可选的预览脚本使用本地 Chrome 和 Playwright。

```powershell
$t = 'crates/autographics-prototype/tools/human_m1'
$a = 'artifacts/age-human-m1/face-v15-4-lab'
python -B "$t/face_v154.py" --replay
python -B "$t/face_v154_gate.py" --f1 "$a/actors/f1/bare/f1.glb" --m1 "$a/actors/m1/bare/m1.glb"
if ($LASTEXITCODE -ne 0) { throw 'Scan regression' }
python -B "$t/face_v154_contour.py"
python -B "$t/test_face_v154_eye.py" --replay
python -B "$t/test_face_v154_eye.py" --reference
python -B "$t/face_v154_stability.py" --replay
python -B "$t/face_v154_portrait.py" --replay
python -B "$t/face_v154_metrics.py"
python -B "$t/face_v154_finish.py" --replay
python -B "$t/face_v154_portrait.py" --finish --replay
python -B "$t/face_v154_metrics.py" --finish
python -B "$t/face_v154_review.py"
python -B "$t/face_v154_preview.py"
Push-Location -LiteralPath $t
try {
    $tests = (Get-ChildItem -File -Filter 'test_*.py').BaseName
    python -B -m unittest @tests jaw_test
} finally {
    Pop-Location
}
```

361 项 Python 测试通过。预览在 350、780、950 和 1432 像素宽度下检查，两个角色的七类对照均有截图。下一步优先核验同人眼睑与泪线、发根连续性和动态软组织，并补充未参与调参的同人资料。
