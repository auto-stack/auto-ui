//! PLAN-030 T-03 —— 壳 outproc 客户端装配（`--autodesk-shell`）。
//!
//! **形态**：B 程序主体 client 侧——单连接双表面（background[壁纸上/
//! 窗口下全屏] + chrome[置顶任务栏带]），Hello 尾段声明（v1.11）；
//! 渲染 = queue 臂内联帧（FrameReady 携 DrawList——纯内存 compose，
//! 免 shm 协商）；投影下行 = ShellProjectionPush/ShellClockTick/
//! ShellCursorMove 消费（typed 载体 child 侧 lowering）；命令上行 =
//! `__desktop_cmd` 读走（c4 语义 child 化）→ `ControlMsg::DesktopBus`。
//!
//! **面装载**：v1 双常驻面经 `shell_source()` 解释装载（pack 解析序与
//! in-proc 轨同源：override → AUTO_SHELL_PACK → 兄弟 auto-os → 硬编码
//! → 内嵌 pin 快照）。a2r 编译面轨（027 五件词汇门产物）为同契约替换
//! 点——AppProjector 接缝即投影器面（编译轨换编译投影器同形，§5.1 D7
//! 定案注记）。
//!
//! **生命周期**：宿主看门兵持有 respawn 权（死亡 → 宿主退避重启 + 全量
//! 重推）；child 侧不设 host 重连（EOF = 退出，恢复归宿主臂——与
//! ReconnectPolicy 30s 自愈不对称的显式取舍，I5 桌面不炸）。

use crate::ui::desktop_protocol::broker::{self, RequestedRender};
use crate::ui::desktop_protocol::codec::Reader;
use crate::ui::desktop_protocol::endpoint::FrameSource;
use crate::ui::desktop_protocol::message::{
    shell_face, surface_role, ControlMsg, FrameMode, FrameMsg, HandshakeMsg, InputMsg, ProtocolMsg,
    SurfaceDecl,
};
use crate::ui::desktop_protocol::native_projector::RqProjector;
use crate::ui::desktop_protocol::transport;
use crate::ui::desktop_protocol::PROTOCOL_VERSION;
use crate::ui::shell_projection::{
    shell_event_name, DashboardSnapshot, DesktopSurfaceSnapshot, LauncherSnapshot, NotesSnapshot,
    ShellProjection, ShellWrite, SwitcherSnapshot,
};
use std::collections::BTreeMap;

/// 壳几何（spawn 注入 `AUTO_SHELL_GEOM=<W>x<H>x<BAND>`；e2e 同形）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellGeometry {
    pub viewport_w: f32,
    pub viewport_h: f32,
    /// 任务栏带高（chrome 表面高——D1 定案：带矩形非全屏）。
    pub band_h: f32,
}

impl ShellGeometry {
    /// "1280x800x48" 解析（坏值 None——调用方走缺省）。
    pub fn parse(s: &str) -> Option<Self> {
        let mut it = s.split('x');
        let w: f32 = it.next()?.parse().ok()?;
        let h: f32 = it.next()?.parse().ok()?;
        let band: f32 = it.next()?.parse().ok()?;
        if w <= 0.0 || h <= 0.0 || band <= 0.0 || band >= h {
            return None;
        }
        Some(Self {
            viewport_w: w,
            viewport_h: h,
            band_h: band,
        })
    }

    pub fn encode(&self) -> String {
        format!("{}x{}x{}", self.viewport_w, self.viewport_h, self.band_h)
    }

    pub fn from_env() -> Option<Self> {
        std::env::var("AUTO_SHELL_GEOM")
            .ok()
            .as_deref()
            .and_then(Self::parse)
    }

    pub fn fallback() -> Self {
        Self {
            viewport_w: 1280.0,
            viewport_h: 800.0,
            band_h: 48.0,
        }
    }
}

/// 编译组件的外部写态面（PLAN-036 D8——codegen 生成实现；解释臂
/// `DynamicComponent` 桥接既有 write_state/call_handler，两臂同体）。
pub trait ShellStateAccess {
    /// 标量写（`__wm_*`/`__desktop_*` 家族；返回 false = 组件无此键）。
    fn shell_write(&mut self, key: &str, value: auto_val::Value) -> bool;
    /// 数组写（平行列表家族）。
    fn shell_write_vec(&mut self, key: &str, values: Vec<auto_val::Value>) -> bool;
    /// 召唤事件（宿主写状态不触发 handler——随快照显式携带，027 语义；
    /// 编译组件 = 事件名 → Msg variant `on()` 派发）。
    fn shell_dispatch(&mut self, event: &str);
    /// 读字符串态（`__desktop_cmd` 读走面）。
    fn shell_read_str(&self, key: &str) -> Option<String>;
    /// 键盘 bind 路由（PLAN-036 T-07 D5——规范键名 → 组件 Msg 派发；
    /// 返回 false = 组件无此 bind。解释臂 = key_bindings 表 →
    /// call_handler；编译臂 = codegen key_message 直派[launcher 记债]）。
    fn shell_key(&mut self, _key: &str) -> bool {
        false
    }
}

/// 壳面装配接缝（PLAN-036 D8）：`ShellFaces` 消费面的 trait 化——
/// 解释臂（`FaceProjector<DynamicComponent>`）与编译臂（a2r 生成组件
/// 经 `FaceProjector<C>`）同接口互换（SC:10-14 替换点注记的落地）。
pub trait ShellSurface {
    /// 投影 writes 应用（`interpreted_writes()` lowering 落点——叶面
    /// 保形：bool → "1"/"" 已在宿主侧 lowering 完成，wire 上是 bool）。
    fn apply_writes(&mut self, writes: Vec<ShellWrite>);
    /// 召唤事件（`ShellEvent` 名——child 侧消费单点）。
    fn dispatch_event(&mut self, name: &str);
    /// 标量写（时钟/光标低频面）。
    fn write_scalar(&mut self, key: &str, value: &str);
    /// 读字符串态（`__desktop_cmd` 读走——c4 语义：读 + 清空配对）。
    fn read_state_str(&self, key: &str) -> Option<String>;
    /// 清字符串态（读走配对清空）。
    fn clear_state_str(&mut self, key: &str);
    /// 输入路由（坐标已由宿主平移为面局部系）。
    fn on_input(&mut self, input: &InputMsg);
    /// 视口变更（宿主 `Resize` 下行——面按新尺寸重排；缺省不动）。
    fn resize(&mut self, _width: f32, _height: f32) {}
    /// 渲染一面（queue 臂 DrawList）。
    fn render_frame(&mut self) -> Option<crate::ui::desktop_protocol::message::DrawList>;
    fn revision(&self) -> u64;
    fn popover_start(&self) -> Option<usize> {
        None
    }
    fn bump_revision(&mut self);
    /// 面命中区矩形快照（e2e 点击钩子消费）。
    fn hit_rects(&self) -> Vec<crate::ui::desktop_protocol::message::WRect>;
    /// 键盘 bind 路由（PLAN-036 T-07 D5：VK → 规范名 → 组件 bind 表
    /// 派发；返回 true = 消费[revision 由调用方前进]）。
    fn dispatch_key(&mut self, vk: u32, modifiers: u8) -> bool;
    /// 自主聚焦首输入槽（D5：`__focus_input` 的 child 等价）。
    fn focus_input(&mut self) -> bool;
}

/// Windows VK → .at bind 规范键名（launcher bind 表词汇：方向/Enter/
/// Tab/Space/Esc；Ctrl 组合键宿主热键表保留[D5 边界]——裸键Only）。
pub fn vk_to_bind_name(vk: u32) -> Option<&'static str> {
    Some(match vk {
        0x25 => "ArrowLeft",
        0x26 => "ArrowUp",
        0x27 => "ArrowRight",
        0x28 => "ArrowDown",
        0x0D => "Enter",
        0x09 => "Tab",
        0x20 => " ",
        0x1B => "Escape",
        _ => return None,
    })
}

/// 泛型面装配（D8）：`RqProjector<C>` + `ShellStateAccess` →
/// `ShellSurface`——投影器提供渲染/命中/输入/revision，状态访问 trait
/// 提供写态/事件/读走（解释/编译两臂的同一适配体）。
pub struct FaceProjector<C: crate::ui::component::Component + ShellStateAccess> {
    inner: RqProjector<C>,
}

impl<C: crate::ui::component::Component + ShellStateAccess> FaceProjector<C> {
    pub fn new(component: C, width: f32, height: f32) -> Self {
        Self {
            inner: RqProjector::new(component, width, height),
        }
    }

    /// 029 覆盖门（装载期过门——027 五件 Covered 前提）。
    pub fn ensure_covered(&self) -> Result<(), String> {
        self.inner.ensure_covered()
    }

    pub fn component_mut(&mut self) -> &mut C {
        self.inner.component_mut()
    }
}

impl<C: crate::ui::component::Component + ShellStateAccess> ShellSurface for FaceProjector<C> {
    fn apply_writes(&mut self, writes: Vec<ShellWrite>) {
        for w in writes {
            match w {
                ShellWrite::Scalar(k, v) => {
                    let _ = self.inner.component_mut().shell_write(&k, v);
                }
                ShellWrite::Array(k, vs) => {
                    let _ = self.inner.component_mut().shell_write_vec(&k, vs);
                }
            }
        }
    }

    fn dispatch_event(&mut self, name: &str) {
        self.inner.component_mut().shell_dispatch(name);
    }

    fn write_scalar(&mut self, key: &str, value: &str) {
        let _ = self
            .inner
            .component_mut()
            .shell_write(key, auto_val::Value::str(value));
    }

    fn read_state_str(&self, key: &str) -> Option<String> {
        self.inner.component().shell_read_str(key)
    }

    fn clear_state_str(&mut self, key: &str) {
        let _ = self
            .inner
            .component_mut()
            .shell_write(key, auto_val::Value::str(""));
    }

    fn on_input(&mut self, input: &InputMsg) {
        self.inner.on_input(input);
    }

    fn resize(&mut self, width: f32, height: f32) {
        super::endpoint::FrameSource::on_control(
            &mut self.inner,
            &crate::ui::desktop_protocol::message::ControlMsg::Resize {
                wid: 0,
                width,
                height,
            },
        );
    }

    fn render_frame(&mut self) -> Option<crate::ui::desktop_protocol::message::DrawList> {
        Some(self.inner.render_frame())
    }

    fn popover_start(&self) -> Option<usize> {
        self.inner.popover_start
    }

    fn revision(&self) -> u64 {
        self.inner.revision()
    }

    fn bump_revision(&mut self) {
        self.inner.bump_revision();
    }

    fn hit_rects(&self) -> Vec<crate::ui::desktop_protocol::message::WRect> {
        self.inner.hit_rects()
    }

    fn dispatch_key(&mut self, vk: u32, modifiers: u8) -> bool {
        let Some(name) = vk_to_bind_name(vk) else {
            return false;
        };
        if modifiers != 0 {
            // Ctrl/Shift/Alt 组合 = 宿主热键域（D5 边界）——child 不消费。
            return false;
        }
        self.inner.component_mut().shell_key(name)
    }

    fn focus_input(&mut self) -> bool {
        self.inner.focus_first_input()
    }
}

/// 壳面会话（face → ShellSurface；编译轨装配点五面预给）。
pub struct ShellFaces {
    faces: BTreeMap<u8, Box<dyn ShellSurface>>,
    geometry: ShellGeometry,
}

impl ShellFaces {
    /// 编译装配（PLAN-036 D8）：外部供面（a2r 生成 crate 的
    /// `mount_face` 工厂产物——crates/auto cmd_autodesk 装配点注入；
    /// T-04 起五面全给，overlay 预装免懒装）。面已由工厂
    /// ensure_covered 过门。
    pub fn from_faces(geometry: ShellGeometry, faces: Vec<(u8, Box<dyn ShellSurface>)>) -> Self {
        let mut map = BTreeMap::new();
        for (face, surface) in faces {
            map.insert(face, surface);
        }
        Self {
            faces: map,
            geometry,
        }
    }

    fn ensure_overlay(&mut self, face: u8) -> bool {
        self.faces.contains_key(&face)
    }

    pub fn geometry(&self) -> ShellGeometry {
        self.geometry
    }

    /// PLAN-036 T-07：空会话构造（launcher 单面 exe 入口）。
    pub fn empty(geometry: ShellGeometry) -> Self {
        Self {
            faces: BTreeMap::new(),
            geometry,
        }
    }

    /// 公共装载面（ensure_overlay 包装——launcher 入口单面装配）。
    pub fn mount_overlay(&mut self, face: u8) -> bool {
        self.ensure_overlay(face)
    }

    fn projector_mut(&mut self, face: u8) -> Option<&mut dyn ShellSurface> {
        match self.faces.get_mut(&face) {
            Some(b) => Some(&mut **b),
            None => None,
        }
    }

    /// 投影下行消费：typed 载体 wire 解码 → interpreted_writes child 侧
    /// lowering（叶面保形单点：bool → "1"/"" 在 lowering，wire 上是 bool）。
    /// 返回 true = 状态变化（revision 前进）。
    /// PLAN-036 T-04：SWITCHER/NOTIFICATION_CENTER 两臂激活（懒装 +
    /// 写集 + 召唤/键盘事件派发——D6）。
    pub fn apply_projection(&mut self, face: u8, payload: &[u8]) -> bool {
        match face {
            shell_face::SHELL => {
                let mut r = Reader::new(payload);
                let Ok(proj) = ShellProjection::wire_decode(&mut r) else {
                    return false;
                };
                let Some(p) = self.projector_mut(face) else {
                    return false;
                };
                p.apply_writes(proj.interpreted_writes());
                if std::env::var("AUTO030_TRACE").is_ok() {
                    eprintln!(
                        "[p030-child] applied shell proj: proj.wins={}",
                        proj.wins.len()
                    );
                }
                p.bump_revision();
                true
            }
            shell_face::DESKTOP_SURFACE => {
                let mut r = Reader::new(payload);
                let Ok(snap) = DesktopSurfaceSnapshot::wire_decode(&mut r) else {
                    return false;
                };
                if std::env::var("AUTO030_TRACE").is_ok() && self.projector_mut(face).is_none() {
                    eprintln!("[p030-child] desktop proj dropped: no projector for face {face}");
                }
                // 召唤事件（宿主写状态不触发 handler——随快照显式携带，
                // 027 语义）。
                let events = snap.events.clone();
                let Some(p) = self.projector_mut(face) else {
                    return false;
                };
                p.apply_writes(snap.interpreted_writes());
                if std::env::var("AUTO030_TRACE").is_ok() {
                    eprintln!(
                        "[p030-child] applied desktop proj: icons={} cells={} hidden={:?} running={:?}",
                        snap.icons.len(),
                        snap.cells.len(),
                        snap.hidden,
                        snap.running_csv
                    );
                }
                for e in &events {
                    p.dispatch_event(shell_event_name(e));
                }
                p.bump_revision();
                true
            }
            shell_face::SWITCHER => {
                let mut r = Reader::new(payload);
                let Ok(snap) = SwitcherSnapshot::wire_decode(&mut r) else {
                    return false;
                };
                let events = snap.events.clone();
                if !self.ensure_overlay(face) {
                    return false;
                }
                let Some(p) = self.projector_mut(face) else {
                    return false;
                };
                p.apply_writes(snap.interpreted_writes());
                for e in &events {
                    p.dispatch_event(shell_event_name(e));
                }
                p.bump_revision();
                true
            }
            shell_face::NOTIFICATION_CENTER => {
                let mut r = Reader::new(payload);
                let Ok(snap) = NotesSnapshot::wire_decode(&mut r) else {
                    return false;
                };
                let events = snap.events.clone();
                if !self.ensure_overlay(face) {
                    return false;
                }
                let Some(p) = self.projector_mut(face) else {
                    return false;
                };
                p.apply_writes(snap.interpreted_writes());
                for e in &events {
                    p.dispatch_event(shell_event_name(e));
                }
                p.bump_revision();
                true
            }
            shell_face::LAUNCHER => {
                let mut r = Reader::new(payload);
                let Ok(snap) = LauncherSnapshot::wire_decode(&mut r) else {
                    return false;
                };
                let events = snap.events.clone();
                if !self.ensure_overlay(face) {
                    return false;
                }
                let Some(p) = self.projector_mut(face) else {
                    return false;
                };
                p.apply_writes(snap.interpreted_writes());
                for e in &events {
                    p.dispatch_event(shell_event_name(e));
                }
                // D5：ApplyFilter 后自主聚焦首输入（__focus_input 等价）。
                if events
                    .iter()
                    .any(|e| matches!(e, crate::ui::shell_projection::ShellEvent::ApplyFilter))
                    && snap.visible
                {
                    p.focus_input();
                }
                p.bump_revision();
                true
            }
            shell_face::DASHBOARD => {
                let mut r = Reader::new(payload);
                let Ok(snap) = DashboardSnapshot::wire_decode(&mut r) else {
                    return false;
                };
                let events = snap.events.clone();
                if !self.ensure_overlay(face) {
                    return false;
                }
                let Some(p) = self.projector_mut(face) else {
                    return false;
                };
                p.apply_writes(snap.interpreted_writes());
                for e in &events {
                    p.dispatch_event(shell_event_name(e));
                }
                p.bump_revision();
                true
            }
            _ => false,
        }
    }

    /// 时钟（分钟门数据——chrome 面任务栏钟）。
    pub fn apply_clock(&mut self, face: u8, time: &str, date: &str) -> bool {
        let Some(p) = self.projector_mut(face) else {
            return false;
        };
        p.write_scalar("__wm_clock", time);
        p.write_scalar("__wm_date", date);
        p.bump_revision();
        true
    }

    /// 光标事件（空白菜单坐标锚——background 面消费；逐事件语义——
    /// 宿主侧消费门控制推送节拍[D3 定案]）。
    pub fn apply_cursor(&mut self, face: u8, x: f32, y: f32) -> bool {
        let Some(p) = self.projector_mut(face) else {
            return false;
        };
        p.write_scalar("__desktop_cursor_x", &x.to_string());
        p.write_scalar("__desktop_cursor_y", &y.to_string());
        p.bump_revision();
        true
    }

    /// 输入路由（wid → face 投影器；坐标已由宿主平移为面局部系）。
    /// PLAN-036 T-07（D5）：KeyPressed 先经面 bind 路由（VK → 组件
    /// Msg——方向/Enter/Tab/Esc），未消费再落投影器既有键处理（退格/
    /// select Esc）；消费即 revision 前进（渲染随对账泵刷新）。
    pub fn on_input(&mut self, face: u8, input: &InputMsg) {
        if let Some(p) = self.projector_mut(face) {
            if let InputMsg::KeyPressed { key, modifiers, .. } = input {
                if p.dispatch_key(*key, *modifiers) {
                    p.bump_revision();
                    return;
                }
            }
            // The compiled desktop root owns the left release even if the
            // selected chip changed. Do not leave a stale drag after a click.
            if face == shell_face::DESKTOP_SURFACE
                && matches!(input, InputMsg::PointerReleased {
                    button: crate::ui::desktop_protocol::message::MouseButton::Left, ..
                })
                && p.read_state_str("drag_id").is_some_and(|s| !s.is_empty())
            {
                p.on_input(&InputMsg::Action {
                    wid: input.wid(),
                    name: "BlankDrop".into(),
                    arg: None,
                });
            }
            p.on_input(input);
        }
    }

    /// 命令读走（c4 语义 child 化：read_state + 清空；面局部 `__desktop_cmd`）。
    pub fn drain_commands(&mut self, face: u8) -> Vec<String> {
        let Some(p) = self.projector_mut(face) else {
            return Vec::new();
        };
        let cur = p.read_state_str("__desktop_cmd").unwrap_or_default();
        if cur.is_empty() {
            return Vec::new();
        }
        p.clear_state_str("__desktop_cmd");
        cur.split('\n')
            .filter(|r| !r.trim().is_empty())
            .map(|r| r.trim_end_matches('\r').to_string())
            .collect()
    }

    /// 渲染一面（queue 臂 DrawList）。
    pub fn render(&mut self, face: u8) -> Option<crate::ui::desktop_protocol::message::DrawList> {
        self.projector_mut(face).and_then(|p| p.render_frame())
    }

    pub fn revision(&self, face: u8) -> u64 {
        self.faces.get(&face).map(|p| p.revision()).unwrap_or(0)
    }

    /// 面命中区矩形快照（e2e 点击钩子消费——宿主 pointer 路由的等价载荷）。
    pub fn hit_rects(&self, face: u8) -> Vec<crate::ui::desktop_protocol::message::WRect> {
        self.faces
            .get(&face)
            .map(|p| p.hit_rects())
            .unwrap_or_default()
    }
}

/// 每表面帧产状态（内联帧：frame_id 单调 + 双槽轮转——FrameAck 归还）。
#[derive(Default)]
struct SurfaceFrames {
    next_frame_id: u64,
    last_slot: u8,
    free_slots: Vec<u8>,
}

impl SurfaceFrames {
    fn take_slot(&mut self) -> u8 {
        if let Some(s) = self.free_slots.pop() {
            self.last_slot = s;
            s
        } else {
            self.last_slot = 1 - self.last_slot;
            self.last_slot
        }
    }

    fn ack(&mut self, slot: u8) {
        if !self.free_slots.contains(&slot) {
            self.free_slots.push(slot);
        }
    }
}

/// PLAN-117：编译壳只跟随宿主的深浅档，不改 family。配置迁移和写回
/// 归宿主，子进程不调用会更新快照并可能落盘的 desktop_config::load。
#[derive(Default)]
struct ShellTheme {
    mtime: Option<std::time::SystemTime>,
}

impl ShellTheme {
    fn sync(&mut self, initial: bool) -> bool {
        use crate::ui::{desktop_config, style::theme, system_theme};

        let mtime = desktop_config::config_mtime();
        if !initial && self.mtime == mtime {
            return false;
        }
        let fallback = desktop_config::DesktopConfig::default();
        let dark = match desktop_config::reload(&fallback) {
            Ok(cfg) => cfg.dark_theme,
            Err(e) if initial && e.kind() == std::io::ErrorKind::NotFound => {
                system_theme::system_prefers_dark().unwrap_or(fallback.dark_theme)
            }
            Err(_) => {
                // 保留当前颜色，恢复相同时间戳的文件也能重试。
                self.mtime = None;
                return false;
            }
        };
        self.mtime = mtime;
        if theme::dark_mode() == dark {
            return false;
        }
        theme::set_dark_mode(dark);
        true
    }
}

/// 壳 outproc 客户端主循环（`--autodesk-shell` 入口的消费体）。
pub struct ShellPump {
    end: Box<dyn transport::Transport + Send>,
    faces: ShellFaces,
    /// 投影应用后钩子（e2e 点击注入——真按钮命中区坐标自注入，宿主
    /// pointer 路由的等价载荷；生产 None）。
    on_applied: Option<Box<dyn FnMut(&mut ShellFaces) + Send>>,
    /// wid → (surface, face)——Welcome 协商结果。
    routes: BTreeMap<u64, (u64, u8)>,
    frames: BTreeMap<u64, SurfaceFrames>,
    last_revisions: BTreeMap<u8, u64>,
    desktop_theme: Option<ShellTheme>,
    /// PLAN-036 T-07：Welcome 领头面（shell=DESKTOP_SURFACE /
    /// launcher=LAUNCHER）。
    leading_face: u8,
}

impl ShellPump {
    /// 经 broker 孵化 + 双表面握手（Hello 尾段：background 领头声明 +
    /// chrome 尾段——宿主 ResolveAndAttach 壳分支同序消费）。
    pub fn start(
        broker_pipe: &str,
        geometry: ShellGeometry,
        faces: ShellFaces,
    ) -> Result<Self, String> {
        Self::start_as(
            broker_pipe,
            "shell",
            geometry,
            faces,
            shell_surfaces(&geometry),
        )
    }

    /// PLAN-036 T-07（D3-C）：泛化入口——launcher 独立 exe 单面握手
    ///（app_name="launcher"、单 OVERLAY 声明、leading face=LAUNCHER——
    /// 宿主 attach launcher 分支同序消费）。
    #[allow(clippy::too_many_arguments)]
    pub fn start_as(
        broker_pipe: &str,
        app_name: &str,
        geometry: ShellGeometry,
        faces: ShellFaces,
        surfaces: Vec<SurfaceDecl>,
    ) -> Result<Self, String> {
        let leading_face = if app_name == "launcher" {
            shell_face::LAUNCHER
        } else {
            shell_face::DESKTOP_SURFACE
        };
        let geometry_ref = geometry;
        let (_, end) = broker::request_incubation_render(
            broker_pipe,
            "shell",
            RequestedRender {
                mode: FrameMode::Commands,
                auto_downgraded: false,
            },
            5000,
        )
        .map_err(|e| format!("壳 broker 孵化失败: {e:?}"))?;
        let hello = ProtocolMsg::Handshake(HandshakeMsg::Hello {
            version: PROTOCOL_VERSION,
            app_name: app_name.to_string(),
            title: app_name.to_string(),
            icon: None,
            width: geometry_ref.viewport_w,
            height: geometry_ref.viewport_h,
            fonts: Vec::new(),
            surfaces,
            // 壳投影连接不承载 App 主题采纳（shell 自身走宿主 chrome 档）。
            theme_caps: Vec::new(),
        });
        let mut end = end;
        end.send(&hello)
            .map_err(|e| format!("壳 Hello 发送失败: {e:?}"))?;
        Ok(Self {
            end,
            faces,
            on_applied: None,
            routes: BTreeMap::new(),
            frames: BTreeMap::new(),
            last_revisions: BTreeMap::new(),
            desktop_theme: None,
            leading_face,
        })
    }

    /// 注册投影应用钩子（e2e 专用——builder）。
    pub fn with_on_applied(mut self, f: Box<dyn FnMut(&mut ShellFaces) + Send>) -> Self {
        self.on_applied = Some(f);
        self
    }

    /// 阻塞主循环（child 主线程）。EOF = 宿主消失 → 退出（恢复归宿主
    /// 看门兵）。Err = 致命解码错（进程出口非零由调用方定）。
    pub fn run(mut self) -> Result<(), String> {
        loop {
            let Some(msg) = self.end.recv_wait(50) else {
                if self.end.is_eof() {
                    return Ok(());
                }
                self.sync_frames();
                continue;
            };
            let msg = msg.map_err(|e| format!("壳消息解码失败: {e:?}"))?;
            match msg {
                ProtocolMsg::Handshake(HandshakeMsg::Welcome {
                    wid,
                    surface,
                    extra_surfaces,
                    ..
                }) => {
                    self.routes.insert(wid, (surface, self.leading_face));
                    self.frames.entry(wid).or_default();
                    // PLAN-036 T-04：OVERLAY 依序映射（Hello 声明序约定
                    ///——首 OVERLAY=switcher、次=notification_center）。
                    let mut overlay_idx = 0usize;
                    for e in extra_surfaces {
                        let face = if e.role == surface_role::CHROME {
                            shell_face::SHELL
                        } else if e.role == surface_role::DASHBOARD {
                            shell_face::DASHBOARD
                        } else if e.role == surface_role::OVERLAY {
                            overlay_idx += 1;
                            match overlay_idx {
                                1 => shell_face::SWITCHER,
                                2 => shell_face::NOTIFICATION_CENTER,
                                _ => shell_face::DASHBOARD,
                            }
                        } else {
                            shell_face::DESKTOP_SURFACE
                        };
                        self.routes.insert(e.wid, (e.surface, face));
                        self.frames.entry(e.wid).or_default();
                    }
                }
                ProtocolMsg::Frame(FrameMsg::BufferAlloc { .. }) => {
                    // 内联帧形态：无 shm 协商（宿主壳分支不建段）。
                }
                ProtocolMsg::Frame(FrameMsg::FrameAck { wid, slot, .. }) => {
                    if let Some(f) = self.frames.get_mut(&wid) {
                        f.ack(slot);
                    }
                }
                ProtocolMsg::Frame(FrameMsg::BufferRelease { .. }) => {
                    return Ok(());
                }
                ProtocolMsg::Control(ControlMsg::ShellProjectionPush { face, payload }) => {
                    if self.faces.apply_projection(face, &payload) {
                        // 仅有效桌面投影检查配置，时钟、输入和逐帧对账不碰磁盘。
                        // 桌面面已由 apply_projection 推进，换档时补齐另四面。
                        if face == shell_face::DESKTOP_SURFACE
                            && self.desktop_theme.as_mut().is_some_and(|t| t.sync(false))
                        {
                            for (&id, surface) in &mut self.faces.faces {
                                if id != face {
                                    surface.bump_revision();
                                }
                            }
                        }
                        if let Some(hook) = self.on_applied.as_mut() {
                            hook(&mut self.faces);
                        }
                        // PLAN-036 T-04（D6）：投影携带事件（Pick/Escape 等）
                        /// 可产命令（SendCmd 总线写点）——与 wire 输入同路：
                        /// 命令读走 + DesktopBus 上行（e2e 钩子与生产同径）。
                        for record in self.faces.drain_commands(face) {
                            let wid = self
                                .routes
                                .iter()
                                .find(|(_, (_, f))| *f == face)
                                .map(|(w, _)| *w)
                                .unwrap_or(0);
                            let _ = self.end.send(&ProtocolMsg::Control(ControlMsg::DesktopBus {
                                wid,
                                record,
                            }));
                        }
                    }
                    self.sync_frames();
                }
                ProtocolMsg::Control(ControlMsg::ShellClockTick { face, time, date }) => {
                    self.faces.apply_clock(face, &time, &date);
                    self.sync_frames();
                }
                ProtocolMsg::Control(ControlMsg::ShellCursorMove { face, x, y }) => {
                    self.faces.apply_cursor(face, x, y);
                    self.sync_frames();
                }
                ProtocolMsg::Control(ControlMsg::Close { wid }) => {
                    let _ = self
                        .end
                        .send(&ProtocolMsg::Control(ControlMsg::ExitRequest { wid }));
                    return Ok(());
                }
                ProtocolMsg::Control(ControlMsg::Resize { wid, width, height }) => {
                    // 面按宿主视口重排（attachment 与窗口 Resize 同一路径；
                    // 此前面尺寸只在 boot 定档，窗口比启动尺寸小时右缘出界）。
                    if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
                        if let Some(&(_, face)) = self.routes.get(&wid) {
                            if let Some(p) = self.faces.projector_mut(face) {
                                p.resize(width, height);
                            }
                        }
                    }
                }
                ProtocolMsg::Control(_) => {}
                ProtocolMsg::Input(input) => {
                    let wid = input.wid();
                    let Some(&(_, face)) = self.routes.get(&wid) else {
                        continue;
                    };
                    self.faces.on_input(face, &input);
                    // 输入可能写命令（按钮 handler）：读走 + 上行。
                    for record in self.faces.drain_commands(face) {
                        let _ = self.end.send(&ProtocolMsg::Control(ControlMsg::DesktopBus {
                            wid,
                            record,
                        }));
                    }
                    self.sync_frames();
                    // End the short input barrier even when a right press missed.
                    if face == shell_face::DESKTOP_SURFACE
                        && matches!(input, InputMsg::PointerPressed {
                            button: crate::ui::desktop_protocol::message::MouseButton::Right, ..
                        })
                    {
                        let _ = self.end.send(&ProtocolMsg::Control(ControlMsg::DesktopBus {
                            wid,
                            record: "desktop_context_done".into(),
                        }));
                    }
                }
                _ => {}
            }
        }
    }

    /// revision 对账产帧（已装面独立对账——分面增量；PLAN-036 T-04：
    /// overlay 懒装面随装随对账）。
    fn sync_frames(&mut self) {
        let mounted: Vec<u8> = self.faces.faces.keys().copied().collect();
        for face in mounted {
            let rev = self.faces.revision(face);
            if self.last_revisions.get(&face) == Some(&rev) {
                continue;
            }
            self.last_revisions.insert(face, rev);
            let Some((&wid, _)) = self.routes.iter().find(|(_, (_, f))| *f == face) else {
                continue;
            };
            let Some(list) = self.faces.render(face) else {
                if std::env::var("AUTO030_TRACE").is_ok() {
                    eprintln!("[p030-child] sync_frames face={face} render-none");
                }
                continue;
            };
            let Some(fr) = self.frames.get_mut(&wid) else {
                if std::env::var("AUTO030_TRACE").is_ok() {
                    eprintln!("[p030-child] sync_frames face={face} wid={wid} no-frames");
                }
                continue;
            };
            fr.next_frame_id += 1;
            // Associate the split with this frame, never infer it from colours,
            // bounds or menu labels. Only the desktop is behind app windows.
            if face == shell_face::DESKTOP_SURFACE {
                if let Some(first) = self.faces.faces[&face].popover_start() {
                    let _ = self.end.send(&ProtocolMsg::Control(ControlMsg::DesktopBus {
                        wid,
                        record: format!("desktop_popover\t{}\t{first}", fr.next_frame_id),
                    }));
                }
            }
            let frame = ProtocolMsg::Frame(FrameMsg::FrameReady {
                wid,
                frame_id: fr.next_frame_id,
                slot: fr.take_slot(),
                damage: None,
                revision: rev,
                payload: list,
            });
            if std::env::var("AUTO030_TRACE").is_ok() {
                eprintln!(
                    "[p030-child] send frame face={face} wid={wid} rev={rev} ops={}",
                    frame_ops(&frame)
                );
            }
            if self.end.send(&frame).is_err() {
                eprintln!("[p030-child] frame send FAILED face={face} wid={wid}");
            }
        }
    }
}

fn frame_ops(frame: &ProtocolMsg) -> usize {
    match frame {
        ProtocolMsg::Frame(FrameMsg::FrameReady { payload, .. }) => payload.ops.len(),
        _ => 0,
    }
}

/// 壳五面 Hello 声明（background 领头 + chrome + overlay×2 + dashboard
/// ——T-04/T-05 契约原样）。
fn shell_surfaces(geometry: &ShellGeometry) -> Vec<SurfaceDecl> {
    vec![
        SurfaceDecl {
            role: surface_role::BACKGROUND,
            width: geometry.viewport_w,
            height: geometry.viewport_h,
        },
        // chrome 面 = 全视口（任务栏贴底，弹层向上展开——声明成 band 高
        // 会把弹层裁出画面）。
        SurfaceDecl {
            role: surface_role::CHROME,
            width: geometry.viewport_w,
            height: geometry.viewport_h,
        },
        // PLAN-036 T-04：overlay 两面全屏声明（OVERLAY 档——面区分按
        // 声明序 0=switcher 1=notification_center，Welcome 路由同序约定）。
        SurfaceDecl {
            role: surface_role::OVERLAY,
            width: geometry.viewport_w,
            height: geometry.viewport_h,
        },
        SurfaceDecl {
            role: surface_role::OVERLAY,
            width: geometry.viewport_w,
            height: geometry.viewport_h,
        },
        // PLAN-036 T-05（D2-A）：dashboard 面——中间 z 档显式声明（表面
        // 尺寸 = dashboard_layout 外框 720×176 + 下缘 tab 条带 28 = 204
        // ——2026-09-22 裁定 8×2；快照 __panel_* 同源注入）。
        SurfaceDecl {
            role: surface_role::DASHBOARD,
            width: 720.0,
            height: 204.0,
        },
    ]
}

/// 供面工厂形态（PLAN-036 D8）：编译轨装配点（crates/auto
/// cmd_autodesk——shell_pack::mount_face 工厂注入；auto-lang 不引
/// 生成 crate，无环）。
pub fn run_shell_outproc_with(
    broker_pipe: &str,
    faces_factory: impl FnOnce(ShellGeometry) -> Result<ShellFaces, String>,
) -> Result<(), String> {
    let geometry = ShellGeometry::from_env().unwrap_or_else(ShellGeometry::fallback);
    let mut theme = ShellTheme::default();
    theme.sync(true);
    let faces = faces_factory(geometry)?;
    let mut pump = ShellPump::start(broker_pipe, geometry, faces)?;
    pump.desktop_theme = Some(theme);
    pump.run()
}

// ================================ 测试 ================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_theme_preserves_last_color_until_config_recovers() {
        use crate::ui::{desktop_config, style::theme};
        desktop_config::tests::with_config_file(|path| {
            let mut shell = ShellTheme::default();
            let previous = theme::dark_mode();
            let light = "desktop {\n theme_source : \"manual\"\n dark_theme : false\n}\n";
            std::fs::write(path, light).unwrap();
            shell.sync(true);
            assert!(!theme::dark_mode());
            std::fs::remove_file(path).unwrap();
            assert!(!shell.sync(false));
            assert!(!theme::dark_mode());
            assert!(!path.exists());
            std::fs::write(path, b"desktop {\n}\n// bad-utf8 \xff\n").unwrap();
            assert!(!shell.sync(false));
            assert!(!theme::dark_mode());
            std::fs::write(path, light.replace("false", "true")).unwrap();
            assert!(shell.sync(false));
            assert!(theme::dark_mode());
            theme::set_dark_mode(previous);
        });
    }

    #[test]
    fn shell_geometry_roundtrip() {
        let g = ShellGeometry {
            viewport_w: 1280.0,
            viewport_h: 800.0,
            band_h: 48.0,
        };
        assert_eq!(ShellGeometry::parse(&g.encode()), Some(g));
        assert!(ShellGeometry::parse("1280").is_none());
        assert!(ShellGeometry::parse("axbxc").is_none());
        // 带高 ≥ 视口高 = 非法。
        assert!(ShellGeometry::parse("800x600x600").is_none());
    }

    /// 槽轮转（内联帧双槽——ack 归还复用）。
    #[test]
    fn surface_frames_slot_rotation() {
        let mut f = SurfaceFrames::default();
        let a = f.take_slot();
        let b = f.take_slot();
        assert_ne!(a, b, "双缓冲交替");
        f.ack(a);
        assert_eq!(f.take_slot(), a, "ack 归还槽优先复用");
        assert_ne!(f.take_slot(), a, "无空闲时翻转");
    }
}
