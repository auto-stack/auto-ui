# AGE 2D Phase 15 设计文档：AutoLang 强类型 Native/FFI 句柄脚本 3.0、LSP 与 DAP (`Studio 8.5`)

> **文档状态**: Active (`Phase 15`)
> **对应路线**: `d:\autostack\auto-ui\docs\design\autographics\age-2d-godot-parity-roadmap.md` Phase 15
> **关联计划**: `auto-lang/PLAN-1387`, `auto-ui/PLAN-267`, `age-examples/PLAN-136..138`

---

## 1. 背景与目标

在 Phase 14 之前，AutoLang 2D 节点脚本主要采用无状态的字符串命令桥模式：`fn on_tick(ctx str) str`，每帧将节点上下文序列化为字符串输入，再解析返回的字符串命令列表执行。这种模式存在以下结构性限制：
1. **无强类型句柄与双向同步**：脚本无法直接读写 `Node2D` 变换、速度、状态键值、射线查询、协程定时挂起与粒子/特效触发，必须经过字符串拼接/拆解与固定 `HostScriptCmd` 解析。
2. **无跨帧状态与协程持久化**：AutoVM 单次调用结束后局部变量即释放，无法原生地维持 per-node 持久化变量或跨帧 `coro.wait` 恢复，也无法直接随存档槽（Save Slot）保存和恢复。
3. **缺少 IDE 工具链**：缺乏针对 2D Script 3.0 FFI 签名的标准 JSON-RPC LSP（诊断、补全、悬停文档）与基于真实 AutoVM `PausedRun` 的 DAP 调试器（断点、单步、调用栈与局部变量检查）。

Phase 15 引入 **Typed Native/FFI Handle Script 3.0** 与 **Studio 8.5 IDE 工作台**，彻底打通 AutoLang 与 `window2d` 运行时之间的零拷贝/低开销强类型通道，并为编辑器提供完整的 LSP/DAP 支持。

---

## 2. 核心设计条目 (`D-2D-53` .. `D-2D-57`)

### `D-2D-53`: AutoLang `age2d.script3` 强类型 FFI ABI（零破坏兼容 UI058）

- **位置**: `D:\autostack\auto-lang\crates\core\src\source\age_resources.rs`, `D:\autostack\auto-lang\crates\av-core\src\age_gfx.rs`
- **冻结红线**: 严禁修改 UI058 既有 17 个 `AGE_GFX_SERVICE_OPS` 的签名与计费规则（`query2d.segment = 8`, `query2d.sweep = 16`, 其余 `= 1`, `GFX_CALLBACK_CREDIT_BUDGET = 32`）。
- **新增能力标签**: `pub const CAP_AGE2D_SCRIPT3: &str = "age2d.script3";`
- **计费策略**: Script 3.0 新增算子（`node2d.*`, `vec2.*`, `state.*`, `phys2d.*`, `coro.*`, `fx2d.*`）在 `gfx_credit_cost(callee)` 中计费 `0`，使脚本可在每帧自由调用变换、向量、状态、物理与协程接口而不受限于 UI058 的 32 credit 预算。
- **主机符号白名单**: `age_gfx::is_host_symbol` 扩展支持 `node2d` / `vec2` / `state` / `phys2d` / `coro` / `fx2d` 前缀。
- **核心 FFI 算子组**:
  - **Node2D (`node2d.*`)**: `self_id`, `find(name)`, `get_x(id)`, `get_y(id)`, `set_pos(id, x, y)`, `move_by(id, dx, dy)`, `get_vx(id)`, `get_vy(id)`, `set_vel(id, vx, vy)`, `set_rot(id, rad)`, `get_hp(id)`, `set_hp(id, hp)`, `set_anim(id, clip)`, `set_visible(id, vis)`, `emit_signal(id, sig)`。
  - **Vec2 (`vec2.*`)**: `len(x, y)`, `dist(ax, ay, bx, by)`, `angle(dx, dy)`, `norm_x(x, y)`, `norm_y(x, y)`, `lerp(a, b, t)`, `clamp(v, lo, hi)`。
  - **Persistent State (`state.*`)**: `get_i32(id, key, def)`, `set_i32(id, key, val)`, `get_f32(id, key, def)`, `set_f32(id, key, val)`, `get_str(id, key, def)`, `set_str(id, key, val)`, `has(id, key)`, `remove(id, key)`。
  - **Physics 2D (`phys2d.*`)**: `raycast_hit(ox, oy, dx, dy, max_dist)`, `raycast_dist(ox, oy, dx, dy, max_dist)`, `overlap_circle_count(cx, cy, r)`, `nearest_tag_id(cx, cy, r, tag)`。
  - **Coroutine (`coro.*`)**: `wait_frames(id, tag, frames)`, `wait_sec(id, tag, sec)`, `stage(id, tag)`, `set_stage(id, tag, s)`, `is_ready(id, tag)`, `reset(id, tag)`。
  - **FX 2D (`fx2d.*`)**: `spawn_burst(x, y, preset, count)`, `camera_shake(amp, sec)`, `play_sfx(cue, vol)`, `flash_tint(id, hex_rgb, sec)`。

### `D-2D-54`: 同步 `AgeGfxHost` 桥接与 Per-Instance 状态/协程持久化

- **位置**: `crates/autographics-auto-driver/src/window2d/script3_host.rs`, `window2d/schema.rs`, `window2d/script_vm.rs`
- **Schema 扩展**: `NodeScriptBinding` 新增 `#[serde(default)] pub typed_ffi: bool`。当 `typed_ffi == true` 时，编译期自动挂载 `CAP_AGE2D_SCRIPT3` 能力标签并允许直接调用上述强类型 FFI 算子。
- **同步 `AgeGfxHost` 实现 (`Script3HostBridge`)**:
  - 持有一个线程局域/当前帧可变 World 视图（节点表、位置/速度/HP/动画/可见性、持久化 `Script3InstanceState` KV 表、协程挂起表 `CoroWaitState`、FX 延迟队列）。
  - 执行 `execute_with_age_gfx(&program, ...)` 时安装 `Script3HostBridge` 并在 `Drop` 或执行结束后通过 RAII guard 精确恢复/卸载，保证异常退出不污染全局 Host 槽位。
  - 每帧先推进所有激活协程的 `wait_frames` / `wait_sec` 计数器；脚本内通过 `coro.is_ready(id, tag)` / `coro.stage(id, tag)` 实现确定性多阶段行为树与状态机。
- **存档槽序列化**:
  - `Script3RuntimeState`（包含每个节点/脚本的 `i32`/`f32`/`str` 持久键值和协程 `(stage, remaining_frames, remaining_sec)`）完整序列化至 `window2d` Save Slot JSON 中，读档后无缝续跑脚本状态与协程进度。

### `D-2D-55`: 标准 JSON-RPC LSP (`age-2d-studio --lsp`)

- **位置**: `crates/autographics-auto-driver/src/studio2d/script_lsp.rs`, `src/bin/age-2d-studio.rs`
- **协议**: 标准 `Content-Length` + JSON-RPC 2.0 stdio LSP。
- **支持请求**:
  - `initialize` / `initialized` / `shutdown` / `exit`
  - `textDocument/didOpen`, `textDocument/didChange`, `textDocument/didClose`：实时调用 AutoLang 编译器（携带 `age2d.script3` 能力）并推送 `textDocument/publishDiagnostics`（准确行/列与错误信息）。
  - `textDocument/completion`：提供 `node2d.*` / `vec2.*` / `state.*` / `phys2d.*` / `coro.*` / `fx2d.*` 全量符号、参数签名与 AutoLang 关键字补全。
  - `textDocument/hover`：返回 FFI 算子的强类型签名、参数含义与持久化语义说明。

### `D-2D-56`: 基于 AutoVM `PausedRun` 的真实 DAP 调试器 (`age-2d-studio --dap`)

- **位置**: `crates/autographics-auto-driver/src/studio2d/script_dap.rs`, `src/bin/age-2d-studio.rs`
- **底层机制**:
  - 使用 `ProgramSnapshot::link` 与 `execute_program_steps_after_init` / `resume_program`（`ace-av-core` `PausedRun`）在 AutoVM 真实指令边界执行与挂起，同时在步进过程中挂载 `Script3HostBridge`。
- **支持 DAP 命令 (`Content-Length` JSON-RPC)**:
  - `initialize`, `launch` (`program`, `entry_fn`, `stopOnEntry`), `setBreakpoints`（按源码行号映射到字节码 PC / `DebugPosition`）, `configurationDone`, `threads`, `stackTrace`（读取 `DebugSnapshot.frames`）, `scopes`, `variables`（读取 `DebugSnapshot.locals` 与 `Script3State`）, `continue`, `next`, `stepIn`, `disconnect` / `terminate`。
  - 触发断点或 `stopOnEntry` 时主动发送 `stopped` event，终结时发送 `terminated` event。

### `D-2D-57`: `AGE Studio 8.5` Script IDE 工作台与无 Rust 运行时闭环

- **位置**: `crates/autographics-auto-driver/src/studio2d/{studio_ui.rs, workbench.rs, session.rs}`
- **视图扩展**: `StudioViewMode::ScriptIde`（主标签栏集成），左侧脚本树 + 节点绑定切换 (`typed_ffi`)，中央多行代码编辑与实时 LSP 诊断高亮 + 断点行切换，右侧显示 **DAP CallStack / Locals / Script3 Persistent State & Coroutine Inspector**。
- **调试控制条**: Build/Check、Set Breakpoint、Launch/Continue、Step Next、Restart，直接驱动内置 `ScriptDapSession` 对当前选中脚本单步排障。
- **零 Rust 验证闭环**: P15-A / P15-B / P15-C 全部使用纯 `.at` Script 3.0 驱动逻辑，覆盖 `.pck` 导出、Save/Load 持久化恢复、实机 `--lsp` / `--dap` stdio 协议端到端通讯与《风栖桃源》灯笼灵 AI 集成。
