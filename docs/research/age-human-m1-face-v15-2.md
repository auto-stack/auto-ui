# AGE Human M1 · 面部 V15.2 眼周与皮肤换光

2026-12-17 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [眼球材质契约](../specs/auto-graphics/age-asset-cornea-v2.md) · [V15.1 同人拟合](age-human-m1-face-v15-1.md)

**结果与决定。** 已完成 F1、M1 四灯实机和同人静态回归。眼球能随光变化，鼻梁亮部较柔和，面颊细节基本保持。鼻颊和下睑并未在每个灯位都改善。原始回归暴露了已校色角色的眼周重复增益，现提供保留原眼周增益的开发选项。暂不更换默认人物和材质。

## 看图顺序

1. 本机打开[四灯复评](../../artifacts/age-human-m1/face-v15-2-lab/index.html)，先看完整造型与无发，再切换眼周、鼻颊及四种照明。[F1、M1 并排](../../artifacts/age-human-m1/face-v15-2-lab/portraits.png)和[M1 眼部局部](../../artifacts/age-human-m1/face-v15-2-lab/eyes-m1.png)是复评页截屏，单帧可从页面打开 AGE 原图。
2. 打开[六机位原始回归](../../artifacts/age-human-m1/face-v15-2-lab/paired/index.html)，切换 028 和 081。对比 V10、V15.1 和 V15.2 未经事后选择的结果。再打开[眼周校色开发复测](../../artifacts/age-human-m1/face-v15-2-lab/transfer/index.html)，优先核对 081 的 A03、B07。
3. 几何和视线不变，先看灰度结构、眼白与睑缘交界、鼻梁亮部、鼻翼附近的转折，再看表情。V14 的参考灰模只用于造型。未重新生图，近期选角与新图继续只做中国人形象。

## 实现与对照

[两份角色肤质配置](../../crates/autographics-prototype/tools/human_m1/face_v152.at)和[光学参数](../../crates/autographics-prototype/tools/human_m1/face_v152_eye.at)使用 Atom。构建入口为 [face_v152.bake](../../crates/autographics-prototype/tools/human_m1/face_v152.py)。同一套参数用于各灯位，未对截图做补光和调色。

| 层 | 数据与行为 | 主要限制 |
|---|---|---|
| 眼球 | AGE 导入、LOD 与原生着色器新增 `age_cornea_v2`。在专用 ORM 岛调节虹膜、角膜膜层、遮蔽与巩膜。光源移位时高光跟随。 | 默认关闭，常规 GLB 查看器无法复现私有着色语义。未修复原有眼球与睑缘内部交叠。 |
| 肤色 | 顶点色的附着范围跟随原有面部锚点。在 2K 反照率图上加强已有局部频率，保护口缝和睑缘。 | 单棚灯条件下不能识别真实反照率。对已校色对象另有跳过额外眼周提亮的选项。 |
| 表面法线 | 1.35 mm 体素均衡网格密度，以距离、法向一致性和切面距离做局部加权。每个法线旋转小于 7°，表情法线增量用同一旋转。 | 不改变鼻翼、眼眶和颊部的真实几何。原始 256² 毛孔法线图保持不变。 |
| 粗糙度与散射 | 原 1K ORM 上分区控制鼻梁、眉弓、颊部和下睑的反射宽度、薄度与散射强度。 | 仍用 AGE 局部光照近似，未采集同人多灯位反射真值。 |

V14 旧换光帧是 1024 × 768 特写。本次只复用环境，所有正面统计都采用固定的 1024² 机位，曝光 0.98。Vulkan、RTX 4060 Ti、2× SSAA。每人有发与无发各两版，每版棚灯 8 张，三向灯每种 2 张。另有肤色、法线、表面膜、眼球四个单项，每项四灯各一张。合计 144 帧，主体遮罩与对应原版一致。棚灯覆盖正面、35°、60°、侧面、全头、微笑、闭眼、转眼。32 张 V14 旧棚拍和 12 张旧同人画面在新程序下 PNG 逐字节一致。

着色以外，检查了位置、索引、眼球 UV、骨骼、动画和 13 个表情位置增量。GLB 在无发模式下增加 9,292 / 5,636 字节，有发模式下增加 8,480 / 6,784 字节。以上为 F1 / M1 相对增量。有发 GLB 总长仍为 100,771,188 / 97,703,188 字节。未重做 V14 的压缩分级包。

## 固定区域实测

[四灯原始记录](../../artifacts/age-human-m1/face-v15-2-lab/report.json)按双眼前壳 UV 与深度交点确定可见像素，并将边缘内缩。虹膜与眼白用保守环带近似。其他区域使用固定的镜像窗口。以下均为逐灯统计后等权平均的 8 位编码亮度，箭头表示 V14 → V15.2。

| 量 | F1 | M1 |
|---|---:|---:|
| 眼白亮度中位数 | 79.42 → 101.64 | 82.52 → 104.62 |
| 虹膜亮度中位数 | 33.12 → 44.56 | 32.89 → 43.57 |
| 鼻梁 P99 与中位值之差 | 13.20 → 12.09 | 11.86 → 11.03 |
| 下睑过渡 P95 | 20.09 → 16.84 | 9.00 → 9.10 |
| 眉弓过渡 P95 | 19.00 → 18.77 | 21.40 → 19.95 |
| 鼻颊过渡 P95 | 2.061 → 2.064 | 2.340 → 2.252 |
| 面颊带通细节标准差 | 1.126 → 1.176 | 1.204 → 1.209 |

过渡项取剖面相距 5 像素的绝对亮度差 P95。首轮过度压低毛孔振幅，棚灯下两人面颊细节约损失 18%，未采用。保留原法线图振幅并调整局部色素后，棚灯下 F1 为 1.26 → 1.28，M1 为 1.48 → 1.41。F1 棚灯鼻颊 2.72 → 2.41，但右光和掠射光仍有反向变化。最终版测量窗口无单通道达到 255 的像素。以上都不能代替人物观感评审。

[主灯移动实验](../../artifacts/age-human-m1/face-v15-2-lab/pilot-eye/glints.json)另拍 4 帧，仅移动主点灯 X 坐标，保留弱日光。两眼虹膜窗口内的亮度峰值在 F1 上各平移 18 px，M1 上各平移 19 px。闭眼对照仍有少量眼球颜色可见，睑缘遮挡与发丝分束留给后续工作。

## 真人回归与失败分析

沿用 [HSRD-100](https://huggingface.co/datasets/digitalrealitylab/HSRD-100)，Digital Reality Lab，[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)。只作本机技术验证，原件与派生人物留在本机。两名既有对象不代表目标人群。028 四机位、081 两机位，都是已见的中性脸采集。V15.1 与新方案固定同一几何、A05 校色、视线和拍摄设置。摄影照明未匹配，按六个面部窗口及六个机位等权，窗口局部相关使用 7 mm 零位移 ZNCC。

| 对照 | 灰度绝对差 | 局部相关 ↑ | 虹膜误差占脸宽 | 14 点误差占脸宽 |
|---|---:|---:|---:|---:|
| V10 无发 | 40.16 | 0.322 | 2.243% | 1.175% |
| V15.1 | 30.08 | 0.250 | 1.261% | 1.176% |
| V15.2 初测 | 30.01 | 0.246 | 1.168% | 1.194% |
| 追加眼周保护 | 29.78 | 0.261 | 1.192% | 1.193% |

[初测](../../artifacts/age-human-m1/face-v15-2-lab/paired/report.json)包括 18 张图。与 V15.1 比，面颊局部相关六机位均改善，鼻部四机位改善。028 的整体相关 0.280 → 0.297，081 从 0.190 降至 0.145。14 点和虹膜均来自图像检测器。几何不变，检测值仍会随材质改变。

1. [眼球与皮肤分开](../../artifacts/age-human-m1/face-v15-2-lab/diagnosis/report.json)另拍 12 帧。081 眼周在 V15.1、仅眼球、仅皮肤、合并后依次为 0.389、0.398、0.126、0.144。眼周统计包括睑缘、眼窝和皮肤，不能直接推断巩膜亮度。
2. [皮肤八种组合](../../artifacts/age-human-m1/face-v15-2-lab/layers/report.json)复用两个端点，增拍 36 帧。081 只改肤色为 0.188、只改法线为 0.410、只改粗糙度与散射为 0.373。三项全开后移除肤色可恢复至 0.377。A03 与 B07 的主要回退都与肤色处理有关。
3. [事后开发复测](../../artifacts/age-human-m1/face-v15-2-lab/transfer/report.json)另拍 6 帧。两名已校色对象均用 `bake(blob, k, preserve_orbit=True)` 跳过额外的眼周顶点提亮，保留其余参数。081 眼周回升至 0.410，028 为 0.570，略低于初测 0.580，高于 V15.1 的 0.565。此项根据已见结果提出，无法据此推断未见对象的改善幅度。整体相关仍低于 V10，14 点误差也未改善。

**下一步。** 先固定此处的两套校色条件，使用未见人物和可控多光位复核，再评发际线、颞部、下颌和动态接触。保留闭眼、M1 下睑、F1 掠射光和 081 眼周这些反例。

## 本机复现

从仓库根目录运行。先准备 [V15.1 对照目录](age-human-m1-face-v15-1.md)、V14 两套造型和棚灯、已有检测环境。原生复拍使用本次归档的 `face-v15-2-lab/runtime/age-asset.exe`。若重建本机程序，先在 `crates/autographics-prototype` 内运行 `cargo build --offline --locked --release --bin age-asset`。在独立研究副本首次建档时先运行 `face_v152_runtime.py --write`，再按下列顺序将各项 `--replay` 换成 `--write`，两个生成复评页的命令也加 `--write`。运行时、输入、配对报告均锁定哈希。不同构建或渲染环境需要独立记录和重新核验，不能覆盖本次对照。

```powershell
$t = 'crates/autographics-prototype/tools/human_m1'
python -B "$t/face_v152_runtime.py"
python -B "$t/face_v152_capture.py" --replay
python -B "$t/test_face_v152_eye.py" --glints
python -B "$t/face_v152_paired.py" --replay
python -B "$t/face_v152_diagnose.py" --replay
python -B "$t/face_v152_diagnose.py" --layers --replay
python -B "$t/face_v152_transfer.py" --replay
python -B "$t/face_v152_transfer_review.py"
python -B "$t/face_v152_review.py"
Push-Location -LiteralPath $t
try {
    $tests = (Get-ChildItem -File -Filter 'test_*.py').BaseName
    python -B -m unittest @tests jaw_test
} finally {
    Pop-Location
}
Push-Location -LiteralPath 'crates/autographics-prototype'
try {
    cargo test --offline --locked --lib -- --test-threads=2
} finally {
    Pop-Location
}
```

本机实测 279 项 Rust 库测试与 323 项数字人工具测试通过。主对照与诊断合计 220 帧，其中四灯角色 144、移动灯 4、同人初测 18、两组分项 12 与 36、事后复测 6。除移动灯实验外不计早期试拍。浏览器验证了角色、灯位、表情切换、局部放大及窄屏。研究目录不随源码提交。
