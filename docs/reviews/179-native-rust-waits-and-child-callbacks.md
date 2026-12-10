# AutoUI PLAN-179 r1 独立终审

- review_scope `final`
- verdict `pass`
- reviewer `/root/review179`
- reviewed_commit `e217f320c53079782d7d15fba889aa62ee30622f`
- worktree `C:/Users/zhaop/.codex/worktrees/ui-179/auto-ui`，分支 `codex/ui-179-native-rust-waits-callbacks`。复审开始与取证后均确认冻结 HEAD，工作树干净。
- r1 主合同读取 SHA256 `1b783eb98f8a4c2d2337cd7fe1ac96b6b4c746290a39e1a175c4bda369836a8b`。依赖与首次独立终审一致。AutoLang `76fc458a6ea1878ac38eb82c5bf8a42abe96ad25`，AutoDown `6cdc26304a4c5273a33fe8ab7b13cd5729fd8207`，AutoWeb `60ff12fbaaf1d86a3855f9db62eefcee2edc7c64`。

## 验收结果

- AC-01：真实合并 Route A 已完成的标量 API 具有前端 i32 的 wait wrapper，内部按真实生产者签名委派。Windows 和 Linux 的同一 Auto 源分别通过真实生成入口，提取原始生产者、等待委派和赋值，二者均编译并运行，输入 3 得 13。split 对照运行完整生成应用，核对真实请求顺序、成功 payload、HTTP 409 业务拒绝和坏响应通过既有 catch 分支阻止后续请求。已有非法等待发射控制不变。
- AC-02、SD-01：重复调用位分配发生在父消息合成完成之后。预留包含显式与推断父事件、父状态与 prop、store 别名、路由件及普通子件、可提升子件字段以及非 App 组件实际投影的 App 根状态。最终合并反例由 App-first 源同时触发隐式事件、自有字段和根字段预留。Windows 与 Linux 的完整 Rust 应用构建均通过，运行从两个按钮读取并派发真实生成消息，得到各自独立的 handler 与 state。嵌套面板保留隐式父消息 `FpNoteEditor__2`、自有 `fp_note_editor__3: i32` 和继承 `fp_note_editor__4: i32`，第二个编辑器持久字段为 `fp_note_editor__5: FpNoteEditor`，初始化与转发匹配。显式与隐式测试及单件原有控制保留。复核 SD-01 源 `docs/specs/runtime/component-and-store-instances.md` 与已审候选一致。
- AC-03：分别重新执行最终准备产物上的三条运行验证，两端均通过。合并和分离入口及碰撞场景已以实际生成物证明，复审未改动实施代码或 Spec。

## 记录

| 活动 | Windows | Linux |
|---|---:|---:|
| 嵌套碰撞的真实生成 | 3.045 s | 28.254 s |
| 生成应用准备编译 | 29.412 s | 127.807 s |
| 独立重放嵌套回调与状态 | 0.036 s | 0.120 s |
| 独立重放 split 状态、顺序及错误结果 | 0.227 s | 0.286 s |
| 合并标量真实生成 | 3.247 s | 21.425 s |
| 合并生产者与等待发射片段准备编译 | 0.234 s | 0.318 s |
| 独立重放合并标量结果 | 0.011 s | 0.115 s |

本次精确提交的 Linux 原生生成器组 76 过、2 项既有忽略，组墙钟 1.899 秒。第二次修复的 Windows 组 75 过、2 项既有忽略；第三次修复新增的嵌套字段用例由 Windows 完整生成应用的已编译运行路径覆盖。Windows 重复的统一准备队列已取消。独立重放的所有退出码为 0；路径 `independent-e217-runtime.log`、`inherited-linux/`、`targeted-windows/`。生成应用的测试工作区沿用已有锁与 Iced 补丁准备，编译耗时单列。

## 合入交接

AC-04 留给合入阶段，复核精确提交、证据与 Spec 并回填 OS-062。Notes 的完整 Windows/Wayland 应用回归、其他编译错误及干净安装依照 OS-062 自身合同分开验收。
