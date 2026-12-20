# AGE 数字人 M1 八人灰模复评

2026-12-15 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [首轮评审](age-human-m1-results.md) · [年龄样本](age-human-m1-ages.md)

**评审状态**　首轮用户意见已记录，修订 02 的自动检查通过，观感等待复评。打开工作区 `artifacts/age-human-m1/revision2/index.html`。旧图位于同级 `final/`。中间版 `revision1/` 的手臂姿态曾误改髋腿，不能作为验收基线。

## 怎么看

- 选择「AI 与实机对照」，依次看成人体态、成人面部、下颌与张口、年龄差异。桌面两栏分别标明 AI 美术参考和 AGE 实机。点击放大，左右方向键切换。
- 「版本对照」显示四名成人首轮与本轮的 16 个共有镜头。灯光、衣服和取景存在差异，只用于目视比较。「按人查看」补上张口纯侧面和 45°。同版开闭口使用相同相机。
- 成年组为 22 岁、42 岁男女，使用运动泳裤或运动型两件式泳装。儿童和老人组为两名 10 岁儿童、两名 67 岁老人，使用全覆盖运动衣长裤。年龄数据、模型能力与偏差见[拟合记录](age-human-m1-ages.md)。老年女性初始估重相差 −3.38 kg，臀围相差 +10.79 mm。儿童采用地区样本，不能外推到全国。
- 本轮 4 张生成参考图分别保存在 `revision2/refs/`。它们是匿名雕塑图集，与此前待选的五名角色无关。参考图没有用作实机贴图、测量标准或用户批准的身份。头型和身材只按视觉特征比较，没有做相机标定或 2D 到 3D 身份重建。

## 对照结果和修改

| 用户反馈 | 本轮处理 | 仍需判断 |
|---|---|---|
| 脸部生硬，男女不易区分 | [形变配置](../../crates/autographics-prototype/tools/human_m1/revision.at)区分下颌角、颧部、眉弓、鼻翼、眼睑、唇部和成熟度。眉毛投影到额头三角面，随表情同步变化。 | 与参考相比，眉毛仍偏整齐，眼睑和鼻唇转折不够柔和。同组个体差异有限。 |
| 肩背、手臂和身形不自然 | [姿态调整](../../crates/autographics-prototype/tools/human_m1/sculpt.py)按肩关节下放手臂，调整颈后过渡、肩斜度、站距和胸部对应点。成年人回算两个围度及控制面体积。 | 肩部轮廓、手腕和手指仍带固定展示姿态。背部为静态轮廓调整，未验证动态脊柱。 |
| 张口下巴后缩 | [形变转移](../../crates/autographics-prototype/tools/human_m1/transfer.py)保留开口垂直位移，对颏点前滑作补偿，在口角局部平滑。增加简化上牙和舌面。 | 23% 退缩上限为本次动作的工程选择。没有验证连续语音、咬合或所有碰撞。 |
| 衣领模糊 | [服装边界](../../crates/autographics-prototype/tools/human_m1/outfit.py)沿细分三角形切开材质分界，同位顶点共享法线、形变和蒙皮。运动衣前片采用平滑包络。 | 仍是诊断服装。部分边线、袖口和肘部有硬折，未做动态布料或完整鞋款。 |
| 缺儿童与老人 | [独立年龄通道](human_m1/age_cases.py)加[简化发束](../../crates/autographics-prototype/tools/human_m1/hair.py)。将身高与含发型的渲染高度分开记录。 | 头面年龄标志、发丝、皱纹和手部细节比参考图简化。未验证少年和连续年龄过渡。 |

## 工程读数

长度单位均为毫米。张口后退取 5225 号颏点在头部坐标系的向后位移。胸部对应点间距取控制网格 1762 与 8434 号点的横向距离。它仅说明本次造型改动，不用于定义人体标准。

| 样本 | 首轮颏点后退 | 本轮颏点后退 | 本轮张口内唇点间距 | 胸部对应点间距变化 |
|---|---:|---:|---:|---|
| F1 | 9.60 | 3.04 | 13.50 | 207.92 → 183.57 |
| M1 | 9.53 | 3.04 | 13.49 | 不适用 |
| F2 | 9.51 | 3.04 | 13.49 | 212.45 → 187.57 |
| M2 | 9.55 | 3.04 | 13.47 | 不适用 |

- 成人原始拟合数据保持不变。第一轮姿态尝试仅按横坐标选手臂，误选部分髋腿。改为同时约束模板纵向区域，校正下肢，加入量体复测。四例修订后的控制面与本次调整前的控制面比较，身高、腰围及臀围变化均小于 0.1 mm，按体积估重变化小于 0.01 kg。服装外廓另算。体积估重不代表真人体重精度。
- 美术版本保留完整的前后测量，见 `metadata.json` 的 `head_before_mm`、`head_after_mm`、`section_check`。相对原始组均值，主动拟合的五项头部指标最大差 4.70 mm，原面宽检查项最大差 1.76 mm，鼻尖至枕后最大差 10.46 mm。初始统计拟合的 0.051 mm 残差不适用于美术版本。已看过的测量项不再作为新的独立留出证据。
- 实机为 RTX 4060 Ti、Vulkan、每轴 2 倍超采样。8 份 GLB、每人 18 帧和 2 张合影共 146 帧通过[二进制与图像复核](../../crates/autographics-prototype/tools/human_m1/verify_revision.py)。8 人复位图均与各自的起始图逐像素相同。成人、年龄组合影以及 F1、C2 的原生窗口首帧通过。原入口重烘 F1 的 GLB 与首轮哈希相同。
- 桌面和手机宽度的本地浏览器检查通过。144 张新图、64 张原版单人图和 4 张 AI 图均可解码。两张合影另附链接。压缩包 `AGE-Human-M1-review2.zip` 含独立查看器、两版审阅所需图片及新版场景、模型和报告，共 107,801,637 字节。解压后年龄组合影重放 MAE 为 0。该包为本机复评材料，不能代表未来共享角色库的单人增量。

## 复现

先按[首轮记录](age-human-m1-results.md#复现)准备工作区的输入与 AGE 工具。在仓库根目录运行。年龄数据只需准备一次，工具拒绝覆盖已有目录。保留 `final/` 和 `comparison/refs/` 可复现本次并排对照。缺少已有 AI 图时仍可查看全部 AGE 实机镜头。

```powershell
$m = 'artifacts/age-human-m1'
$t = 'crates/autographics-prototype/tools/human_m1'
if (-not (Test-Path "$m/ages-v1")) { python -B docs/research/human_m1/age_cases.py }
python -B "$t/jaw_test.py" -v
python -B "$t/test_m1.py" -v
python -B "$t/revision.py" "$m/recheck"
if (Test-Path "$m/comparison/refs") { Copy-Item -LiteralPath "$m/comparison/refs" -Destination "$m/recheck/refs" -Recurse }
python -B "$t/verify_revision.py" "$m/recheck" --write
python -B "$t/review.py" "$m/recheck"
```

已有修订 02 目录时，`python -B "$t/verify_revision.py" "$m/revision2"` 只读复核。执行 `python -B "$t/pack_review.py" $m "$m/recheck.zip"` 可另建复评包，打包前需保留四套参考图和首轮成人实机图。解压后打开 `revision2/index.html` 或运行 `.\age-asset.exe view revision2/f1.age3d.at`。
