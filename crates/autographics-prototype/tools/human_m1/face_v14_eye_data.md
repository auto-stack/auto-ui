# V14 眼动试验与来源

[眼部审阅](../../../../artifacts/age-human-m1/face-v14-lab/eye/index.html) · [实机视频](../../../../artifacts/age-human-m1/face-v14-lab/eye/motion.mp4) · [映射前后位置](../../../../artifacts/age-human-m1/face-v14-lab/eye/trajectory.json) · [工程测量](../../../../artifacts/age-human-m1/face-v14-lab/eye/report.json)

**来源。** Raphael Menges 的 [GazeMining 1.0.2](https://doi.org/10.5281/zenodo.5031618) 采用 [CC0](https://creativecommons.org/publicdomain/zero/1.0/)。[公开数值转换](https://github.com/pajama-studio/gaze-studio/tree/37ef39cd1908e5d02eeb6c09234923354e9ce87a/public/datasets)给出 P01 左眼记录，Tobii 4C 标称 90 Hz，1024 × 768 视口。仅读取 JSON 数值的首 100,000 字节，核对散列后保留完整样本。未获取网页内容、刺激视频、眼部影像或声音。

**重定向。** 取 6.25 至 9.25 秒这段具有横向扫视的记录。3 秒内有 267 条有效数据，每秒 32 帧重采样。每个输出时刻由相邻样本线性插值，最大支撑间隔 47 毫秒。测量占 4 秒测试轨道的帧号 8–103，其余时间使用程序化过渡、回正及眨眼。最后一帧与中性首帧相同。

视口中心对应水平 3.2°、俯仰 0°，水平偏移每像素 0.012°，竖直方向取反。该设计把测得的运动方向和速度变化映射到 V13 的三个方向控制中。逐帧解算两个非负权重，余量留给中性姿态。两代无发模型使用同一测试时间轴，未改正式版 11.3 秒动作。

**复核。** 根据两眼前极和球心重建局部光轴，投向 1.30 m 的设计目标面，与映射目标的角位移比较。角误差仅反映程序转译与模型回读。原始记录只包含单眼屏幕位置，不能据此还原真实视距、双眼视差、眨眼或人物表情。

```powershell
$t = "crates/autographics-prototype/tools/human_m1"
python -B "$t/test_face_v14_eye.py"
python -B "$t/face_v14_eye_motion.py"
python -B "$t/face_v14_eye_movie.py"
python -B "$t/face_v14_eye_sweep.py"
python -B "$t/face_v14_eye_review.py"
```

在独立实验副本首次运行时，数值读取命令加 `--fetch`，随后三个命令按顺序加 `--write`。已有证据默认只读。
