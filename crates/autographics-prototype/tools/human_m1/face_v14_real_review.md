# AGE V14 · 独立头模核验

[本机审阅页](index.html) · [原始文件清单](inventory.json) · [质量检查](quality.json) · [逐人结果](results.json) · [配对变化](paired.json) · [AGE 实机记录](frames.json)

## 来源、署名与边界

[SOFA 官方目录](https://www.sofaconventions.org/data/database/hutubs/)提供 [HUTUBS](https://doi.org/10.14279/depositonce-8487) 公开头模。根据[原始说明](https://www.sofaconventions.org/data/database/hutubs/Documentation.pdf)使用 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)。按作者要求引用 Fabian Brinkmann, Manoj Dinakaran, Robert Pelzer, Peter Grosche, Daniel Voss and Stefan Weinzierl (2019). *A Cross-validated database of measured and simulated HRTFs including 3D head meshes and anthropometric features.* J. Audio Eng. Soc.

这些是经过处理的声学头模。身份按发布编号区分，没有逐人的年龄、表情、彩色原照和标定相机记录用于本次核验。结果会受姿态、个体体格、扫描与后处理差异影响。人脸局部距离只能代表这组跨身份外形差异，无法验证某位角色的同人还原度、角膜、眼神、发型或肤质。真实头模和本机审阅资料未进入游戏包。另有两套旧 HSRD-100 标定相机实验，不能当作新身份。其 100 个姿势来自 10 位受试者，V4 资料中均已出现。

根据 [Brinkmann 等的正式论文第 1.1、2 节](https://d-nb.info/1252736959/34)，93 名真人来自学生与雇员，平均 36 岁，83 男、10 女。完整数据库的统计不能套用到这 16 名受试者。头部由 Kinect 采集，耳朵另用 Artec 采集，再合并、补洞。以耳道轴为 Y，Z 向上，鼻尖朝 +X，采集时自然俯仰予以保留。

## 登记及检查

1. V6 已使用 PP2–5。排除模拟器 PP1、96 及与 PP22 重复的 PP88。从实际发布 PLY 的身份按编号顺序取接下来的 16 人。先在 `lock.json` 冻结名单、量法和实现，再用 `actors.json` 锁定 V12、V13、V14 的六份无发 GLB，最后才读取新网格。不补人，不按拟合结果挑选。这里的独立性表示开发期间未使用这 16 份网格，不能推断跨库生物身份绝对不同。
2. 原始 PLY 取 XYZ 三列，按 V6 约定从米换算成毫米并循环转为 YZX，最前顶点平移至原点。主量法保留姿态和大小，不做单人拟合、补洞、降采样或对称化。只把角色另绕鼻尖俯仰 ±3°，检查投影极值对头姿的敏感性。
3. PLY 头部、顶点、三角形和索引均须有效。鼻尖须位于头部中央解剖窗口，面部中央框内唯一无向边的中位长度小于 3 mm。鼻尖比上、下和左右四个区域的中位深度至少前突 2 mm。额外记录成对镜像射线的平均深度差，反映偏转与自然不对称的混合影响。截面须完整且区域射线至少有 95% 共同覆盖。记录失败项，若通过者不足 12 人则中止。
4. 对各网格在鼻尖上下 −55.5 至 +44.5 mm 每隔 1 mm 求一次水平截面。先裁到 z ≥ −48 mm。正面取 ±x 的极值，双侧 45° 取 (±x + z)/√2 的极值，90° 取 z 的最大值。眼周、颊、颏用共同正面射线比较表面深度。与每位受试者求平均绝对差，再按人等权。主要指标为双侧 45° 的均值。另报告其他区域及 ±3° 的变化，不与 AST-Face 直接合并。
5. V14 减 V13 的配对变化越小越好。按身份有放回重抽 10,000 次，种子 122614，报告均值的 2.5% 至 97.5% 分位。区间只反映当前小样本的抽样变化，无法覆盖单位、头姿、器材和人群差异等因素。真人互差为所有不同受试者组合的平均绝对差。
6. 视觉核验仅取面部前段，重算法线，用冻结的 AGE V13 程序、相同灰模、灯光和机位渲染 704 × 704、SSAA 2。CPU 计算三角形透视投影与遮挡，在原始 1408² 遮罩每轴每四像素取一格比较覆盖，要求 IoU > 0.995。这一项验证相机实现，不能代表角色相似度。用于渲染的临时无纹理模型在结束后清理。

## 事后诊断

[诊断记录](sensitivity.json)使用同一批封存数据，未改变角色或独立组。统一去除鼻尖以下 90 mm 以外的三角形，所有主指标复算相同。对 22 份头部网格各自用独立三角形矩阵解 30 条深度射线，与栅格结果最大差小于 10⁻⁶ mm。将裁剪深度改到 60 mm，双侧 45° 的变化方向仍相同。

- 主量法沿用 AGE 顶点 297 与 HUTUBS 真实网格最前点。敏感性试验将角色也改用头部最前点，眼周差距仍明显。真实 PLY 的鼻尖在耳道中点左右 2.55 mm 内，向前约 116–134 mm。横向非对称和头姿都会影响个体差异。
- 对照官方[人体测量表](https://www.sofaconventions.org/data/database/hutubs/AntrhopometricMeasures.csv)的头宽 x1 和头深 x3，厘米乘 10。鼻尖上 50 mm 以上头部外包宽度与深度相对 x1 和 x3 的比值中位数为 1.072 和 1.040。两种定义不完全一致，只核查量级。按相同头部高度窗口将每份模型等比换算为宽 160 mm。50 mm 切面碰到 M1 耳尖，导致对比例敏感，补列距鼻尖 65 mm 以上的试验。
- 在每份模型上单独取额头、上鼻梁和口部三个非评价区域，用最小二乘估计深度随横纵坐标变化的平面。比较各自扣除平面后的差异，分离部分深度基准和倾角影响。眼周仍有显著差距，不能仅以单位或视角解释。

## 本机复验

在仓库根目录使用已有研究缓存。默认只读，渲染命令会在临时目录复拍并比较文件字节。

```powershell
$t = "crates/autographics-prototype/tools/human_m1"
python -B "$t/test_face_v14_real.py"
python -B "$t/face_v14_real_eval.py" freeze
python -B "$t/face_v14_real_eval.py" seal
python -B "$t/face_v14_real_eval.py" fetch
python -B "$t/face_v14_real_eval.py" evaluate
python -B "$t/face_v14_real_render.py"
python -B "$t/face_v14_real_diagnose.py"
python -B "$t/face_v14_real_review.py"
```

首次生成需在独立副本空白 `face-v14-lab/real` 目录中执行。按上述顺序从 freeze 开始追加 `--write`，模型定稿后才执行 seal。只有 fetch 配合 `--write` 会请求 16 份公开 PLY。执行额外诊断前还需将来源中的人体测量表原文件放到同目录，命名为 `Anthropometry.csv`，脚本会核对散列。运行程序、驱动或模型变化时另存证据。再次运行仅能复核记录，不能恢复首次盲评条件。
