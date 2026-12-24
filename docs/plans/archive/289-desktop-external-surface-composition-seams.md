# PLAN-289: AutoOS 桌面外部表面合成接缝（Visibility / Scale / IMM IME / bm_shm 扩容 / live-surface）

> 状态：completed · 工作树：`D:\autostack\.worktree-auto-ui-plan-289` (`plan-289`)
> 设计文档：[Design 32](../../../auto-scape/docs/design/32-autoos-desktop-webview-composition.md)

## 目标

补齐 `ui-desktop` 与无窗 RQ 客户端之间承载外部网页像素合成（Phase 1：离屏 WebView2 + `bm_shm` 流式帧 + CDP 输入合成）所需的最小协议与宿主接缝，不改变既有 `media_poster` 与普通 ACE 应用行为。

## 变更范围

1. **线协议（追加式 + 能力位门控）**
   - `message.rs`：新增 `CAP_WINDOW_VISIBILITY = "window/visibility/1"`、`CAP_WINDOW_SCALE = "window/scale/1"`、`ControlMsg::Visibility { wid, visible }`（tag 21）、`ControlMsg::ScaleChanged { wid, scale }`（tag 22）。
   - `endpoint.rs`：`hello()` 宣告上述可选能力；`msg_name()` 注册；`BufferAlloc` 支持仅重分配 `bm_shm` 并重置 `bm_used_slots` / `bm_free_slots` / `bm_in_flight`。
   - `client_runtime.rs`：`BufferAlloc { shm: None, bm: Some(_) }` 动态重开位图共享内存段；转发 `Visibility` / `ScaleChanged`。
2. **流式外部表面（`live-surface://`）**
   - `media_poster.rs`：新增 `publish_encoded`（PNG/JPEG 内存解码）与 `live_key_for_frame`。
   - `projection.rs`：`AbstractView::Image` 支持 `live-surface://<key>`。
   - `headless.rs`：`ResourceCache` 对 `live:` 前缀键使用稳定原位位图槽位 `live-<sanitized>`，避免高频流式帧导致 LRU 抖动与重复上传。
3. **`Component` 桌面 hooks 与 `HeadlessFrameSource`**
   - `component.rs`：新增默认方法 `on_desktop_visibility`、`on_desktop_scale`、`on_desktop_viewport_size`、`on_desktop_raw_input`、`desktop_ime_request`。
   - `headless.rs`：接入上述回调，并在 `on_desktop_raw_input` / `drain_window_controls` 时同步 `desktop_ime_request()`（与 Iced `text_input` 仲裁）。
4. **`desktop_rq.rs` / `desktop_host.rs`**
   - `VirtualWindow` 增加 `last_visible_sent`、`last_scale_sent`、`bm_realloc_gen`、`content_origin()`、`fit_with_scale()` 与 `sync_bm_shm_for_size()`，在最小化/还原/全遮挡/露出时发 `Visibility`，在连接与 `Scale` 变化时发 `ScaleChanged`。
   - `desktop_host.rs` 接入 Win32 `win_ime`（镜像 `rqhost.rs`），按聚焦虚拟窗内容原点换算候选窗矩形并上行 IME 提交/组合串。

## 验收清单

- [x] `ControlMsg::Visibility`(21) 与 `ControlMsg::ScaleChanged`(22) 编解码 round-trip 通过。
- [x] `media_poster::publish_encoded` 与 `live_key_for_frame` 单测通过，既有 `media_poster` 无线与在册测试不变。
- [x] `HeadlessFrameSource` 正确转发 `Visibility` / `ScaleChanged` / `on_desktop_raw_input` / `desktop_ime_request`。
- [x] `desktop_rq` `VirtualWindow` 支持 `bm_shm` 扩容判定与可见性/缩放同步。
- [x] `cargo check -p auto-ui-runtime --features ace-bridge` 及目标单测通过，改动文件零新增警告。

## 验证结果

- `git diff crates/` 静态扫描：无 `dbg!` / `println!` / `eprintln!` / `TODO` / `FIXME` / `HACK` / `XXX`。
- `cargo check -p auto-ui-runtime --features ace-bridge`：exit 0，本计划改动的 9 个文件零新增警告。
- `auto-ui-runtime` 目标单测（`--test-threads=1`，共 28 项）：`28 passed; 0 failed`（2.46s）：
  - `desktop_protocol::message::tests`（含 `Visibility` / `ScaleChanged` round-trip）
  - `media_poster::tests`（含 `publish_encoded_and_live_key_lookup`）
  - `desktop_rq::tests`（含 `required_bm_slot_size_scales_and_caps`）
  - `p289_headless_desktop_hooks_and_live_surface_slot`
  - `rq_probe_t05_media_poster_frame_crosses_the_wire`（并发运行时被存量 `publish_read_update_and_clear::clear_all()` 竞态，`--test-threads=1` 稳定通过）
