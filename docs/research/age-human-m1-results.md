# AGE 数字人 M1 灰模实机报告

2026-12-15 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [输入与署名](age-human-m1-sources.md) · [体型](age-human-m1-body.md) · [统计依据](age-human-m1-cn.md) · [头型](age-human-m1-head.md)

**本轮结论**　四个成年统计样本已从拟合、头身融合走通到 AGE 原生渲染和离线回放。保留连续 HM08 表面和 Anny 身份，将 FLAME 2023 Open 的面部运动转到该表面。侧脸仍有系统性偏差，用户尚未认可灰模。完整 FLAME Open 原生身份基也待实测。现阶段不替换旧版角色，不进入 M2。

**2026-12-15 用户评审更新**　首轮未获认可。用户指出男女面部区别小、体态不匀称、女性胸部间距过大、背部似驼背、张口下巴后缩及衣领模糊。下文保留原版数据。修订结果见[第二轮对照](age-human-m1-revision.md)。

## 验收材料

工作区根目录下的 `artifacts/age-human-m1/` 是本轮输出。该目录不纳入源代码，复现方法见下文。

| 入口 | 内容 |
|---|---|
| `final/index.html` | 先横向对照四人，再按人查 16 个角度与动作。点击图片看原始分辨率。目标尺寸和未参与拟合的误差分别显示。 |
| `final/team/lineup.png`、`side-by-side.png` | AGE 合影原帧、浏览器中四张侧脸并排的页面截图。 |
| `final/geometry.json`、`final/verification.json` | 控制面与接缝、姿态、渲染程序和 GLB 摘要、逐帧 PNG 摘要及差分。每个场景另有 AGE 原始 `report.json`。 |
| `control/f1/`、`bridge-check/f1/`、`final/f1/` | 原生 HM08 动作对照 13 帧、Open 直接接头 16 帧、连续表面转移动作 16 帧。 |
| `replay/`、`unpacked-replay/` | 从头重烘与解压包回读的两组原始 AGE 报告。 |
| `AGE-Human-M1.zip` | Windows x64 本地验收包，含查看器、六份静态 Atom、四个 GLB、审阅页、图像、报告、署名和操作说明。无原始模型库、Python 环境、候选人像或完整标准。 |

## 样本、测量和人工评审

四例取中国成年男女两个年龄组的公开汇总值。年龄只表示组中点。未依据此前待审核的五张人物候选图制作多视角或建模。网格上只做不透明的简化衣裤轮廓，使用无发灰模，保留标准 A 姿态。姿势、穿着及年龄外观均不代表最终美术设计。

| 样本 | 组别 | 目标身高 mm | GLB 高度 mm | 留出面宽偏差 mm | 留出鼻尖至枕后偏差 mm | 用户评审 |
|---|---|---:|---:|---:|---:|---|
| F1 | 女 20～24 | 1606 | 1604.97 | +4.53 | −7.83 | 整组未通过 |
| M1 | 男 20～24 | 1726 | 1725.03 | +7.05 | +17.79 | 整组未通过 |
| F2 | 女 40～44 | 1580 | 1579.52 | +4.17 | −10.23 | 整组未通过 |
| M2 | 男 40～44 | 1694 | 1693.05 | +7.24 | +15.07 | 整组未通过 |

- **身体。** 四组体型同时约束身高、质量估算、腰围和臀围。控制面的三项长度最大拟合残差为 0.956 mm，体积估重最大差 1.814 kg。成品 GLB 的 Y 跨度包含细分和平滑，不能直接照抄控制面数值。腰围按不同路径复测会相差 5.6～18.5 mm。
- **脸部。** 五项参与拟合的头部读数最大残差为 0.051 mm。未参与拟合的鼻尖至枕后距离，两名女性偏短、两名男性偏长。另用年龄匹配的 SizeChina 两组平均头模复测，眉间至枕后的偏差最高 15.61 mm。下一轮应预先定义独立的头部纵深约束和新留出组，避免把本表重新当调参目标又用于报分。
- **目视复核。** F1 和 F2 的颈部看起来偏短，M1 和 M2 的颅后轮廓偏长。男女组内相貌接近，缺少个体和年龄细节。标准姿势下肩臂僵直，F2 拟合触及局部边界。应同时看全身肩臂、腰胯和腿长，再查纯侧脸的鼻唇、下颌和颈部。张口时可见简化口腔，不能据此验收牙齿、舌头或说话效果。
- **后续评审记录。** 按样本、视角、具体可见问题、是否认可及日期记录用户意见。五张候选图的选角与这四个几何样本分别评审。任何自动检查都不会改写上表的人工结论。

## H1.7 头身和动作对照

1. [直接拼接](../../crates/autographics-prototype/tools/human_m1/hybrid.py)用 F1 测试。对齐 Open 5,023 点头模后拼接 96 和 33 点的颈部边界，生成 129 个连接三角面。细分后共 328,968 面。尽管边界闭合，正脸图仍能看见下颌和衣领之间挤压，眼睛和鼻孔也不自然，未选用。
2. [连续表面](../../crates/autographics-prototype/tools/human_m1/transfer.py)保留 Anny 身份。用配准空间三坐标和下颌响应为每个目标点找六个近邻，减轻上下唇互相影响。张口位移混合 70% Open 结果和 30% 本地口型，唇内缘再增加本地支持。双眼取供体眼球的刚体旋转。四维最近邻距离 P95 为 20.39～24.08 mm，包含动作响应，不能作为几何重建精度。
3. [接合检查](../../crates/autographics-prototype/tools/human_m1/fusion.py)在相同控制面比较颈部硬切绑定与连续权重。转头 30° 时，488 条过渡边的长度相对变化绝对值 P95 分别为 129%～437% 与 12.7%～14.9%。连续权重在张口并转头时为 14.6%～20.2%。颈区法线变化见每个姿态的 `normal_step_p95_deg`。相同位置的 UV 拆点未发现法线、权重或形变不一致。
4. **接触检查。** 内唇两标志点距离从 1.19～2.92 mm 变为 15.15～15.60 mm。眼睑边界对近似眼球的径向距离约 0.38～4.16 mm。这些是控制面抽样，不代表口唇完全闭合或眼部在所有姿态均无穿插。
5. **身份隔离。** [集成测试](../../crates/autographics-prototype/tools/human_m1/test_m1.py)在固定 F1 身体时将目标瞳距增加 1 mm，检查实测变化、头颈之外的点、原生张口与微笑位移及重新转移动作后的接缝。另拒绝损坏的头部、身体、动作缓存，失败的拟合，错误的 GLB 摘要和缺失的原包。完整 Open 身份验证的 6 项内存测试使用合成身份方向，原包实测步骤见[头部报告](age-human-m1-head.md)。

## H1.8 实机与回归

本机为 Windows x64、NVIDIA GeForce RTX 4060 Ti、Vulkan，使用本地 release 版 `age-asset`，每轴 2 倍超采样。四个角色使用同一套灯光和镜头参数。全身共用取景中心，头部只随身高和头位平移。

- 每人 880 × 1080，包含全身正面、45°、侧面、背面，头部正面、45°、侧面、后脑、俯视、仰视，以及转头、张口、组合、表情、眼动、复位。合影另取 2048 × 928 一帧，共 65 帧。所有主体均可见。
- [GLB 回读](../../crates/autographics-prototype/tools/human_m1/verify.py)每人 60,904 个渲染顶点、117,008 个三角面，2,270 个同位副本。权重和最大误差为 0。胸、头两个关节只演示颈部，三组形变位移线性独立。没有全身动作重定向。
- 以正脸为基准，眼动帧有 1,574～1,859 个像素的任一 RGB 通道差值大于 3。五类动作均有实际变化，4.8 秒复位与初始图逐像素相等。重新烘焙后几何报告、验证记录相同，65 帧最大基线 MAE 为 0。解压包再次渲染 65 帧，最大 MAE 仍为 0。原生隐藏窗口的合影与 F1 首帧均通过。没有测连续帧率或峰值显存。
- 离线页面在本机 Chrome 下实际解码 65 张图片，验证桌面和 390 像素宽度下的布局、切换、放大、键盘和关闭。原有五人场景的两帧基线 MAE 均为 0，Relay 混合实体场景通过。Rust 三个测试目标共 11 项通过。
- 验收包 41,372,187 字节。每人完整 GLB 约 9.69 MB，65 张 PNG 合计 27,044,029 字节。该包为独立检查保留完整几何和查看器，不能据此推算共享基网加角色系数的游戏包体。

## 复现

从仓库根目录执行。需要 Windows、Rust、可用的图形后端和[身体报告](age-human-m1-body.md)所列 Python 环境。首次准备可运行 `python -B docs/research/human_m1/setup_inputs.py --install` 并使用输出的 Python 解释器。全空目录安装尚未复验。本次使用已有缓存，核验后重烘。首次获取公开动作数据需要联网。输出目录和 ZIP 使用未占用的名称。

```powershell
$s = 'docs/research/human_m1'
$c = 'crates/autographics-prototype'
$t = "$c/tools/human_m1"
$m = 'artifacts/age-human-m1'
python -B "$s/setup_inputs.py" --check
python -B "$s/cn_check.py"
python -B "$s/body_model.py"
python -B "$s/body_fit.py"
python -B "$s/body_verify.py"
python -B "$s/head_fetch.py"
python -B "$s/head_demo.py"
python -B "$s/head.py"
python -B "$s/head_verify.py"
python -B "$s/head_open_test.py" -v
python -B "$t/test_m1.py" -v
cargo build --manifest-path "$c/Cargo.toml" --locked --release --bin age-asset -j 3
cargo test --manifest-path "$c/Cargo.toml" --locked --release -j 2 --test asset3d_hm08_order --test asset3d_identity --test asset3d_world -- --test-threads=1
python -B "$t/bake.py" "$m/review" --ssaa 2
python -B "$t/gallery.py" "$m/review"
python -B "$t/verify.py" "$m/review" --write
python -B "$t/package.py" "$m/review" "$m/review.zip"
python -B "$t/bake.py" "$m/review-replay" --baseline "$m/review" --ssaa 2
python -B "$t/bake.py" "$m/review-direct" --one f1 --bridge --ssaa 2
python -B "$t/bake.py" "$m/review-local" --one f1 --hm08 --ssaa 2
& "$c/target/release/age-asset.exe" view "$m/review/team.age3d.at" --smoke
```

正常检查已有包时，解压后打开 `index.html`，或在该目录运行 `.\age-asset.exe view f1.age3d.at`。Tab 切换镜头，左键旋转，滚轮缩放，空格暂停，R 还原，Esc 退出。仓库中的 `verify.py` 省略 `--write` 即可只读复核解压目录。不同设备的图像差异应另行度量。
