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

## 透明碰撞地面补件 T-08 复审

结论为 **`PASS`**。本次复审限于透明碰撞地面渲染增量及其与 PLAN-041 单 draw 的接口。跟随相机和固定子步的原复审结论继续有效。

| 仓库 | 审查候选 | 冻结实施基线 |
|---|---|---|
| `auto-ui` | `e2fae0da90d0074d1d47f0f64c375fb828964027` | `f514e8b3bdbf3bff113bfec49669ccf223998a06` |
| `auto-lang` | `ddff1387bcaa6c54528212526ed70d6bc0f1ffc0` | `26181b21aa9d26197a028664c8252d7d64dacf4a` |

两仓工作树干净，补丁的 `git diff --check` 通过。批准 `SD-W22-01` blob `79124b2d057a79aa50136dbb924b2ad5bee4e870` 和 `SD-W22-02` blob `5a55879297a8182627dd2c7c35fb7e8f5892aa86`。观察时 UI `master` 与冻结基线一致，Lang `master@144155c5d38f4c8008835ae02b29a7b9ec45b163` 仅在冻结基线上增加两份 PLAN-1327 文档。最新主线快进检查和 T-09 语言组执行仍是合入阶段的独立门槛。

### RGBA、深度与统计

普通混合管线使用 `ALPHA_BLENDING`，shader 的输出 alpha 由实例 alpha 乘上适用的贴图 alpha。实例 alpha 为零时，正常混合保持目标色和目标 alpha，透明管线也不写深度。候选只在这一条件下省略实例上传及绘制。正 alpha 的 `Normal` 和其他 blend mode 继续按原排序与管线绘制。呈报实例数使用实际排入 instance buffer 的索引计数。刚体、碰撞体、物理命令、同步绑定与图形作者数据保持原结构。[GPU 排入逻辑](../../crates/autographics-prototype/src/render3d/lighting_env.rs) · [深度与混合](../../crates/autographics-prototype/src/render3d/lighting_env.rs) · [Alpha shader](../../crates/autographics-prototype/src/render3d/lighting_env.wgsl)

### 播放器见证和回归

独立从已缓存的两个实物播放器见证验证，两个 `.json` 逐字节等同，SHA-256 均为 `bff78042435c37cf8e9f545dae5790fc5981ed44b50ba9c2f5ab5782f59e2c9f`。Tick 128 都含 257 个刚体、257 个碰撞体，包含地板及 256 个箱体。256 个箱体的 y 在 `[0.12493092, 0.124930985]` 米。最终高度方差约 `2.91e-16`，初始约 `0.06746`。两组的 PNG 不同。

| 地面 opacity | Draw calls | 提交实例 |
|---|---:|---:|
| `0.0` | 1 | 256 |
| `0.25` | 2 | 257 |

实物播放器原回放总耗时 8.540 秒。AGP 256 实例从碰撞到同步与重置控制通过，测试体 2.94 秒。W1 原材质与后处理 5/5，包含透明混合和深度排序。本轮只检查已产生的源码、收据和独立计算的见证数值，未占用测试槽或启动 Cargo，未修改两仓。
