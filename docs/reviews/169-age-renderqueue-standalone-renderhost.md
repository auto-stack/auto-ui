# AutoUI PLAN-169 r1 独立终审

2026-12-10，独立 Codex 复审上下文复查提交、协议恢复用例和最终 Windows 证据。前台录制由实施会话运行，复审上下文独立回读证据并重跑真实命名管道回归。

- `review_scope: final`，`outcome: pass`，AC-01～AC-05 关闭。
- 工作树 `C:/Users/zhaop/.codex/worktrees/plan-ui-169/auto-ui`，分支 `codex/plan-ui-169-dev`，基线 `76503825c2636b93ebe4986b26329a48da00bfd2`，`reviewed_commit: 39e39cb7761c937a4a6a9a4e04bd7afbc54d4a0e`。从 T-06 基线变基的三项提交经 range-diff 等价。其后修复提交为 `d3cc9e46`、`91d0589c` 和 Windows IPC 回归提交 `39e39cb7`。
- 批准合同为 PLAN-169 r1 §0～§8，任务标记归一化后的归档前合同 SHA-256 `3e2cc32500fae8383898030401e94d66cb93fa5d17fb238fae69440f42ec6c26`。规范 SD-01/02 的 Git blob 为 `372d63b7e35844597c8a338ef801865f1a8da8c7`。合并发布范围还包括 RQ 设计 §8.1 与路线 §5 的首版交付状态和链接。
- AutoLang `0f5dacd52f46430965dfacf5d70cb3ca94ac8076`，AutoWeb `589326fb5d5d3871f3836d250fa8c9f4de58c3f5`，AutoDown `8742af263cc61889338bf8cb739d874e0e86bdcb`。`Cargo.lock` blob `cda6dec0e40ad8ef3b0af7cd2576a4d6ab0adf01`。Rust `1.98.0`，Windows x64 debug，锁文件保持一致。合并基线已含 PLAN-165，原 AutoLang 基线缺该计划的材质字段，改用其已交付依赖提交复验。
- 前台二进制 SHA-256 `49ec88a8ccc19c52931c4f1288d0bd96f9abf3ad479046cbc7116f0c8a51f689`。样例源 SHA-256 `a565628dd6b12142c6ddd8c62579ec16072020a7682d5b84b4b6cf9145d9dc27`。完整前台重跑的清单 `landing-132210.json` SHA-256 `b991412a9d7601373e7b716fdbd2c5fefac75edfd854f70b21698939cb74082c`，证据摘要随计划保存。

| 验收 | 实际证据 |
|---|---|
| AC-01 | 读码核对 RenderClient、现有共享帧槽和握手、RqHost 会话泵及 SurfaceStore。协议用例验证旧载荷、错误索引／相机／代次、表面范围；Windows 命名管道注入未知载荷 tag、非法视口和缺 AGE 命令的内联帧，确认归还槽位、保留上一完整帧、网格重传和随后的仅引用更新。 |
| AC-02 | 用同源 direct、独立 RQ 和同管道重开进行真实鼠标点击。三条路径均恰好一次 AV 更新，相机、规范化命令、3D／整帧 GPU 目标和 700×560 客户区两姿态逐像素一致。3D 区各变化 11,766 像素。丢弃输入后状态保持，冻结相机回放后 AV 更新而 3D 画面变化 0 像素。 |
| AC-03 | RQ 主跑应用 PID 25368、宿主 PID 30724。客户端走 CPU 布局与投影，探针验证无可见窗口，宿主持有窗口与 GPU。两姿态主静态网格的上传计数均为 1，关窗／断连后目标为 0，同端点重开成功，旧网格代次由协议用例拒绝。 |
| AC-04 | 保留 T-01 typed AV direct 基准。旧 Iced 宿主的 UI 正控接受真实点击，AGE 对旧宿主具名拒绝 `age/static-scene/1`。53 项旧协议回归通过。SD-01/02 与已验的 Windows 独立宿主、帧槽、资源和现有兼容边界吻合。 |
| AC-05 | 本复审在独立上下文锁定提交、样本、依赖和证据，复跑命名管道负控，校验真实窗口收据、截图尺寸与哈希，独立回读耗时 0.027609 s，确认修复后可以进入合并。 |

首轮终审对 `09a841b8` 判 `needs_fix`。坏网格登记的传输 ACK 会被客户端当成准入，随后仅引用该网格的帧无法恢复。后续复核发现未知或缺失 tag 也可能不归还槽位。最终版本在协商 AGE 会话中用归还的槽位区分交换成功和拒绝，拒绝错误载荷时保留前台，并由真实 IPC 回归覆盖。通用传输信封和会话身份遵循现行协议边界。

| 实际运行 | 通过／过滤 | 用时（秒） |
|---|---|---|
| `cargo build --offline --locked -p auto-ui-runtime --features age-renderqueue --example age_renderqueue --test plan169_age_renderqueue -j 2` | 准备，debug 增量 | 14.375591 |
| `cargo test --offline --locked -p auto-ui-runtime --lib --no-run -j 2` | 准备，debug 增量 | 148.812509 |
| `old_list_still_uses_version_two_and_old_host_rejects_age` | 1／2 | 0.020591 |
| `validated_mesh_survives_bad_frames_and_is_scoped_to_surface` | 1／2 | 0.011409 |
| `rejected_shared_registration_returns_credit_and_is_retried` | 1／2，独立复跑 1／2 | 0.169053，独立复跑 0.086077 |
| `desktop_protocol::{message,shm,codec,endpoint,rqhost}::tests` | 19／1052、4／1067、5／1066、15／1056、10／1061 | 0.320754、0.073588、0.077129、0.077520、0.875516 |
| Windows direct／RQ／同管道重开 | 3／0 | 1.835041／1.871694／1.993042 |
| 丢输入／冻结相机／客户端断连 | 3／0 | 2.157929／1.908664／1.257350 |
| 旧 Iced UI／旧宿主拒 AGE | 2／0 | 1.071810／0.445269 |
| 两次整客户区对照 | 2／0 | 0.133948／0.135215 |

用例用时包括进程启动、测试及退出，发现与清理阶段未单独计时。构建及本机占用检查独立于用例计时。较早两次前台运行分别因前台焦点变化（同管道重开，2.086695 s）和真实点击未产生 AV 更新（冻结相机，6.946701 s）未通过，均完成资源回收。第三次全量重跑通过，使用同一二进制、源码、精确图像比对和真实点击。采样只对自有的测试窗口关闭 DWM 圆角。

待 AC-06 核对 master 落位与规范源，更新设计、路线和索引，归档并清理。见 [合同与交付记录](../plans/archive/169-age-renderqueue-standalone-renderhost.md) · [正式规范](../specs/runtime/age-renderqueue.md)。
