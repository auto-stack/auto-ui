# Linux ACE A2R 预编译整包应用与开发 Guest（PLAN-251 / B03）

> **状态**：已合入并实机验证（2026-12-17，[PLAN-251](../../plans/archive/251-m3-a2r-linux-app-package.md)）。
> **适用范围**：`x86_64-unknown-linux-gnu.2.42`（Aunix 26.05 + COSMIC / Wayland）；承接 [UI-249](linux-entry-and-packaging-decision.md) §3.2 决策。本页同时承载 **SD-01（预编译整包主路径）** 与 **SD-02（`ace_a2r_guest` 跨平台开发模块对照）**。

## 1. SD-01 · 预编译整包应用规范（生产主路径）

### 1.1 生成链与包布局

- 工具入口：`crates/auto-ui-tools/src/a2r_linux_pkg.rs` + `bin/emit_aunix_a2r_app` + `scripts/build_aunix_a2r_package.py` + `rust_ui.rs` 整包生成器（零 X11 依赖、`x86_64-unknown-linux-gnu` ELF64）。
- 目标机只读目录合同：
  - `bin/<app>`：自包含原生可执行文件，目标机无源码、无 `rustc`/Cargo 缓存、无运行期重编。
  - `share/applications/<app>.desktop`：桌面启动入口（支持 `--render-mode independent|rq`）。
  - `package-manifest.json`：记录 `app_id`、`source_sha256`、`elf_sha256`、`arch`、`abi`、`render_modes`、`services` 与规范源码清单（`CanonicalSourceManifest`）。
  - 外部发布凭据 `<app>.release.json`：交由 AutoOS（[PLAN-099 / B05](../../../../auto-os/docs/specs/release/linux-app-launch.md)）做安装态完整性核对。
- 运行期目录分离：可写状态仅落 `$XDG_CONFIG_HOME/autoos/<app_id>/`、`$XDG_DATA_HOME/autoos/<app_id>/` 与 `$XDG_RUNTIME_DIR/autoos-rq/`；包目录严格只读（实机已验 `chmod -R a-w`）。

### 1.2 实测样本与正反例行为

| 样本 / 用例 | 实测身份（ELF SHA-256） | Aunix 26.05 COSMIC/Wayland 实测结果 |
|---|---|---|
| `autonix-counter` | `b1bd69c77c1ea124f7785d6577ac2799aa2159f0e992c91a9a0b03607702583f` | 空 `HOME` + 只读包 + 无 Cargo/rustc：`independent`（`0 -> 1`，重开 `0`）与 `rq`（`0 -> 1` 点击、`1 -> 2` `ArrowUp`）均通过；`AUTO_UI_ENGINE=a2r` 下不触发动态重编；无显示环境退出码 `101` 明确失败 |
| `inc2`（`.Inc += 2` 控件对照） | `e5fc9cd55a4353b5a284f08a9bd332df404c1cbf4827b0b7f0f5ec725ec6470a` | `ArrowUp` 与点击 `+` 推进 `Counter: 0 -> Counter: 2`（区分于原版 `counter` +1） |
| `autonix-service-counter` | `cf8ff581ced8f5fb0c0bde6608559400d256cf76f7480617b1512a055924e8ba` | 无 `AUTO_SERVICE_URL` 时点击 `Refresh` 具名报错 `ERROR: a2r handler Fetch (a2r.call.2.v1) failed with status -1`（本地 `+` 仍可用）；`AUTO_SERVICE_URL=http://127.0.0.1:19290` 下实发 `GET /status -> 200` 更新界面为 `Service[svc-ok-200] #1` |

- 全组测试后 3 份包内 ELF SHA-256 逐字节不变（包目录零写入）。
- **校验与发布失败回滚（V-04/V-05）**：`emit-aunix-a2r-app verify` 对 10/10 变异件（源清单、ELF、架构、入口、服务、资源、跨清单、缺件）具名拒绝；`--inject-fail link|verify|promote` 回滚保持既有清单与 ELF SHA-256 不变，清理后再次构建恢复成功。

---

## 2. SD-02 · `ace_a2r_guest` 跨平台开发模块合同（对照轨道）

本节独立记录开发期动态模块宿主 `ace_a2r_guest`（[ace_a2r_guest.rs](../../../crates/auto-ui-runtime/src/ui/ace_a2r_guest.rs)）的跨平台可用范围、异常边界与副本生命周期（不替代 §1 整包交付）：

- **可用平台与产物格式**：解除原 `#[cfg(windows)]` 与 `.a2rmod.dll` 硬编码；Windows 使用 `.dll`，Linux（`x86_64-unknown-linux-gnu`）使用 `.a2rmod.so` + `.a2rmod.rs` + `.a2rmod.json`。
- **只读 `module_dir` 下实例副本生命周期**：Unix 环境下当 `module_dir` 只读时，实例 `dlopen` 副本不再写回包/模块目录，改为隔离写入 `$XDG_RUNTIME_DIR`（`v06_unix_uses_xdg_runtime_dir_when_module_dir_is_read_only` 于 Aunix 26.05 `plan251_linux_a2r_guest` 实机 `3/3` 通过），并在卸载时清理副本，保留包目录零写入。
- **拒绝与异常边界**：错收据、损坏收据、错目标平台、缺导出符号与相同入口不同依赖包在执行调度前具名拒绝并回收已装入状态（Windows `ace_a2r_guest` 8/8 + 1 ignored，`plan251_linux_a2r_guest` Windows 2/2 & Linux 3/3）。
