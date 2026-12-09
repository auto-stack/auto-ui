// Plan 480 S4 —— Stage 3 多 App 共享 host 引擎 + 压测 harness。
//
// [`BrokerClient`]：一条孵化连接的宿主侧全部状态（端点 + 双缓冲表面 +
// shm 段 + wid 映射）——驻留 [`DesktopSession`](crate::ui::session::
// DesktopSession) 的 `broker_clients` 表，宿主因此可以**并发**承载 N 个
// child（`HostEndpoint` 单 client 的"多 App 并发归 Stage 3"正是本计划
// 兑现的预留）。attach / pump / 指针路由的作用逻辑在 session.rs 的
// `broker_*` 方法族（与 `host::ProtocolHost::handle` 动作臂同构；
// ProtocolHost 单 client 机件与 Stage 1/2 测试不动）。
//
// 压测 harness（本文件测试）：父进程 = 桌面侧（enable_broker + 注册表
// resolver + attach/pump 泵）；子进程 = **测试二进制 re-exec**
// （`stage3_child_body`，env 注入 broker 管道名与 app 名）经
// `request_incubation` 孵化 + `ClientPump::run` 真协议主循环。
// N=3/5 child 全 Active → 逐 App 点击帧递增 → 30s 稳定存活。

use std::collections::BTreeMap;

use crate::ui::desktop_protocol::endpoint::HostEndpoint;
use crate::ui::desktop_protocol::host::SurfaceStore;
use crate::ui::desktop_protocol::message::{DrawList, FrameMsg};
use crate::ui::desktop_protocol::shm::SharedFrameBuffer;
use crate::ui::desktop_protocol::transport::Transport;
use crate::ui::desktop_protocol::rqhost::AppId;
use crate::ui::iced::snapshot::Wid;

/// 像素臂前缓冲（v1.3）：一条 surface 的最新 RGBA 帧（宿主渲染臂据此
/// 上传纹理；宿主侧"每 App 一份"表面驻留，与 SurfaceStore 命令帧同型）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelsSurface {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub stride: u32,
    pub revision: u64,
}

/// 一条孵化连接的宿主侧状态（多 client 宿主的"每 App 一份"部分）。
pub struct BrokerClient {
    /// per-app 管道名（map 键冗余存一份，便于日志/回收）。
    pub pipe: String,
    pub end: Box<dyn Transport + Send>,
    pub endpoint: HostEndpoint,
    pub(crate) surfaces: SurfaceStore,
    /// surface → shm 段（FrameReadyShared/FrameReadyPixels 载荷源）。
    pub(crate) shm: BTreeMap<u64, SharedFrameBuffer>,
    /// PLAN-034：surface → 位图段（BitmapReady 载荷源——专用第二段）。
    pub(crate) bm_shm: BTreeMap<u64, SharedFrameBuffer>,
    /// PLAN-034：surface → 已上传位图键（`bitmap://{id}`——回收/断连
    /// 逐出用，防 pid 复用串扰 + 残键泄漏）。
    pub(crate) bitmap_keys: BTreeMap<u64, Vec<String>>,
    /// wid → surface 句柄。
    pub(crate) wid_surface: BTreeMap<u64, u64>,
    /// surface → 像素前缓冲（v1.3 independent 臂；Commands 臂不用）。
    pub(crate) pixels: BTreeMap<u64, PixelsSurface>,
    /// 落地后的会话对象（Active 后有效）。
    pub app_id: Option<AppId>,
    pub wid: Option<Wid>,
    /// 孵化上报的 app 名（ResolveAndAttach 落地时回填；压测按名寻窗）。
    pub app_name: Option<String>,
    /// PLAN-053 T-03：Hello 尾段声明的主题策略能力（空 = 旧端/legacy——
    /// 宿主不推送；`theme-policy/1` = 可推）。
    pub theme_caps: Vec<String>,
    /// PLAN-053 T-03：本连接已推送的宿主 revision（结果帧 stale 判定锚：
    /// 低于此值的结果 = 乱序/重复，可读分列不覆盖新状态）。
    pub theme_pushed_rev: u64,
    /// PLAN-053 T-05：`adopt` 外部 rqhost 客户端（自持 VM/组件——宿主
    /// 零装载激活，不uring registry 构建）。
    pub adopt: bool,
    /// PLAN-062（AC-03）：资源引用记账 + 释放延后（v2 合成面刷新/释放消费）。
    pub refs: crate::ui::desktop_protocol::host::BitmapRefs,
}

impl BrokerClient {
    pub fn new(pipe: String, end: Box<dyn Transport + Send>) -> Self {
        Self {
            pipe,
            end,
            endpoint: HostEndpoint::listen(),
            surfaces: SurfaceStore::new(),
            shm: BTreeMap::new(),
            bm_shm: BTreeMap::new(),
            bitmap_keys: BTreeMap::new(),
            wid_surface: BTreeMap::new(),
            pixels: BTreeMap::new(),
            app_id: None,
            wid: None,
            app_name: None,
            theme_caps: Vec::new(),
            theme_pushed_rev: 0,
            adopt: false,
            refs: crate::ui::desktop_protocol::host::BitmapRefs::default(),
        }
    }

    /// 该 client 的虚拟窗当前合成面（压测帧断言口）。
    pub fn composed(&self) -> Option<&DrawList> {
        let surface = *self.wid_surface.get(&self.wid?.0)?;
        self.surfaces.front(surface)
    }

    /// PLAN-683（remote 模式）：当前合成面 v2（DisplayList——首 wid 表面）。
    pub fn composed_v2(&self) -> Option<&crate::ui::desktop_protocol::message::DisplayList> {
        let surface = *self.wid_surface.get(&self.wid?.0)?;
        self.surfaces.front_v2(surface)
    }

    /// PLAN-062（AC-03）：收到 producer 的资源释放，按 `wid` 归属表面
    /// （未知表面 = 无意义释放，忽略，不误伤其它表面）。
    pub fn release_refs(&mut self, wid: u64, srcs: Vec<String>) {
        let Some(surface) = self.wid_surface.get(&wid).copied() else {
            return;
        };
        let ready = self.refs.on_release(srcs);
        for src in ready {
            crate::ui::iced::broker_surface::bitmap_cache_evict(&src);
            if let Some(keys) = self.bitmap_keys.get_mut(&surface) {
                keys.retain(|k| k != &src);
            }
        }
    }

    /// PLAN-030：wid 归属判定（多表面客户端第二 wid 含于 wid_surface——
    /// 输入路由去单值化）。
    pub fn owns_wid(&self, wid: Wid) -> bool {
        self.wid == Some(wid) || self.wid_surface.contains_key(&wid.0)
    }

    /// Named root messages are an optional protocol extension. An old peer
    /// must receive no unknown tag (which would otherwise disconnect it).
    pub fn send_named_action(
        &mut self,
        wid: Wid,
        name: &str,
        arg: Option<&str>,
    ) -> Result<(), String> {
        if !self.owns_wid(wid) {
            return Err("action window is not owned by this client".into());
        }
        if !self.theme_caps.iter().any(|cap| cap == "input-action/1") {
            return Err("unsupported: peer has no input-action/1 capability".into());
        }
        self.end
            .send(&super::message::ProtocolMsg::Input(
                super::message::InputMsg::Action {
                    wid: wid.0,
                    name: name.to_string(),
                    arg: arg.map(str::to_string),
                },
            ))
            .map_err(|error| format!("action transport failed: {error:?}"))
    }

    /// 该 client 的像素前缓冲（v1.3 渲染臂/测试断言口）。
    pub fn composed_pixels(&self) -> Option<&PixelsSurface> {
        let surface = *self.wid_surface.get(&self.wid?.0)?;
        self.pixels.get(&surface)
    }

    /// 像素帧合成（v1.3）：shm 槽读 RGBA → 前缓冲翻面。返回 FrameAck
    /// （frame_id 原样回带；None = 无段/读失败，调用方不回 ack）。
    pub fn compose_pixels(
        &mut self,
        surface: u64,
        wid: u64,
        frame_id: u64,
        slot: u8,
        revision: u64,
        w: u32,
        h: u32,
        stride: u32,
    ) -> Option<FrameMsg> {
        let rgba = self.shm.get(&surface)?.read_slot(slot).ok()?;
        self.pixels.insert(
            surface,
            PixelsSurface {
                rgba,
                w,
                h,
                stride,
                revision,
            },
        );
        Some(FrameMsg::FrameAck {
            wid,
            frame_id,
            slot,
        })
    }
}

// ---------------------------------------------------------------------------
// S5：child 进程内存采样（Windows `K32GetProcessMemoryInfo` FFI，零新
// 依赖）。度量口径 = **边际增量**（N=1→3→5 每增一个 child 的均摊增量，
// 见计划待澄清①）；WorkingSet / PrivateUsage 双字段。
// ---------------------------------------------------------------------------

/// 一次进程内存采样（字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessMemorySample {
    /// WorkingSet（物理驻留）。
    pub working_set: u64,
    /// PrivateUsage（提交私有字节；比 WorkingSet 更贴近"App 净增成本"）。
    pub private_bytes: u64,
}

#[cfg(windows)]
mod mem_ffi {
    // kernel32 导出（Win7+；避免引入 psapi.lib 链接面）。
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
        fn CloseHandle(hObject: isize) -> i32;
        fn K32GetProcessMemoryInfo(
            hProcess: isize,
            ppsmemCounters: *mut PROCESS_MEMORY_COUNTERS,
            cb: u32,
        ) -> i32;
    }

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    /// PROCESS_MEMORY_COUNTERS + EX 尾字段 PrivateUsage（cb 按全结构
    /// 传入，PSAPI 会把 PrivateUsage 一并填充）。
    #[repr(C)]
    pub struct PROCESS_MEMORY_COUNTERS {
        pub cb: u32,
        pub PageFaultCount: u32,
        pub PeakWorkingSetSize: usize,
        pub WorkingSetSize: usize,
        pub QuotaPeakPagedPoolUsage: usize,
        pub QuotaPagedPoolUsage: usize,
        pub QuotaPeakNonPagedPoolUsage: usize,
        pub QuotaNonPagedPoolUsage: usize,
        pub PagefileUsage: usize,
        pub PeakPagefileUsage: usize,
        pub PrivateUsage: usize,
    }

    pub fn query(pid: u32) -> Result<super::ProcessMemorySample, String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle == 0 {
                return Err(format!(
                    "OpenProcess({pid}): {}",
                    std::io::Error::last_os_error()
                ));
            }
            let mut counters = PROCESS_MEMORY_COUNTERS {
                cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                PageFaultCount: 0,
                PeakWorkingSetSize: 0,
                WorkingSetSize: 0,
                QuotaPeakPagedPoolUsage: 0,
                QuotaPagedPoolUsage: 0,
                QuotaPeakNonPagedPoolUsage: 0,
                QuotaNonPagedPoolUsage: 0,
                PagefileUsage: 0,
                PeakPagefileUsage: 0,
                PrivateUsage: 0,
            };
            let ok = K32GetProcessMemoryInfo(handle, &mut counters, counters.cb);
            let _ = CloseHandle(handle);
            if ok == 0 {
                return Err(format!(
                    "K32GetProcessMemoryInfo({pid}): {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(super::ProcessMemorySample {
                working_set: counters.WorkingSetSize as u64,
                private_bytes: counters.PrivateUsage as u64,
            })
        }
    }
}

/// 采样一个进程的内存（字节）。非 Windows 平台返回 Err（v1 压测宿主
/// = Windows 桌面；Linux memfd 宿主见 shm.rs 注记）。
pub fn sample_process_memory(pid: u32) -> Result<ProcessMemorySample, String> {
    #[cfg(windows)]
    {
        mem_ffi::query(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Err("memory sampling is windows-only in v1".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::desktop_protocol::transport;
    #[test]
    #[cfg(windows)]
    fn p060_named_action_requires_negotiated_capability_and_owned_window() {
        use crate::ui::desktop_protocol::message::{InputMsg, ProtocolMsg};
        let pipe = format!(
            "p060-action-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        );
        let listener = transport::listen(&pipe).unwrap();
        let mut peer = transport::connect(&pipe, 2000).unwrap();
        let host = listener.wait_connect().unwrap();
        let mut client = BrokerClient::new("p060-negotiation".into(), Box::new(host));
        client.wid = Some(Wid(7));
        assert!(client
            .send_named_action(Wid(7), "NextMonth", None)
            .unwrap_err()
            .contains("unsupported"));
        assert_eq!(
            peer.pending(),
            0,
            "legacy peer must see no unknown input tag"
        );
        client.theme_caps.push("input-action/1".into());
        assert!(client.send_named_action(Wid(8), "NextMonth", None).is_err());
        assert_eq!(
            peer.pending(),
            0,
            "a different window cannot receive this action"
        );
        client
            .send_named_action(Wid(7), "FormTitle", Some("中文输入"))
            .unwrap();
        assert_eq!(
            peer.recv_wait(2000).unwrap().unwrap(),
            ProtocolMsg::Input(InputMsg::Action {
                wid: 7,
                name: "FormTitle".into(),
                arg: Some("中文输入".into()),
            })
        );
        assert_eq!(peer.pending(), 0);
        // Refusing the extension must not break old pointer/keyboard traffic.
        client.theme_caps.clear();
        assert!(client.send_named_action(Wid(7), "NextMonth", None).is_err());
        client
            .end
            .send(&ProtocolMsg::Input(InputMsg::CharTyped { wid: 7, ch: 'x' }))
            .unwrap();
        assert_eq!(
            peer.recv_wait(2000).unwrap().unwrap(),
            ProtocolMsg::Input(InputMsg::CharTyped { wid: 7, ch: 'x' })
        );
    }
}
