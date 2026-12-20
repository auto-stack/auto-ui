# AGE Human M1 · V15.8 身份轮廓与表情联动

2026-12-20 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [V15.7](age-human-m1-face-v15-7.md)

**结论**　下巴、下颌两侧的三维深度与原灰模三视角平均轮廓同时改善。M1 微笑时眼裂较自然，口周整体深度反而退步。跨到真人表情时，单用原有参数的收益很小，局部三维位移补偿显著降低留出误差。补偿仅在独立实测姿态上验证。个人版未通过原跨人回归，保留轮廓保护版和现有游戏预设。

## 看图

[两人实机复评](../../artifacts/age-human-m1/face-v15-8-lab/index.html) · [同步回放](../../artifacts/age-human-m1/face-v15-8-lab/motion/index.html) · [真人同步数据](../../artifacts/age-human-m1/face-v15-8-lab/paired/index.html) · [微移](../../artifacts/age-human-m1/face-v15-8-lab/stability/index.html) · [发根抗闪](../../artifacts/age-human-m1/face-v15-8-lab/stability/filtered.html)

F1 为中国成年女性，M1 为中国成年男性。首页对照沿用 [F1](../../artifacts/age-human-m1/face-v15-4-lab/refs/f1.png) 和 [M1](../../artifacts/age-human-m1/face-v15-4-lab/refs/m1.png) 的 V15.4 写实参考及 V15.7 已确定的灯光。第二页签使用原灯光，按原造型、同材质新形体、加新发型、再加新肤质和唇齿材质排列。无发页分别复查两套照明。曝光与相机固定，原图由 AGE 直接离屏渲染。

| 角色 | AI 参考与两版实机 | 形状与材质 | 表情和动作 | 本地研究资产 |
|---|---|---|---|---|
| F1 | [正面](../../artifacts/age-human-m1/face-v15-8-lab/f1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-8-lab/f1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-8-lab/f1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-8-lab/f1-right.png) | [同材质](../../artifacts/age-human-m1/face-v15-8-lab/f1-same.png) · [无发](../../artifacts/age-human-m1/face-v15-8-lab/f1-naked.png) · [下颌](../../artifacts/age-human-m1/face-v15-8-lab/f1-jaw.png) · [保护版](../../artifacts/age-human-m1/face-v15-8-lab/f1-guard.png) | [眼睑](../../artifacts/age-human-m1/face-v15-8-lab/f1-eyes.png) · [发丝](../../artifacts/age-human-m1/face-v15-8-lab/f1-hair.png) · [嘴角](../../artifacts/age-human-m1/face-v15-8-lab/f1-mouth.png) · [露齿笑](../../artifacts/age-human-m1/face-v15-8-lab/f1-motion.png) · [拉伸笑](../../artifacts/age-human-m1/face-v15-8-lab/f1-wide.png) | [Atom](../../artifacts/age-human-m1/face-v15-8-lab/actors/f1/identity.at) · [有发](../../artifacts/age-human-m1/face-v15-8-lab/actors/f1/styled/f1.glb) · [无发](../../artifacts/age-human-m1/face-v15-8-lab/actors/f1/bare/f1.glb) · [保护版](../../artifacts/age-human-m1/face-v15-8-lab/actors/f1/guard/f1.glb) |
| M1 | [正面](../../artifacts/age-human-m1/face-v15-8-lab/m1-front.png) · [斜面](../../artifacts/age-human-m1/face-v15-8-lab/m1-angle.png) · [左光](../../artifacts/age-human-m1/face-v15-8-lab/m1-left.png) · [右光](../../artifacts/age-human-m1/face-v15-8-lab/m1-right.png) | [同材质](../../artifacts/age-human-m1/face-v15-8-lab/m1-same.png) · [无发](../../artifacts/age-human-m1/face-v15-8-lab/m1-naked.png) · [下颌](../../artifacts/age-human-m1/face-v15-8-lab/m1-jaw.png) · [保护版](../../artifacts/age-human-m1/face-v15-8-lab/m1-guard.png) | [眼睑](../../artifacts/age-human-m1/face-v15-8-lab/m1-eyes.png) · [发丝](../../artifacts/age-human-m1/face-v15-8-lab/m1-hair.png) · [嘴角](../../artifacts/age-human-m1/face-v15-8-lab/m1-mouth.png) · [露齿笑](../../artifacts/age-human-m1/face-v15-8-lab/m1-motion.png) · [拉伸笑](../../artifacts/age-human-m1/face-v15-8-lab/m1-wide.png) | [Atom](../../artifacts/age-human-m1/face-v15-8-lab/actors/m1/identity.at) · [有发](../../artifacts/age-human-m1/face-v15-8-lab/actors/m1/styled/m1.glb) · [无发](../../artifacts/age-human-m1/face-v15-8-lab/actors/m1/bare/m1.glb) · [保护版](../../artifacts/age-human-m1/face-v15-8-lab/actors/m1/guard/m1.glb) |

## 1　联合拟合

[求解器](../../crates/autographics-prototype/tools/human_m1/face_v158_joint.py)在 V15.7 个人稠密版的绑定头上定义 12 个局部形变分量。深度项同时考虑射线深度和切向位移。轮廓项重新投影正面宽度、斜面和侧面，采用原 V15.4 配准与固定相机，避免把参考图裁剪偏差学成左右不对称。空间梯度、13 个形变端点的位移差和系数幅度共同限制局部变形。鼻尖、颅顶、眼球和插入件受保护。唇缝由独立形变处理。F1 与 M1 的轮廓权重分别选为 1.08 和 0.40，见[配方](../../crates/autographics-prototype/tools/human_m1/face_v158.at)。两名开发角色都参与调参。

| 指标，V15.7 → V15.8 | F1 | M1 |
|---|---:|---:|
| 中性下巴中央深度 | 1.614 → 1.313 | 2.682 → 2.405 |
| 中性下颌两侧深度 | 2.040 → 1.652 | 2.477 → 1.212 |
| 微笑下颌两侧深度 | 2.292 → 1.764 | 2.915 → 1.356 |
| 中性嘴角深度 | 0.817 → 0.838 | 0.779 → 0.497 |
| 微笑嘴角深度 | 1.865 → 1.652 | 1.718 → 1.174 |
| 嘴角三维动作误差 | 1.125 → 1.092 | 1.093 → 1.064 |
| 微笑全口周深度 | 3.015 → 2.991 | 3.177 → 3.496 |
| 灰模侧面下巴误差，占头高 | 1.020% → 0.938% | 3.416% → 3.228% |
| 三视角平均轮廓误差，占头高 | 1.106% → 1.101% | 0.934% → 0.908% |

[固定射线误差](../../artifacts/age-human-m1/face-v15-8-lab/regions.json)与[三维动作向量](../../artifacts/age-human-m1/face-v15-8-lab/review.json)为模型名义毫米，表中轮廓项单独按百分比。口角固定 445 条射线，三维运动使用原可见顶点。统计目标参与拟合，无法推断对陌生身份的还原精度。[灰模对照](../../artifacts/age-human-m1/face-v15-8-lab/contour.json)中两人侧面嘴唇误差略有扩大。M1 的笑时口周退步说明只看嘴角容易漏掉露齿与唇缘问题。

[48 人跨库复核](../../artifacts/age-human-m1/face-v15-8-lab/regression.json)沿用 AST 两组和 HUTUBS 一组，每组 16 人，上限为组均值增量 0.01、个人增量 0.05，单位分别为名义毫米和毫米。相对 **V15.7 个人版**，联合拟合后和加入唇齿动作后均有 50 / 60 项超限。最终 26 项均值改善，28 项退步，另 6 项持平。相对 **V15.7 保护版**，保留原中性轮廓的保护头通过 60 项。两组基准不同，不能直接把 50 与上轮的 41 相减解释为新增退步数。

## 2　唇齿、眼睑、头发与皮肤

[唇齿模块](../../crates/autographics-prototype/tools/human_m1/face_v158_oral.py)对 12 个已有牙齿网格分开调整牙弓、切牙宽度、切缘高度与角度。同步调整唇峰、下唇和张嘴目标，另用顶点颜色控制齿面与唇缘。微笑时下睑与上睑联动，保留 V15.7 的双眼聚焦、角膜和独立闭眼。下表是[实测几何读数](../../artifacts/age-human-m1/face-v15-8-lab/eye/report.json)，不代表与真人的误差。

| 读数 | F1 | M1 |
|---|---:|---:|
| 上中切牙 / 侧切牙横向宽度 | 0.999 → 1.319 | 0.996 → 1.279 |
| 微笑中央眼裂 mm | 4.727 → 5.783 | 3.890 → 5.115 |
| 微笑中线唇距 mm | 3.741 → 3.420 | 4.167 → 3.909 |
| 正交投影可见牙面积 mm² | 110.48 → 99.36 | 126.88 → 119.32 |

两人各 59 个姿态未检出口腔交叠、退化及翻面。眼区另检查 18 个姿态和 13 个独立端点，无皮肤自交翻面。闭眼正面、35°、60° 切换角膜后均无超阈值亮点。皮肤与眼球内部相交峰值仍有 1,448 / 1,510 对。只验证现有牙齿网格和有限姿态，尚未模拟完整口腔。

[发型](../../crates/autographics-prototype/tools/human_m1/face_v158_hair.py)调整额角衔接、发根露出、发束收尖和反射。[相机微移](../../artifacts/age-human-m1/face-v15-8-lab/stability/report.json)按 13 个位置、每步 0.25 像素统计原生与 2× 超采样残差的帧间波动。越低越稳。主版发际线闪动增大。[抗闪分支](../../crates/autographics-prototype/tools/human_m1/face_v158_hair_filter.py)保持位置、法线、纹理与动画，调整外露发缘顶点颜色和 UV。F1 波动为 5.525 → 5.772 → 5.399，M1 为 3.379 → 3.958 → 3.317。其代价是局部细节标准差分别从 6.802 降至 5.788、4.932 降至 4.070。抗闪版与主版分开展示。

[皮肤](../../crates/autographics-prototype/tools/human_m1/face_v158_skin.py)用固定种子生成局部毛孔、色素、细小毛囊和粗糙度变化，保护角膜、唇部、AO、金属和散射遮罩。镜头、曝光与灯光不写入贴图。两版的面颊细节差缩小，F1 亮度差增大。未引入新的实时皮下散射渲染器。

## 3　真实同步表情与跨拓扑验证

本轮新增 C. Wuu 等的 [Multiface](https://github.com/facebookresearch/multiface) 本地非商业评估子集。依据[论文](https://arxiv.org/abs/2207.11243)和[官方资产说明](https://github.com/facebookresearch/multiface/blob/main/documentation/DATASET_ASSET.md)区分逐帧跟踪网格、原始照片、相机和姿态。保留[原许可与署名](https://github.com/facebookresearch/multiface/blob/main/LICENSE)。[输入核对](../../crates/autographics-prototype/tools/human_m1/face_v158_paired_source.py)验证 22 个成员、53,440,244 字节。每份网格与对应三张照片同受试者、同一片段、同一帧号。5 个不同片段各取 1 帧，共 15 张实拍，机位 400029、400019、400026。网格是多视角重建后的跟踪曲面，缺少口内和独立眼球真值。没有新增原始扫描仪点云或连续表演真值。参与者与 F1、M1 的身份分开，不推测其国籍。

| 记录 | 采样帧 | 用途 |
|---|---|---|
| [E003](../../artifacts/age-human-m1/face-v15-8-lab/paired/E003.png) | 001344 | 闭眼登记基准 |
| [E004](../../artifacts/age-human-m1/face-v15-8-lab/paired/E004.png) | 002085 | 放松轻张 |
| [E006](../../artifacts/age-human-m1/face-v15-8-lab/paired/E006.png) | 004401 | 睁眼，实际张口较小 |
| [E009](../../artifacts/age-human-m1/face-v15-8-lab/paired/E009.png) | 006223 | 露齿微笑 |
| [E010](../../artifacts/age-human-m1/face-v15-8-lab/paired/E010.png) | 007451 | 拉伸微笑 |

**同人同拓扑**　以 129 个额头点刚性配准，在闭眼参考上选 112 个驱动点，以图拉普拉斯约束求平滑位移。排除控制点 3 mm 邻域后，四组目标帧在 2,332 个留出顶点的平均欧氏误差为 4.807 → 0.720，口周为 9.078 → 0.887，眼周为 2.332 → 0.940。12 张目标实拍的 14 点投影误差从脸宽的 3.042% 降至 1.740%，原跟踪面为 1.603%。[三机位对照与记录](../../artifacts/age-human-m1/face-v15-8-lab/paired/index.html)固定相机，分别渲染刚性、驱动、原跟踪三组。

**跨角色拓扑**　[驱动器](../../crates/autographics-prototype/tools/human_m1/face_v158_drive.py)用冻结的 V15.6 中性面部建立近邻对应，排除 8 mm 以上的匹配。两代角色使用同一批控制和留出点。取独立表情参数做有界拟合，再由三机位归一化眼裂读数约束闭眼幅度。初版把眨眼与微笑直接相加，E009 出现眼睑翻面。正式试验限制共享闭合行程，[补偿版](../../crates/autographics-prototype/tools/human_m1/face_v158_field.py)对控制点残差做局部平滑，逐姿态检查皮肤翻面、自交及口腔接触。下表为[表情参数结果](../../artifacts/age-human-m1/face-v15-8-lab/transfer/final/report.json)和[局部补偿结果](../../artifacts/age-human-m1/face-v15-8-lab/transfer/final/field.json)，按四组目标平均，单位为模型名义毫米。

| 角色与区域 | 闭眼基准不动 | V15.7 参数 | V15.8 参数 | V15.8 加补偿 |
|---|---:|---:|---:|---:|
| F1 面部，78 个控制、1,947 个留出点 | 5.189 | 4.433 | 4.429 | 2.599 |
| F1 口周 | 9.078 | 7.334 | 7.323 | 4.530 |
| F1 眼周 | 2.438 | 2.490 | 2.490 | 1.597 |
| M1 面部，92 个控制、2,037 个留出点 | 5.127 | 4.250 | 4.249 | 2.446 |
| M1 口周 | 9.078 | 6.926 | 6.927 | 4.153 |
| M1 眼周 | 2.442 | 2.479 | 2.478 | 1.564 |

补偿仅为独立样本的几何诊断。三机位眼裂已作为输入，留出的只是三维运动点。两名角色的留出覆盖不同。改进不能外推到连续动画或新身份。Multiface 数据、补偿权重与派生试验头模均隔离在研究目录，未写入角色配方或游戏包。

## 4　AI 写实参考逐格对照

[原始测量](../../artifacts/age-human-m1/face-v15-8-lab/scores.json)固定瞳距尺度。数值顺序为 **参考 / V15.7 / V15.8**，灯光沿用 V15.7 的拟合解。亮度取 0 到 255，细节量为两级高斯差值的标准差。参考图缺少真实身份与成像标定。

| 机位 | 发顶亮度 | 面颊亮度 | 面颊细节量 | 眼周亮度 |
|---|---|---|---|---|
| F1 正面 | 30.99 / 34.91 / 30.18 | 157.88 / 155.89 / 155.21 | 1.81 / 1.81 / 1.86 | 88.08 / 97.43 / 97.40 |
| F1 斜面 36° | 28.56 / 31.64 / 26.53 | 154.48 / 150.74 / 150.19 | 2.11 / 1.65 / 1.68 | 93.88 / 98.40 / 98.37 |
| F1 左光 | 30.02 / 28.81 / 24.31 | 138.30 / 138.06 / 137.45 | 1.83 / 1.74 / 1.78 | 78.41 / 85.76 / 85.73 |
| F1 右光 | 30.54 / 30.30 / 26.93 | 146.50 / 142.43 / 141.80 | 1.78 / 1.75 / 1.78 | 82.26 / 89.16 / 89.12 |
| M1 正面 | 17.19 / 41.44 / 38.49 | 151.54 / 154.02 / 153.10 | 2.36 / 1.92 / 2.20 | 92.49 / 98.32 / 98.31 |
| M1 斜面 31° | 31.07 / 41.75 / 38.45 | 143.86 / 155.38 / 154.93 | 3.47 / 1.78 / 2.11 | 95.72 / 97.32 / 97.30 |
| M1 左光 | 16.27 / 31.04 / 28.42 | 122.15 / 133.00 / 132.13 | 2.30 / 1.78 / 2.02 | 79.83 / 85.48 / 85.47 |
| M1 右光 | 24.93 / 30.78 / 28.45 | 144.80 / 141.39 / 140.59 | 2.70 / 1.77 / 2.03 | 91.26 / 91.43 / 91.42 |

四格平均绝对差中，F1 面颊细节量 0.150 → 0.132，亮度 2.509 → 3.125，发顶亮度 2.116 → 3.037。F1 正面发顶更接近，左光与右光偏暗。M1 面颊细节量 0.894 → 0.616，亮度 7.066 → 6.705，发顶亮度 13.887 → 11.086。M1 正面头发仍过亮，眼周造型和耳廓仍显生硬。原棚灯及两侧原灯的面颊细节差分别从 0.190 降至 0.148、0.995 降至 0.738。

## 5　实机、重放与体积

[审核摘要](../../artifacts/age-human-m1/face-v15-8-lab/review.json)共 1,297 帧次，含历史对照及重复姿态，不重复计重放。原灯 432，沿用 V15.7 拟合灯 264，同步表情回放 144，眼部 36，同人实拍配准 45，跨角色驱动 60，主微移 208，抗闪追加 108。使用 AGE 冻结的离屏渲染器、RTX 4060 Ti、Vulkan。常规角色对照为 1024² 和 2× SSAA。微移保留原生采样对照。18 个采样时刻的回放来自角色原动画片段，独立于五组真人姿态。没有测游戏帧率。

[离线角色工具](../../crates/autographics-prototype/tools/human_m1/face_v158.py)支持 Atom 的 JSON 兼容子集。F1 和 M1 个人配方分别为 1,390、1,375 字节。两人各自无发与带发 GLB 重建逐字节一致。最终有发文件为 108,904,284 和 104,677,240 字节。配方依赖 V15.7 稠密头、历史统计曲面、发丝与皮肤程序，不能用单份配置大小估计发行体积。

保留 [V15.7 资料和使用边界](age-human-m1-face-v15-7.md)。涉及 Yaopu Zhao 等 [AST-Face](https://doi.org/10.17605/OSF.IO/XK4F6)、Digital Reality Lab [HSRD-100](https://huggingface.co/datasets/digitalrealitylab/HSRD-100) 及 HUTUBS 的历史数据与派生成果继续按原有本地研究流程管理。新增 Multiface 采用 [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/)，用途为独立非商业评估。已做的加工包括刚性登记、表情位移求解、几何投影及 AGE 渲染对照。

### 复核命令

从仓库根目录运行。需要历史研究缓存、冻结渲染器、相同的驱动与科学计算环境。本机已有源数据。获准用于非商业研究的环境中，如需重新取得缺失的 Multiface 归档成员，可在来源检查命令加 `--fetch`。首次建档时，将实验步骤的 `--replay` 换成 `--write`，未指定动作的实验步骤加 `--write`。来源检查、预览、单测和配方校验使用下列原命令。

```powershell
$t = 'crates/autographics-prototype/tools/human_m1'
$b = 'artifacts/age-human-m1/face-v15-8-lab'
python -B "$t/face_v158_paired_source.py"
python -B "$t/face_v158.py"
python -B "$t/face_v158.py" --step verify
python -B "$t/face_v158_capture.py" --replay
python -B "$t/face_v158_regions.py"
python -B "$t/face_v158_contour.py"
python -B "$t/face_v158_gate.py"
if ($LASTEXITCODE -ne 0) { throw 'Protected head regression' }
python -B "$t/face_v11.py" --step audit --out "$b"
python -B "$t/face_v158_oral_review.py" --replay
python -B "$t/face_v158_metrics.py"
python -B "$t/face_v158_motion.py" --replay
python -B "$t/face_v158_hair_stability.py" --replay
python -B "$t/face_v158_hair_filter.py" --replay
python -B "$t/face_v158_hair_preview.py"
python -B "$t/face_v158_paired.py" --replay
python -B "$t/face_v158_paired_preview.py"
python -B "$t/face_v158_drive.py" --replay
python -B "$t/face_v158_field.py" --replay
python -B "$t/face_v158_review.py"
python -B "$t/face_v158_preview.py"
Push-Location -LiteralPath $t
try {
    $tests = (Get-ChildItem -File -Filter 'test_*.py').BaseName
    python -B -m unittest @tests jaw_test
} finally {
    Pop-Location
}
```

419 项原测试及本轮初版测试通过，随后补充的 6 项数据与动作测试也通过。Playwright Chromium 检查四种视口、200 组主页面对照、144 张同步回放画面、15 组三机位实拍对照和发际线微移页面。

**下一步 V15.9**　优先把离散补偿推进到多人连续动作，验证微笑叠加眨眼、上下唇接触、帧间稳定性和不同牙列遮挡。同步跟进跨人扫描超限与发根细节损失。游戏默认角色保持不变。
