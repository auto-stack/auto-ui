# AGE 数字人 M1 · 图像关键点测量

2026-12-15 · [设计](../design/autographics/age-human-2-design.md) · [路线图](../design/autographics/age-human-2-roadmap.md) · [灰模复评](age-human-m1-revision.md) · [测量器](../../crates/autographics-prototype/tools/human_m1/face_observe.py) · [测试](../../crates/autographics-prototype/tools/human_m1/face_observe_test.py)

这一步只使用合成人物参考图与 AGE 截图，给同视角造型比较提供二维投影比例。五名待选角色没有参与。模型输出会受相机、光照、表情、透视和训练先验影响，不能作为真实毫米尺寸、人物身份或审美验收的依据。45° 画面只对测量流程做功能测试，不参与造型调参。

## 测量接口

调用方按单人完整头部分槽，再传入 `observe(rgb, view)`。输入为 `uint8`、形状 `(H,W,3)` 的 RGB 数组，接受非连续的 NumPy 视图。无需增加边框、缩放或色调变换。返回的字典可以直接经 JSON 保存。测量器不保存或上传输入图像。

- `view="face"` 接受估计偏航绝对值 ≤15°，`view="oblique"` 接受 >15° 且 ≤55°。这里的 `yaw_deg` 由面部变换矩阵 `atan2(M[0,2], M[2,2])` 换算，仅作角度筛查。它和引擎相机的世界角度可以不同。
- `view="profile"` 明确返回 `ok=False`、`reason="profile_requires_contour"`，交给独立侧面轮廓测量。全侧脸没有可见的双侧颊宽，不能用模型推测的远侧眼睛补齐。原始检测试验中，10 个侧脸均未得到两次有效测量。
- `ok=True` 时，`points` 坐标为分槽左上角起算的连续像素 `[x,y]`，向右、向下为正。转回整幅图时加上槽左上角的原图偏移量。后缀 `_l/_r` 表示画面左、右。用 `width_px` 保存两侧颊点的欧氏距离。所有 `features` 都除以这个距离。
- `ok=False` 时，`reason` 给出原因，`confidence=0`，`features` 和 `points` 为空。拟合方应跳过这项，不能把缺失量当作零。错误的输入格式、缺模型、版本不对或模型散列错误会抛出异常。

### 坐标和特征的对应关系

索引依据 [MediaPipe 的脸部连接表](https://github.com/google-ai-edge/mediapipe/blob/master/mediapipe/tasks/python/vision/face_landmarker.py)，固定使用下列 FaceMesh V2 点。眼轴取 `eye_r - eye_l` 的单位向量 `(dx,dy)`，向下垂轴为 `(-dy,dx)`。表中“垂距”是后一坐标减去前一坐标后在该垂轴上的投影。“宽”取两点在图像平面的欧氏距离。这样可消除平移、整体缩放与图像内滚转。斜视仍包含透视缩短和远侧遮挡效应。

| 输出 | 关键点来源 | 计算口径 |
|---|---|---|
| `width_px` | `cheek_l/r` 为 234、454 | 颊点宽，单位 px |
| `ipd` | `eye_l/r` 为 468、473 | 虹膜中心间距 |
| `eye_width` | `eye_outer_l/r` 为 33、263，`eye_inner_l/r` 为 133、362 | 两眼内外角距离均值 |
| `eye_open` | `eye_upper_l/r` 为 159、386，`eye_lower_l/r` 为 145、374 | 两眼上下睑垂距均值 |
| `brow_height` | `brow_l` 为 52、105 中点，`brow_r` 为 282、334 中点 | 两侧眉至虹膜中心垂距均值 |
| `nose_width` | `ala_l/r` 为 64、294 | 两侧鼻翼轮廓点宽 |
| `mouth_width` | `mouth_l/r` 为 61、291 | 两口角宽 |
| `lip_height` | `lip_top/bottom` 为 0、17 | 上下外唇垂距，张口时包含唇间隙 |
| `jaw_width`、`chin_width` | `jaw_l/r` 为 172、397，`chin_l/r` 为 149、378 | 下颌和颏区各自的轮廓点宽 |
| `eye_nose`、`eye_chin`、`nose_chin` | `eye_center` 为双虹膜中心中点，`nose_base` 为 2，`chin` 为 152 | 眼至鼻底、眼至颏下、鼻底至颏下垂距 |
| `eye_mouth` | `mouth_center` 为内唇 `lip_upper/lower` 的 13、14 中点 | 双眼中点至内唇中点垂距 |

另保留 `nose_root` 168 和 `nose_tip` 1，供检查鼻梁方向。各量指关键点代理值。特别是脸宽和下颌宽不等同于三维骨性标志点的测量。三个眼、鼻、颏垂距存在精确线性关系，拟合时需要避免重复计权。

### 可信度和拒收

模型按单帧 CPU 模式运行，最多检测两张脸，检测阈值和存在阈值均为 0.5。完整输入、四边各去掉 2.5%、各去掉 5% 的原数组子区域分别独立检测，不重采样。子区域测得的坐标先加回左上偏移量，再逐坐标取中位数。任一输入检出多张脸则拒收，少于两次有效检测、单侧尺寸过小、图像边界外的点导致有效检测不足、颊宽低于 80 px、视角不符、眼或五官排序异常也会拒收。

令 `scatter` 为每个有效区域的全部 32 个命名点相对中位结果的二维漂移长度第 95 百分位，除以颊宽。若超过 0.04 则拒收。通过后 `confidence = samples / 3 × exp(-scatter / 0.04)`，数值在 (0,1] 内，仅衡量不同裁切边界下的重复性。它无法排除所有测量都偏向同一张平均脸的系统误差。角度、80 px 和 4% 是本工具的筛选设置，不能推广为人体比例标准。

## 复核记录

读取 `artifacts/age-human-m1/revision2/` 的已有图像。成人参考图等分两行三列，各行按正、斜、侧判断。年龄参考图只读下半幅，等分四列。AGE 截图使用八个人物目录的 `face.png`、`oblique.png`、`profile.png`。

| 来源 | 接受数量 | 重复性分数 | 角度说明 |
|---|---:|---:|---|
| 成人参考正视 | 2/2 | 0.911–0.921 | 偏航接近零 |
| AGE 正视 | 8/8 | 0.895–0.930 | 偏航小于 1° |
| 成人参考斜视 | 2/2 | 0.894–0.906 | 偏航约 −24° 至 −26° |
| 年龄参考下排斜视 | 4/4 | 0.810–0.856 | 偏航约 +24° 至 +27° |
| AGE 斜视 | 8/8 | 0.615–0.799 | 偏航约 −34° 至 −39° |
| 成人参考和 AGE 侧视 | 0/10 | 不适用 | 10 个均转交轮廓测量 |

24 个可用分槽均三次检测成功。这些数量说明测量器可以运行，不能据此证明拟合准确。尤其是年龄参考和 AGE 斜视的偏航方向相反，且幅度不同，比较前需另行标定投影。完整单测还覆盖多人误入、错误视角、尺寸不足、模型散列错误、坐标变换不变性、连续测量一致性与读图前后字节一致性。

## 在独立目录复现

实测环境为 Windows x64、CPython 3.14.2、NumPy 2.5.1、Pillow 12.3.0、Matplotlib 3.11.0、certifi 2026.6.17。后四项在现有研究环境已安装。单独安装下面四个包，使用无窗口的 OpenCV，跳过音频等未调用的可选路径。这一最小环境只验证图片测量入口。

在仓库根目录的 PowerShell 执行以下步骤。已安装且校验正确的机器可以只运行最后的单测。安装命令使用 [MediaPipe](https://pypi.org/project/mediapipe/1.4.0/)、[OpenCV](https://pypi.org/project/opencv-contrib-python-headless/5.1.0.95/)、[absl-py](https://pypi.org/project/absl-py/2.5.1/) 和 [flatbuffers](https://pypi.org/project/flatbuffers/25.12.19/) 的 PyPI 发布文件散列。其他平台需要分别确认对应轮包。

```powershell
$deps = "artifacts/age-human-m1/vision-deps"
New-Item -ItemType Directory -Force -Path $deps | Out-Null
@'
mediapipe==1.4.0 --hash=sha256:584822d48995141ba4ee0611b710258dfbe06ec8e413ccbe0de52a903d20daef
opencv-contrib-python-headless==5.1.0.95 --hash=sha256:9d9c1f0592c70377d510d436ec246432177cb02f4eee1c6d09fc89661bb133a9
absl-py==2.5.1 --hash=sha256:721200f2f0e9960f2ca9dc3a2a706b201f5f75d812c158f059cbbe29eeafbdb8
flatbuffers==25.12.19 --hash=sha256:7634f50c427838bb021c2d66a3d1168e9d199b0607e6329399f04846d42e20b4
'@ | Set-Content -Encoding ascii "$deps/win64.txt"
python -m pip install --only-binary :all: --no-deps --require-hashes --target $deps --index-url https://pypi.org/simple -r "$deps/win64.txt"
if ($LASTEXITCODE) { throw "Wheel installation failed" }
$model = "$deps/face_landmarker.task"
Invoke-WebRequest -Uri "https://storage.googleapis.com/mediapipe-models/face_landmarker/face_landmarker/float16/1/face_landmarker.task" -OutFile $model
if ((Get-FileHash $model -Algorithm SHA256).Hash -ne "64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff") {
    throw "Unexpected Face Landmarker bundle"
}
python -B crates/autographics-prototype/tools/human_m1/face_observe_test.py -v
```

本轮 6 项单测均通过，无跳过。缺少 `revision2` 或模型时 4 项实图测试会跳过，不能算作完整验证。

| 本地复核文件 | SHA-256 |
|---|---|
| `vision-deps/mediapipe/tasks/c/libmediapipe.dll` | `ac9d4a1fd9869dfce2d66ccca5bb6f658c0b66421d75a9226d8364c28021af3d` |
| `vision-deps/cv2/cv2.pyd` | `fbade418f5d093a33172be3424f9f9b62393ef22d3d667919901db9a110ff88f` |
| `revision2/refs/adult-face.png` | `4839f82cccb5a15b6bdda6f49e894b68904fb443b478aeffb086d711d8c33557` |
| `revision2/refs/ages.png` | `0169f592447ef5cecbae195e1833b9bea65caf7363eb930975c1119049e809cd` |
| `revision2/verification.json` | `b41926286fc089511dce986a1c0c69cba410fb38da6b2b701af01c3be11e0a9b` |

[Google 的 Face Landmarker 说明](https://developers.google.com/edge/mediapipe/solutions/vision/face_landmarker) 链接的[模型卡](https://huggingface.co/litert-community/MediaPipe-FaceLandmarker) 标注 Apache-2.0，列出的包散列与这里的 Google Storage 固定版本一致。测量器首次使用前再次校验原包。依赖和模型只存放在研究目录，不进入运行时游戏包。今后随工具分发时应保留相关 LICENSE、NOTICE、上游署名和适用的第三方许可，尤其核对 OpenCV 轮包内附带组件。[MediaPipe 的隐私说明](https://pypi.org/project/mediapipe/1.4.0/) 区分设备上的输入处理与可能上报的性能、使用指标。该流程不把用户素材发送给云端推理服务。
