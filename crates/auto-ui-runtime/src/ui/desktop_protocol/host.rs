// Plan 386 Stage 1 —— 宿主侧适配层：协议端点 → 真实 462 会话对象。
//
// [`ProtocolHost`] 把 [`HostAction`] 落到 `DesktopSession`/`WmState`
// （孵化 = `allocate_app` + `wm_add_win`；回收 = `wm_remove_win` + App
// 移除，462 Close 语义；输入 = `WmState::hit_test` → (Wid, event)），
// 并持有 [`SurfaceStore`]——双缓冲表面即 Stage 1 的"共享纹理模拟"，
// `front()` 就是虚拟窗合成面（live-iced 消费留 Stage 2，零删除替换）。

use std::collections::BTreeMap;

use iced::{Point, Rectangle, Size};

use super::endpoint::{HostAction, HostEndpoint, ProtocolError};
use super::message::{
    ControlMsg, DrawList, FrameMsg, InputMsg, MouseButton, ObserveMsg, ProtocolMsg, WRect,
};
/// widget 本地坐标 ↔ 宿主坐标互转（协议侧永远携带 widget 本地坐标）。
pub fn rect_to_wire(r: &Rectangle) -> WRect {
    WRect::new(r.x, r.y, r.width, r.height)
}

// ---------------------------------------------------------------------------
// SurfaceStore：双缓冲表面（共享纹理模拟）
// ---------------------------------------------------------------------------

/// 一个虚拟窗的表面：2 槽双缓冲 + 翻面记录。
pub struct Surface {
    slots: [Option<DrawList>; 2],
    /// v2 槽（PLAN-683 remote 模式——DisplayList v2 双缓冲；v1 槽不动。
    /// 同表面两族载荷互斥使用：remote 客户端恒写 v2 槽）。
    v2_slots: [Option<crate::ui::desktop_protocol::message::DisplayList>; 2],
    /// 当前合成面（最近一次 compose 的槽）。
    pub front: u8,
    pub width: f32,
    pub height: f32,
}

/// 表面注册表（surface 句柄分配即 Welcome 回传的句柄）。
pub struct SurfaceStore {
    next_surface: u64,
    surfaces: BTreeMap<u64, Surface>,
    /// 宿主声明支持的能力（PLAN-062 T-04 入帧准入基线）。默认支持全部冻结
    /// 能力；受限宿主经 [`Self::set_capabilities`] 收窄，ProtocolHost 在
    /// Hello 落点用端点的 supported 集合覆盖（握手声明来源）。
    capabilities: crate::ui::desktop_protocol::message::CapabilitySet,
}

impl Default for SurfaceStore {
    fn default() -> Self {
        Self {
            next_surface: 0,
            surfaces: BTreeMap::new(),
            // 默认“全能力”而不是空集：空集会让所有 v3 帧被拒（含测试宿主）。
            capabilities: crate::ui::desktop_protocol::message::CapabilitySet::all_optional(),
        }
    }
}

impl SurfaceStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// 设置宿主可接受的能力集合（握手声明来源）。
    pub fn set_capabilities(&mut self, caps: crate::ui::desktop_protocol::message::CapabilitySet) {
        self.capabilities = caps;
    }

    pub fn capabilities(&self) -> &crate::ui::desktop_protocol::message::CapabilitySet {
        &self.capabilities
    }

    /// 分配双缓冲表面（v1 固定 2 槽），返回句柄。
    ///
    /// 句柄**进程级唯一**（全局原子计数——Plan 500 T3）：多 client 宿主
    /// 各持一份 `SurfaceStore`，per-instance 自增会跨 client 重复 → shm
    /// 段名 `autodesk-shm-<pid>-<surface>` 撞名（Windows 同名 = 打开既有
    /// 段；480 压测五 child 同源 App 掩蔽了此缺陷，异源 App 直接串段）。
    pub fn alloc(&mut self, width: f32, height: f32) -> u64 {
        static GLOBAL_SURFACE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = GLOBAL_SURFACE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        self.next_surface = id;
        self.surfaces.insert(
            id,
            Surface {
                slots: [None, None],
                v2_slots: [None, None],
                front: 0,
                width,
                height,
            },
        );
        id
    }

    /// 合成一帧：payload 入槽并翻面；返回让给 app 的空槽（原 front）。
    pub fn compose(&mut self, surface: u64, slot: u8, payload: DrawList) -> Option<u8> {
        let s = self.surfaces.get_mut(&surface)?;
        if slot as usize >= s.slots.len() {
            return None;
        }
        s.slots[slot as usize] = Some(payload);
        let freed = s.front;
        s.front = slot;
        Some(freed)
    }

    /// 合成一帧 v2（PLAN-683 remote 模式）：DisplayList 入 v2 槽并翻面；
    /// 槽纪律与 v1 compose 同构（FrameAck 归还原 front）。
    ///
    /// PLAN-062 T-04：入槽前做**能力准入**——帧所需必需能力未 1 对端声明时
    /// 返回具名错误且**不写槽**（前端帧保持不变 = 保旧帧，不呈现半帧）。
    pub fn compose_v2(
        &mut self,
        surface: u64,
        slot: u8,
        mut payload: crate::ui::desktop_protocol::message::DisplayList,
    ) -> Result<Option<u8>, crate::ui::desktop_protocol::message::AdmissionError> {
        payload.admit(&self.capabilities)?;
        let Some(s) = self.surfaces.get_mut(&surface) else {
            return Ok(None);
        };
        if slot as usize >= s.v2_slots.len() {
            return Ok(None);
        }
        if let Some(crate::ui::desktop_protocol::message::DisplayOp::AgeScene(scene)) = payload
            .ops
            .iter_mut()
            .find(|op| matches!(op, crate::ui::desktop_protocol::message::DisplayOp::AgeScene(_)))
        {
            let prior = s.v2_slots[s.front as usize]
                .as_ref()
                .and_then(crate::ui::desktop_protocol::message::DisplayList::age_scene);
            if scene.viewport.x + scene.viewport.w > s.width || scene.viewport.y + scene.viewport.h > s.height {
                return Err(crate::ui::desktop_protocol::message::AdmissionError::InvalidAgeScene("viewport exceeds surface"));
            }
            scene.resolve_mesh(prior)
                .map_err(crate::ui::desktop_protocol::message::AdmissionError::InvalidAgeScene)?;
        }
        s.v2_slots[slot as usize] = Some(payload);
        let freed = s.front;
        s.front = slot;
        Ok(Some(freed))
    }

    /// PLAN-060 扩展：表面尺寸（指针坐标投影换算用）。
    pub fn size(&self, surface: u64) -> Option<(f32, f32)> {
        self.surfaces.get(&surface).map(|s| (s.width, s.height))
    }

    /// Record a successfully notified command-frame viewport; retain both slots.
    pub(crate) fn resize(&mut self, surface: u64, width: f32, height: f32) {
        if let Some(s) = self.surfaces.get_mut(&surface) {
            s.width = width;
            s.height = height;
        }
    }

    /// 虚拟窗当前合成面（live-iced 渲染器 Stage 2 的取用点）。
    pub fn front(&self, surface: u64) -> Option<&DrawList> {
        self.surfaces.get(&surface)?.slots[self.surfaces[&surface].front as usize].as_ref()
    }

    /// 虚拟窗当前合成面 v2（PLAN-683 remote 模式取用点）。
    pub fn front_v2(
        &self,
        surface: u64,
    ) -> Option<&crate::ui::desktop_protocol::message::DisplayList> {
        self.surfaces.get(&surface)?.v2_slots[self.surfaces[&surface].front as usize].as_ref()
    }

    pub fn release(&mut self, surface: u64) -> bool {
        self.surfaces.remove(&surface).is_some()
    }

    pub fn len(&self) -> usize {
        self.surfaces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.surfaces.is_empty()
    }
}

// ---------------------------------------------------------------------------
// ProtocolHost
// ---------------------------------------------------------------------------

/// PLAN-062（AC-03）：资源引用记账 + 释放延后（三处宿主消费共用）。
///
/// 宿主每次合成 v2 帧时刷新“前台帧引用的 src 集合”；收到 producer 的资源释放
/// 时，仍被前台帧引用的 src 进入**挂起集**，等下一次合成不再引用时才真正驱逐。
/// 这样“最后 owner 归零立即释放”不会把仍在屏上的图丢掉——这是上一轮撤回未协商
/// `ResourceRelease` 的第二条原因，现以引用记账正面解决。
#[derive(Default)]
pub struct BitmapRefs {
    /// 每个表面**前台帧**引用的 src（合成成功后刷新）。
    front: std::collections::BTreeMap<u64, std::collections::BTreeSet<String>>,
    /// 收到释放但仍被某个表面前台帧引用的 src（等下一次合成再兑现）。
    pending: std::collections::BTreeSet<String>,
    /// 已真正驱逐过的 src（producer 重发释放不重复动作；重新被引用时清除）。
    applied: std::collections::BTreeSet<String>,
    /// `applied` 的插入序（FIFO 修剪用——长时间会话不得无界增长）。
    applied_order: std::collections::VecDeque<String>,
}

impl BitmapRefs {
    fn refs_of(
        payload: &crate::ui::desktop_protocol::message::DisplayList,
    ) -> std::collections::BTreeSet<String> {
        use crate::ui::desktop_protocol::message::DisplayOp;
        payload
            .ops
            .iter()
            .filter_map(|op| match op {
                DisplayOp::Image { src, .. } => Some(src.clone()),
                _ => None,
            })
            .collect()
    }

    /// 任一表面仍在前台引用该 src。
    fn referenced(&self, src: &str) -> bool {
        self.front.values().any(|set| set.contains(src))
    }

    /// 兑现“已无人引用”的挂起释放。
    /// `applied` 上限（复审 N-01）：长时间会话只保留最近的释放记录即可保证
    /// “重发释放不重复驱逐”；更早的记录被 FIFO 淘汰（重新上传会得到新 id）。
    const APPLIED_LIMIT: usize = 4096;

    fn remember_applied(&mut self, src: String) {
        if self.applied.insert(src.clone()) {
            self.applied_order.push_back(src);
        }
        while self.applied.len() > Self::APPLIED_LIMIT {
            if let Some(oldest) = self.applied_order.pop_front() {
                self.applied.remove(&oldest);
            } else {
                break;
            }
        }
    }

    fn settle(&mut self) -> Vec<String> {
        let ready: Vec<String> = self
            .pending
            .iter()
            .filter(|src| !self.referenced(src))
            .cloned()
            .collect();
        for src in &ready {
            self.pending.remove(src);
            self.remember_applied(src.clone());
        }
        ready
    }

    /// **成功合成**后刷新某表面的前台引用集，并兑现已无人引用的挂起释放。
    /// 只在合成成功后调用——准入拒绝时前台仍是旧帧，不能按被拒帧记账。
    pub fn on_compose(
        &mut self,
        surface: u64,
        payload: &crate::ui::desktop_protocol::message::DisplayList,
    ) -> Vec<String> {
        let refs = Self::refs_of(payload);
        self.front.insert(surface, refs);
        // 重新被任一表面引用的 src 允许将来再次释放（不永久拉黑）。
        let still: Vec<String> = self
            .applied
            .iter()
            .filter(|src| !self.referenced(src))
            .cloned()
            .collect();
        self.applied = still.into_iter().collect();
        self.settle()
    }

    /// 收到释放：仍被**任一表面**前台引用 → 挂起；否则立即可驱逐。
    pub fn on_release(&mut self, srcs: Vec<String>) -> Vec<String> {
        let mut ready = Vec::new();
        for src in srcs {
            if self.applied.contains(&src) || self.pending.contains(&src) {
                continue; // 重复释放：已驱逐/已挂起，不重复动作
            }
            if self.referenced(&src) {
                self.pending.insert(src);
            } else {
                self.remember_applied(src.clone());
                ready.push(src);
            }
        }
        ready
    }

    /// 窗口/表面回收（N-01）：丢掉该表面的前台引用集，避免记账无界增长；
    /// 回收后该表面不再阻挡释放，顺手兑现挂起项。
    pub fn forget_surface(&mut self, surface: u64) -> Vec<String> {
        self.front.remove(&surface);
        self.settle()
    }

    /// 挂起数（诊断/断言）。
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// 记账规模（诊断/断言：表面数、已驱逐集合大小）。
    pub fn tracking_len(&self) -> (usize, usize) {
        (self.front.len(), self.applied.len())
    }
}

/// PLAN-062（AC-03）：合成 + **仅在成功后**刷新引用记账（顺序由构造保证）。
///
/// 三处宿主共用这个入口：准入拒绝时 `compose_v2` 返回 Err，引用集与挂起释放
/// 均不前移——否则被拒帧会把前台仍显示的 src 记成“已无引用”而提前驱逐
/// （第二轮复审 F-02）。返回与 `compose_v2` 相同的结果。
pub fn compose_v2_counted(
    surfaces: &mut SurfaceStore,
    refs: &mut BitmapRefs,
    bitmap_keys: &mut std::collections::BTreeMap<u64, Vec<String>>,
    surface: u64,
    slot: u8,
    payload: crate::ui::desktop_protocol::message::DisplayList,
) -> Result<(Option<u8>, Vec<String>), crate::ui::desktop_protocol::message::AdmissionError> {
    let result = surfaces.compose_v2(surface, slot, payload)?;
    let mut evicted = Vec::new();
    if result.is_some() {
        let evict = match surfaces.front_v2(surface) {
            Some(front) => refs.on_compose(surface, front),
            None => Vec::new(),
        };
        for src in evict {
            crate::ui::iced::broker_surface::bitmap_cache_evict(&src);
            if let Some(keys) = bitmap_keys.get_mut(&surface) {
                keys.retain(|k| k != &src);
            }
            evicted.push(src);
        }
    }
    Ok((result, evicted))
}

