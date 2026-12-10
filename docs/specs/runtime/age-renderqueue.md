# AGE RenderQueue 首版（PLAN-169）

## 运行范围

Windows x64 本机可用显式 direct 与独立 RenderHost。首个消费者是一个 ACE AV 应用，包含由已检查的具名消息驱动的 UI 按钮和一个带静态网格的 3D 区域。RenderClient 使用 AutoUI 的 CPU 布局、Iced 原语录制和现有共享帧槽。RenderHost 拥有 GPU、窗口和目标纹理，使用 AGE SurfaceRuntime 合成 UI 与 3D。应用进程负责命中、事件派发和 AV 状态。

当前窗口入口是 `auto-ui-runtime` 的 `age_renderqueue` example，由 `age-renderqueue` feature 启用。独立宿主接一条应用会话。所需按钮使用原有指针和焦点协议。AutoOS 桌面集成及全量图形能力由各自后续合同覆盖。

## 命令与资源

- Hello 中声明必需能力 `age/static-scene/1`。支持该能力的宿主用现有 HostCaps 回复。缺能力时拒绝 AGE 会话，客户端保留诊断。
- 首版 AGE 帧沿用 DisplayList 槽与 ACK，载荷 tag 4，追加一个 AGE scene 操作（tag 10）。原 UI 载荷 tag 2／3 保持原编码。AGE 操作携带逻辑视口、每表面的网格代次、可选的静态网格定义、实例矩阵和相机矩阵。
- 静态网格是有界的未贴图网格，包含位置、法线、三角索引和线性 RGBA。单帧至多一个 AGE scene，每个网格至多 1024 个顶点、4096 个索引。网格代次在表面内单调增加，新代次需先定义。帧可以继续引用该表面的已接受代次，重复同代次定义须内容相同。
- 宿主在推进前台帧前验证能力、视口、代次、相机／变换数值及网格索引。拒绝时保留上一完整帧和网格引用。AGE 客户端保留宿主当前前台槽，只使用另一槽提交。成功时 ACK 归还上一前台槽，拒绝时归还提交槽。客户端在确认登记成功后才省略网格定义。ACK 仅用于传输与帧准入，GPU 完成由设备单独确认。正常关窗经 Close／ExitRequest／回收应答，断连由现有会话泵发现。独立 RenderHost 等待 GPU 完成后记录目标回收数。

## 运行与取证

以仓库根目录为工作目录，先显式准备 debug 二进制。

```powershell
cargo build --locked -p auto-ui-runtime --features age-renderqueue --example age_renderqueue
```

同一个二进制可运行 `direct <camera.at> <证据目录>`、`host <私有管道名> <证据目录>` 和 `client <camera.at> <证据目录> <私有管道名>`。宿主与客户端使用同一独立管道名。样例与 Windows 验收脚本位于 `crates/autographics-auto-driver/tests/fixtures/plan169/`；脚本消费预先构建的二进制，在正常 Windows 桌面上投递真实鼠标输入。

脚本依赖 Python 和 Pillow。用同一个二进制、源文件和桌面环境执行对照，每个证据目录由脚本创建。

```powershell
$fixture = 'crates/autographics-auto-driver/tests/fixtures/plan169'
$exe = 'target/debug/examples/age_renderqueue.exe'
python "$fixture/verify_rq.py" run $exe "$fixture/camera.at" evidence/direct direct
python "$fixture/verify_rq.py" run $exe "$fixture/camera.at" evidence/rq rq
python "$fixture/verify_rq.py" compare evidence/direct evidence/rq
```

对照要求 AV 相机状态、归一化命令、3D 与整帧 GPU 目标及两张前台客户区截图一致。Windows 11 验收仅在测试窗口关闭 DWM 圆角，避免截图采样窗后桌面，客户区对照逐像素比较。断开输入回传和阻止相机重放是分别运行的负控。真实 Windows 验收结果、支持边界和证据版本记在 PLAN-169。
