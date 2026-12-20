# BREAKWATER · 潮汐站 07

使用 AGE 3D / agp 原生渲染管线的原创第一人称样例。清除五台失控的维修机器人，然后走到场地北端标有 07 的闸门。清场后 HUD 指示出口方向与距离。没有外部模型、贴图或采样音频，运行不需要浏览器或网络。字体为仓库内的 Fira Mono Medium，许可随包附上。

## 操作

| 操作 | 键位 |
|---|---|
| 开始或继续 | 单击窗口 |
| 移动、观察 | WASD、鼠标 |
| 奔跑、跳跃 | Shift、空格 |
| 发出能量脉冲、集中视野 | 左键、右键，均可按住 |
| 开关地面反射 | F |
| 暂停、重开、退出 | P、R、Esc |

能量会自动恢复。窗口失焦会暂停。无法初始化音频设备时可静音游玩。

## 构建

在 auto-ui 根目录用 PowerShell 执行。此处固定发布包的体积优化配置，使用本机 Rust 环境和 Cargo.lock。首次装依赖时需要可用的 Cargo 缓存或依赖源。

```powershell
Set-Location .\crates\autographics-prototype
$env:CARGO_PROFILE_RELEASE_DEBUG='0'
$env:CARGO_PROFILE_RELEASE_STRIP='symbols'
$env:CARGO_PROFILE_RELEASE_OPT_LEVEL='s'
cargo build --locked --release -j 1 --example breakwater
.\target\release\examples\breakwater.exe
```

## 无交互验证

```powershell
.\target\release\examples\breakwater.exe --capture wet.png --frames 240
.\target\release\examples\breakwater.exe --capture dry.png --dry --frames 240
.\target\release\examples\breakwater.exe --capture action.png --action
.\target\release\examples\breakwater.exe --window-test
cargo test --locked --lib hard_surface
cargo test --locked --release -j 1 --example breakwater --test wet_plane --test plan221_procedural_pbr -- --test-threads=1
```

`--capture` 输出 1600×900 的单帧 PNG，不启动音频。`--dry` 仅关闭动态平面反射和涟漪，保留湿路面材质、雨和其他光照。`--frames` 在首帧和截图后做固定机位的动画渲染测试，只推进视觉时钟。`--window-test` 以隐藏窗口提交暂停画面一帧后退出。

## 源码导览

- `visual.rs` 创建六个共享网格，一次烘焙 PBR 和文字图案。每帧保留静态批次，替换动态部分。
- `yard.rs` 同时定义场地、碰撞体、灯光、雨和命中火花。`skyline.rs` 生成周边工业设施。
- `models.rs` 用局部矩阵拼装机器人、手套和感应器，按动作状态更新各层。
- `game.rs` 负责输入、移速、遮挡、导航、命中、恢复、胜负和逻辑测试。
- `hud.rs` 使用 AGE 文字及矢量渲染器。`sound.rs` 用噪声、包络和滤波合成短音效。
- `main.rs` 负责 Windows 窗口、离屏路径和输入事件。样例的渲染扩展在引擎 `src/render3d` 下，可供其他 Rust 调用者复用。
