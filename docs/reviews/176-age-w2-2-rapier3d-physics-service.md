# PLAN-176 r1 独立复审

`review_scope: final`。独立只读复审由 `plan175_review` 完成。两仓分支均为 `codex/ui-176-rapier-physics`，同组工作树位于 `C:/Users/zhaop/.codex/worktrees/ui-176/`。

结论为 **`PASS`**。首轮复审的两个 P1 已关闭，AC-06 独立复审通过。交付依照后续 T-09/T-10 完成。

| 仓库 | 审查候选 | 基线 |
|---|---|---|
| `auto-ui` | `50275366c8690e108e54cc8af1facf5bd6506f68` | `f514e8b3bdbf3bff113bfec49669ccf223998a06` |
| `auto-lang` | `ddff1387bcaa6c54528212526ed70d6bc0f1ffc0` | `26181b21aa9d26197a028664c8252d7d64dacf4a` |

两仓工作树干净。批准 `SD-W22-01` Git blob `e1af2e79e8bf7f5207a953fcd9fd78f8b81d7293` 与 `SD-W22-02` Git blob `5a55879297a8182627dd2c7c35fb7e8f5892aa86` 落盘。

## AC-04 跟随目标保持物理位置与作者偏移

投影保存作者偏移，物理同步将偏移加到目标刚体位置。控制器继承保留插值状态。独立通过冻结 debug 播放器复跑首轮 `follow-authored` 场景。`.Move` 将身体移至 `x=3`，下一步相机目标保持 `x=3.5`。新测试连续两步检查同一条件。[偏移投影](../../crates/autographics-auto-driver/src/lighting_env_scene.rs) · [相机同步](../../crates/autographics-auto-driver/src/lighting_env_scene/physics.rs) · [测试](../../crates/autographics-auto-driver/tests/plan176_w2_2.rs)

## AC-02 / AC-04 固定子步事件、发布和回滚

每个子步先对本 Tick 的事件排序再派发，处理器导致的作者变换在下一子步前应用。宿主在整次调用末尾发布一次 GPU 帧。Rapier 检查点、AV 全局堆事务和暂存的作者变换共同覆盖整次调用。后续子步或最终发布拒绝时，宿主保留上一有效状态。两次重复用负宽度触发 `physics.substep`，均保留先前物理数据、发布代次和 AV 颜色。[子步事务](../../crates/autographics-prototype/src/physics3d/world.rs) · [宿主派发和提交](../../crates/autographics-auto-driver/src/lighting_env_scene/physics.rs) · [回归及回滚用例](../../crates/autographics-auto-driver/tests/plan176_w2_2.rs)

独立复跑原 `authored-trigger` 场景。四次 `--step 0.13333334` 与三十二次 `--step 0.016666667` 都在 Tick 28 进入触发器，Tick 32 的触发器位置均为 `x=1`。最终 PNG、物理 JSON 与相机 JSON 各自逐字节相等。PNG SHA-256 为 `fed61b0cee57268d9eb7c3472c65cde9462d33bfb4f3fa8856da4814132586e7`。首轮复审中，移动后的相机在下一步退回 `x=1.5`。触发器在第 32 Tick 的分组步进位置为 `0.1`，单步位置为 `1.0`。两份最小源已纳入驱动回归用例。

## 正控与后续合流门

直接执行已构建的测试二进制。AGP 8/8（2.46 秒）、Driver 4/4（4.09 秒，含本次两案和重复失败回滚）、AV 2/2（0.22 秒）。修订后的 `SD-W22-01` 准确写明逐子步事件、每调用单帧提交和跟随偏移；Lang 消息、类型与声明合同沿用已审 blob。本轮未启动 Cargo 或统一回归，未修改两仓。

T-09 `cargo t ace-source ace-av` 仍属合流门，组选取配置 SHA-256 `13ca423842d8d3e660dc93a21c093c6f556ea0a0476c74009fe3c429c8b87564`。当前复审无剩余阻断项。
