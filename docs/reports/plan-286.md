# PLAN-286 交付报告 · M3 B09 Linux 图形、缩放与媒体设备

- **状态**：已合入并归档（2026-12-20）。Spark 侧可执行的检查全部执行；5 项缺口保持开放，见 §5。
- **实施提交**：`f1773881`（测试与锁条目）、`e04aabc0`（真窗探针）；计划记录 `4f98eb08`、评审 `5b22f275`；快进合入 `auto-ui` `master`，基线 `2533efae`。
- **独立复审**：[plan-286.md](../reviews/plan-286.md) — `PASS`（0 阻断项，6 条次要/琐碎发现）
- **规范增量**：无。SD-01 确认本案只验证 [rq-continuous-media.md](../specs/runtime/rq-continuous-media.md) 的既有合同，未改接口。

## 1. 基线与实际采用版本

| 仓库 | SHA | 用途 |
|---|---|---|
| `auto-ui` | `2533efae` → `5b22f275` | 实施仓 |
| `auto-lang` | `0d6835774` | 只读依赖专树 |
| `auto-web` | `10db13179a` | 只读依赖专树 |
| `auto-down` | `48cd962fbd` | 只读依赖专树 |

规划基线为 `auto-ui 8d42e2d4df`、`auto-lang 00145dec1b`。开工时 `auto-ui` 已到 `fc1a1622`（本案规划提交），合入前再前进两个 Plan 030 提交。

## 2. 交付内容

- **`crates/auto-ui-runtime/tests/plan286_scale_media_lifecycle.rs`**（4 例，默认特性 3 例，第 4 例需 `mpv-native`）：视口比例 1.0 与 2.0 下中文标签原点、按钮命中点、媒体图像矩形相等；逻辑坐标命中、设备坐标按逻辑解读不命中；媒体 12 拍 12 个不同身份、暂停保持末帧、切源只剩新源；坏帧被拒、关闭后重开代次重计；无 libmpv 时引擎返回 `NoLibrary`。
- **`crates/auto-ui-runtime/examples/plan286_scale_window.rs`**：自持 4 秒的真窗探针，写出实际缩放比例、重绘数、发布帧数与点击数。目标机复验可直接复用。
- **`Cargo.lock`**：补入 `ace-frontend-autoparser` 的路径包条目（10 行，无版本变更）。

## 3. 设备与渲染后端（V-01、V-02、V-03）

Spark：Xorg `nvidia_drv.so` 580.82.09，NVIDIA GB10，`HDMI-0 3840x2560@50Hz`，`Xft.dpi 192`。

| 后端 | 缩放 | 实际比例 | 窗口（px） | 重绘 / 发布帧（约 4s） | 载入的驱动库 |
|---|---|---|---|---|---|
| tiny-skia | 1.0 | 1 | 696×552 | 42 / 98 | 无（软件） |
| tiny-skia | 2.0 | 2 | 1336×972 | 14 / 98 | 无（软件） |
| wgpu | 1.0 | 1 | 696×552 | 130 / 107 | NVIDIA EGL/GLX 580.82.09 |
| wgpu | 2.0 | 2 | 1336×972 | 124 / 105 | NVIDIA EGL/GLX 580.82.09 |
| wgpu + lavapipe | 1.0 / 2.0 | 1 / 2 | — | 466 / 99、419 / 100 | `libvulkan_lvp`、`libLLVM`（软件 Vulkan） |

软件 tiny-skia 在 2 倍比例下约 3.5 fps，跟不上 24 fps 发布；硬件与软件 Vulkan 跟得上。探针的 `backend` 字段是请求值，硬件归属以进程载入库为证，未记录适配器名称。

## 4. 验证结果（变基后 `5b22f275`）

| 范围 | 结果 | 墙钟 |
|---|---|---|
| 计划原文命令，`auto-ui-runtime --features linux-x11` | 0/0（两目标均被门控） | 4.8s（含构建） |
| `auto-ui-tools --features linux-x11 --test media_player_component` | 1/1 | 27.9s（含构建） |
| `--features linux-x11,ace-bridge` | 2/0 | 18.3s（含构建） |
| 新用例，默认特性 | 3/3 | 0.288s / 0.014s / 0.101s |
| 新用例 + `mpv_engine` + `mpv_contract`，`mpv-widget` | 4 + 11 + 15，其中 17 例因无 libmpv 跳过 | 10.7s |
| 探针 `linux-x11` 构建 | 通过 | 8.9s |

## 5. 开放缺口（交 D06 / OS-108 能力表时单列）

1. **真实指针命中**：未向宿主发送测试键鼠，真窗 `clicks=0`，命中只有进程内证据。
2. **真实解码**：本机无 libmpv、ffmpeg，`mpv_contract` 的 17 例跳过，播放、停止、换源的真实解码未验。
3. **Spark Wayland**：本机无 weston、Xvfb 且无 sudo，未执行。
4. **V-04 Aunix**：本会话不可达。`plan116_av_package_media` 的 6 个 Windows 用例与 Aunix Wayland 两种窗口模式待 Windows 侧回验。
5. **字形栅格化**：生产端字形 run 在两档视口比例下同为逻辑坐标，设备分辨率下的像素未比对。

## 6. 顺带发现的原有问题（未在本案修改）

- `auto-ui` `Cargo.lock` 在 `fc1a1622` 缺 `ace-frontend-autoparser`，`--locked` 在 master 上任何构建前即失败。本案已补。
- 仅 `--features mpv-native` 时 `auto-ui-runtime` 库不编译：`mpv/contract.rs` 引用被 `mpv-widget` 门控的 `widget`，`mpv_engine`、`mpv_contract` 目标在其声明的 `required-features` 下不可构建。
- 默认特性（仅 `ui-iced`）的 winit 不含 X11，建窗即失败；Linux X11 必须启用 `linux-x11`。
- `GlyphInstance` 的注释称坐标为物理坐标，与生产端实际发出的逻辑坐标不一致。
