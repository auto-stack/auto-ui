// Plan 386 S10 —— AutoDesk broker 与双模 exe 入口裁决（autoshell §7.1）。
//
// 入口裁决三步（[`adjudicate`]）：
// ① 命令行带孵化标记 `--autodesk-client=<pipe>`（桌面 spawn 注入）→ 连入；
// ② 无标记但 broker 在线（`\\.\pipe\autodesk-broker` 探测握手）→ 连入；
// ③ 都没有 → 独立模式自开 OS 窗（= `auto run` 现行为）。
//
// broker 语义：app 连上 broker 管道 → 上报 app 名（DesktopBus 同形记录
// `incubate\u{1F}<name>`）→ broker 分配 per-app 管道名（并先行 listen）
// → 回名（`incubate\u{1F}<pipe>`）→ app 转连 → 此后正常桌面协议握手。
// 空连接（探测 ping：连上即关）被 serve 循环识别吞掉——探测不影响
// broker 存活，也不泄漏孵化名额。管道名可参数化（生产 = [`BROKER_PIPE`]，
// 测试 = pid 后缀防串扰）。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use super::message::{ControlMsg, ProtocolMsg};
use super::transport::{self, Transport, TransportError};

/// broker 管道名（autoshell §7.1 定名）。
pub const BROKER_PIPE: &str = "autodesk-broker";

/// 双模 exe 入口裁决结果。
#[derive(Debug, Clone, PartialEq)]
pub enum EntryPoint {
    /// ① spawn 注入标记：直接连指定管道（跳过 broker）。
    Client { pipe: String },
    /// ② broker 在线：经 broker 请求孵化。
    Broker,
    /// ③ 独立模式：自开 OS 窗（= `auto run` 现行为）。
    Standalone,
}

/// 入口裁决三步（autoshell §7.1 定案顺序，不可换）。生产入口——固定
/// [`BROKER_PIPE`] 探测（委托 [`adjudicate_on`]）。
pub fn adjudicate(args: &[String], broker_probe_timeout_ms: u32) -> EntryPoint {
    adjudicate_on(BROKER_PIPE, args, broker_probe_timeout_ms)
}

/// Plan 489：adjudicate 的参数化管道版（可测性缝，`Broker::on_pipe` 同型）
/// ——测试用 pid 后缀管道探测，摆脱对生产固定管道全局命名空间状态的依赖
/// （本机任何桌面宿主 listen 固定管道时，原测试步骤③ 的 Standalone
/// 断言被打穿——P487-2 间歇红根因）。生产行为零变化。
pub fn adjudicate_on(pipe: &str, args: &[String], broker_probe_timeout_ms: u32) -> EntryPoint {
    // ① 孵化标记。
    for arg in args {
        if let Some(pipe) = arg.strip_prefix("--autodesk-client=") {
            return EntryPoint::Client {
                pipe: pipe.to_string(),
            };
        }
    }
    // ② broker 探测（连上即关 = ping；broker 侧吞空连接）。
    if transport::connect(pipe, broker_probe_timeout_ms).is_ok() {
        return EntryPoint::Broker;
    }
    // ③ 独立。
    EntryPoint::Standalone
}

/// broker 服务（孵化名额分配 + per-app 管道中转）。
pub struct Broker {
    pipe_name: String,
    next_id: AtomicU64,
    stopped: Arc<AtomicBool>,
}

impl Broker {
    /// 生产构造（固定 [`BROKER_PIPE`]）。
    pub fn new() -> Self {
        Self::on_pipe(BROKER_PIPE.to_string())
    }

    /// 指定管道名构造（测试 pid 后缀防串扰）。
    pub fn on_pipe(pipe_name: String) -> Self {
        Self {
            pipe_name,
            next_id: AtomicU64::new(0),
            stopped: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stopped)
    }

    /// 接一连接：空连接（探测 ping）返回 Ok(None)；真实请求返回
    /// [`Incubation`]。阻塞——调用方放独立线程。Plan 500：请求记录第三
    /// 字段携带帧模式（`incubate␟<name>␟<mode>`，mode = `queue` |
    /// `pixels` | `pixels:auto`——后者 = auto 探测降级，宿主据此记观测行；
    /// 缺席 = queue，旧 child 向后兼容）。
    ///
    /// PLAN-694 T-01（方言对齐宿主半）：**双动词受理**（rqhost
    /// `parse_adopt_record` 同式）——`adopt␟<name>`（desktop 模式 exe 直连
    /// 的连接面）与 `incubate␟<name>[␟<mode>]`（既有孵化方言零变化）皆
    /// 受理；应答动词**镜像请求**（客户端按动词过滤——
    /// `request_incubation_render` 认 incubate、`rqhost::adopt` 认 adopt），
    /// per-app 管道分配与转连等待两形态同构。
    pub fn serve_once(&mut self) -> Result<Option<Incubation>, TransportError> {
        let listener = transport::listen(&self.pipe_name)?;
        let mut client = listener.wait_connect()?;
        // 读请求；100ms 无请求 = 探测 ping（连上即关）→ 吞掉重听。
        let request = match client.recv_wait(100) {
            Some(Ok(msg)) => msg,
            _ => return Ok(None),
        };
        let record = match &request {
            ProtocolMsg::Control(ControlMsg::DesktopBus { record, .. }) => record,
            _ => return Ok(None),
        };
        let mut parts = record.split('\u{1f}');
        let (verb, name) = match (parts.next(), parts.next()) {
            (Some(v @ ("adopt" | "incubate")), Some(name)) if !name.is_empty() => (v, name.to_owned()),
            _ => return Err(TransportError::Io("bad incubate record".into())),
        };
        let render = record
            .split('\u{1f}')
            .nth(2)
            .map(RequestedRender::parse)
            .unwrap_or_default();
        let n = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let pipe_name = format!("{}-app-{n}", self.pipe_name);
        let app_listener = transport::listen(&pipe_name)?;
        let reply = ProtocolMsg::Control(ControlMsg::DesktopBus {
            wid: 0,
            record: format!("{verb}\u{1f}{pipe_name}"),
        });
        client.send(&reply)?;
        let end = app_listener.wait_connect()?;
        Ok(Some(Incubation {
            name,
            pipe_name,
            end,
            render,
            // PLAN-053 T-05：`adopt` = 外部 rqhost 客户端（自持 VM/组件，
            // D1 客户端权威）——宿主零装载激活；`incubate` = 既有孵化方言
            //（宿主经注册表装载）。
            adopt: verb == "adopt",
        }))
    }
}

/// 一次孵化落成的宿主侧材料（Plan 500：含帧模式位 + auto 降级标记）。
pub struct Incubation {
    /// Rendezvous identity; validate it against a pending launch before accepting Hello.
    pub name: String,
    pub pipe_name: String,
    pub end: Box<dyn Transport + Send>,
    pub render: RequestedRender,
    /// PLAN-053 T-05：true = `adopt` 外部 rqhost 客户端（宿主零装载）。
    pub adopt: bool,
}

/// 孵化请求的渲染模式字段（`queue` | `pixels` | `pixels:auto`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RequestedRender {
    pub mode: super::message::FrameMode,
    /// true = auto 探测降级（宿主记观测行）。
    pub auto_downgraded: bool,
}

impl RequestedRender {
    fn parse(field: &str) -> Self {
        let field = field.trim();
        if let Some(base) = field.strip_suffix(":auto") {
            return Self {
                mode: parse_mode_name(base),
                auto_downgraded: true,
            };
        }
        Self {
            mode: parse_mode_name(field),
            auto_downgraded: false,
        }
    }

    /// 编码为请求记录第三字段值。
    pub fn to_field(self) -> String {
        let base = match self.mode {
            super::message::FrameMode::Commands => "queue",
            super::message::FrameMode::Pixels => "pixels",
        };
        if self.auto_downgraded {
            format!("{base}:auto")
        } else {
            base.to_string()
        }
    }
}

fn parse_mode_name(name: &str) -> super::message::FrameMode {
    match name.trim().to_lowercase().as_str() {
        "pixels" => super::message::FrameMode::Pixels,
        _ => super::message::FrameMode::Commands,
    }
}

/// app 侧孵化请求：连 broker → 上报 app 名 → 收 per-app 管道名 → 转连。
/// 返回 (per-app 管道名, app 侧协议端点)。
pub fn request_incubation(
    broker_pipe: &str,
    app_name: &str,
    timeout_ms: u32,
) -> Result<(String, Box<dyn Transport + Send>), TransportError> {
    request_incubation_render(
        broker_pipe,
        app_name,
        RequestedRender::default(),
        timeout_ms,
    )
}

/// Plan 500：带帧模式位的孵化请求（`--render` 裁决链的落点——child 把
/// 解析后的二态模式 + auto 降级标记随记录上报，宿主据此定档 shm 槽尺寸
/// 与 Welcome 模式位）。
pub fn request_incubation_render(
    broker_pipe: &str,
    app_name: &str,
    render: RequestedRender,
    timeout_ms: u32,
) -> Result<(String, Box<dyn Transport + Send>), TransportError> {
    let mut broker_end = transport::connect(broker_pipe, timeout_ms)?;
    let ask = ProtocolMsg::Control(ControlMsg::DesktopBus {
        wid: 0,
        record: format!("incubate\u{1f}{app_name}\u{1f}{}", render.to_field()),
    });
    broker_end.send(&ask)?;
    let reply = broker_end
        .recv_wait(timeout_ms)
        .ok_or(TransportError::Eof)?
        .map_err(TransportError::Codec)?;
    let pipe_name = match reply {
        ProtocolMsg::Control(ControlMsg::DesktopBus { record, .. }) => record
            .split_once('\u{1f}')
            .filter(|(verb, _)| *verb == "incubate")
            .map(|(_, name)| name.to_string())
            .ok_or_else(|| TransportError::Io("bad incubate reply".into()))?,
        _ => return Err(TransportError::Io("bad incubate reply".into())),
    };
    let end = transport::connect(&pipe_name, timeout_ms)?;
    Ok((pipe_name, end))
}

