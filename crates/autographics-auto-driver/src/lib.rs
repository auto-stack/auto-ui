use std::time::Instant;

pub mod age_session;
pub mod camera_sample;
#[cfg(windows)]
pub mod ac_asset;
#[cfg(windows)]
pub mod a2r_asset;
#[cfg(windows)]
pub use ac_asset::AssetProfile;
pub mod tilemap;
pub mod tilemap_v2;
pub mod studio2d;
pub mod window2d;
pub mod scene_asset;
pub mod procedural_scene;
pub mod lighting_env_scene;
use age_session::AgeSession;
#[derive(Clone, Copy, Debug)]
pub enum Scalar {
    Int(i32),
    Float(f32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultKind {
    Int,
    Float,
    Unit,
}
#[derive(Debug)]
pub enum Progress {
    Pending,
    Complete(Option<Scalar>),
}
pub struct Session {
    age: Option<AgeSession>,
    pub compile_us: u128,
    pub calls: u64,
    pub yielded: u64,
    pub max_call_steps: u64,
    pub max_call_slices: usize,
}
impl Session {
    pub fn new(source: &str) -> Result<Self, String> {
        Self::new_with_diagnostics(source, |stage, e| format!("{stage}: {e:?}"))
    }
    pub fn new_with_diagnostics(
        source: &str,
        map: impl Fn(&str, &auto_diagnostics::error::AutoError) -> String,
    ) -> Result<Self, String> {
        let now = Instant::now();
        // S2：先试 AGE 面（`node …` 声明）。成功即 typed 宿主；普通 scalar 源
        // 照旧走旧 parser/VM 路径。
        // R64-2：AGE 形状 = 行首 `node <Ident>`（注释/字符串里的 `node` 不算），
        // 这样坏 AGE 源仍能拿到共享 verify 的具名诊断，而旧源（模块级 `var`
        // 宿主脚本、注释含 `node`）不会被误判。
        let age_shape = source.lines().any(|line| {
            let trimmed = line.trim_start();
            let Some(rest) = trimmed.strip_prefix("node ") else {
                return false;
            };
            let head = rest.trim_start();
            head.chars()
                .next()
                .map(|c| c.is_ascii_alphabetic() || c == '_')
                .unwrap_or(false)
        });
        if age_shape {
            match AgeSession::open(source, 0) {
                Ok(age) => {
                    return Ok(Self {
                        age: Some(age),
                        compile_us: now.elapsed().as_micros(),
                        max_call_steps: 0,
                        max_call_slices: 0,
                        calls: 0,
                        yielded: 0,
                    });
                }
                Err(ds) => {
                    return Err(ds.join("; "));
                }
            }
        }
        Err("ace.driver/vm-retired: legacy AutoVM Session::new is retired; use Session::new_age".into())
    }
    pub fn closed(&self) -> bool {
        self.age.is_none()
    }
    pub fn close(&mut self) {
        self.age = None;
    }

    /// PLAN-981（S2）：本 Session 是否是 AGE typed 宿主。
    pub fn is_age(&self) -> bool {
        self.age.is_some()
    }

    /// 打开一个带**场景**（Tick/消息）与实例数的 AGE Session（driver 内部/测试用）。
    pub fn new_age_with(
        source: &str,
        instances: usize,
        ops: Vec<ace_core::source::age_component::ScenarioOp>,
    ) -> Result<Self, String> {
        let now = Instant::now();
        let age = AgeSession::open_with(source, instances, ops).map_err(|ds| ds.join("; "))?;
        Ok(Self {
            age: Some(age),
            compile_us: now.elapsed().as_micros(),
            max_call_steps: 0,
            max_call_slices: 0,
            calls: 0,
            yielded: 0,
        })
    }
    /// 同 PID 的 AGE body 更新（成功才递增 generation；坏编辑保留旧代）。
    pub fn update_age_body(&mut self, source: &str) -> Result<u64, String> {
        match self.age.as_mut() {
            Some(a) => a.update_body(source).map_err(|ds| ds.join("; ")),
            None => Err("this session is not an AGE session".into()),
        }
    }

    /// AGE Session 的逻辑身份与 **body 代数**（同 PID 更新不换 pid）。
    pub fn age_identity(&self) -> Result<(u64, u64), String> {
        self.age
            .as_ref()
            .map(|a| (a.pid(), a.body_generation()))
            .ok_or_else(|| "this session is not an AGE session".into())
    }

    /// 已应用的调度次数（tick/send）。
    pub fn age_dispatches(&self) -> Result<u64, String> {
        self.age
            .as_ref()
            .map(|a| a.generation())
            .ok_or_else(|| "this session is not an AGE session".into())
    }

    /// 生命周期 oracle（Tick/Frame 不随出口倍增）。
    pub fn age_lifecycle(
        &self,
        ticks: u32,
        frames: u32,
    ) -> Result<ace_core::source::age_package::AgeLifecycleBudget, String> {
        self.age
            .as_ref()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .lifecycle(ticks, frames)
    }

    /// 按实例观察真实值（AV 执行链，不手写玩法）。
    pub fn age_observe(&self) -> Result<age_session::ObservedAgePackage, String> {
        self.age
            .as_ref()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .observe()
    }

    /// R63-1：追加 Tick 调度（进程内重跑受检场景，无工具链）。
    pub fn age_tick(&mut self, n: u32) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .tick(n)
            .map_err(|ds| ds.join("; "))
    }

    /// R63-1：投递作者消息，触发 `on <Msg>` 回调。
    pub fn age_send(&mut self, msg: &str) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .send(msg)
            .map_err(|ds| ds.join("; "))
    }

    /// PLAN-981 B-W1（IF-981-EVENT-PAYLOAD-B）：带载荷投递（typed 值经唯一
    /// verify、一次求值、按位绑定；载荷变体不能再用空 `age_send` 派发）。
    pub fn age_send_args(
        &mut self,
        msg: &str,
        args: &[ace_core::source::age_component::InitialValue],
    ) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .send_args(msg, args)
            .map_err(|ds| ds.join("; "))
    }

    /// R63-1：资源事实（名字/端口/模块）。
    pub fn age_resources(&self) -> Result<Vec<(String, String, String)>, String> {
        self.age
            .as_ref()
            .map(|a| a.resources())
            .ok_or_else(|| "this session is not an AGE session".to_string())
    }

    /// R63-1：按已声明出口回答布局请求（不兼容具名拒）。
    pub fn age_request_layout(
        &self,
        request: ace_core::source::age_package::AgeViewRequest,
    ) -> Result<ace_core::source::age_package::AgeViewExit, String> {
        self.age
            .as_ref()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .request_layout(request)
            .map_err(|e| format!("{}: {}", e.code, e.message))
    }

    /// R63-1：停止（冻结最后观察值）。
    pub fn age_stop(&mut self) -> Result<(), String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .stop()
    }

    /// R63-1：恢复（同 PID，Start 重新为 1）。
    pub fn age_restart(&mut self) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .restart()
            .map_err(|ds| ds.join("; "))
    }

    /// R64-10：显式 Run（open 算第一次）；返回 Run 计数。
    pub fn age_run(&mut self) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .run()
            .map_err(|ds| ds.join("; "))
    }

    /// R64-10：Run/Stop 账面（runs == stops 表示没有悬挂运行句柄）。
    pub fn age_run_stop_balance(&self) -> Result<(u64, u64, bool), String> {
        self.age
            .as_ref()
            .map(|a| a.run_stop_balance())
            .ok_or_else(|| "this session is not an AGE session".to_string())
    }
    /// PLAN-981（B-LANGUAGE-V）：某组件 view 事件绑定事实 `(key, msg, span)`。
    pub fn age_view_events(
        &self,
        component: usize,
    ) -> Result<Vec<(String, String, (usize, usize))>, String> {
        self.age
            .as_ref()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .view_events_of(component)
    }

    /// R63-1：Session 是否处于停止态。
    pub fn age_is_stopped(&self) -> Result<bool, String> {
        self.age
            .as_ref()
            .map(|a| a.is_stopped())
            .ok_or_else(|| "this session is not an AGE session".to_string())
    }
    // ---- R64-3：多组件宿主面 ----

    pub fn age_component_count(&self) -> Result<usize, String> {
        self.age
            .as_ref()
            .map(|a| a.component_count())
            .ok_or_else(|| "this session is not an AGE session".to_string())
    }

    pub fn age_component_names(&self) -> Result<Vec<String>, String> {
        self.age
            .as_ref()
            .map(|a| a.component_names())
            .ok_or_else(|| "this session is not an AGE session".to_string())
    }

    pub fn age_observe_component(
        &self,
        index: usize,
    ) -> Result<age_session::ObservedAgeComponent, String> {
        self.age
            .as_ref()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .observe_component(index)
    }

    pub fn age_exits_of(
        &self,
        index: usize,
    ) -> Result<Vec<ace_core::source::age_package::AgeViewExit>, String> {
        self.age
            .as_ref()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .exits_of(index)
    }

    pub fn age_request_layout_for(
        &self,
        index: usize,
        request: ace_core::source::age_package::AgeViewRequest,
    ) -> Result<ace_core::source::age_package::AgeViewExit, String> {
        self.age
            .as_ref()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .request_layout_for(index, request)
            .map_err(|e| format!("{}: {}", e.code, e.message))
    }

    pub fn age_tick_instance(&mut self, instance: usize, n: u32) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .tick_instance(instance, n)
            .map_err(|ds| ds.join("; "))
    }

    pub fn age_send_to(&mut self, instance: usize, msg: &str) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .send_to(instance, msg)
            .map_err(|ds| ds.join("; "))
    }

    /// PLAN-981 B-W1（组件级调度）：把 unit 消息定向到**第 `node` 个组件**的
    /// 指定实例（`ForNode` 场景扩展；双组件 2:1 由宿主队列表达）。
    pub fn age_send_to_component(
        &mut self,
        node: usize,
        instance: usize,
        msg: &str,
    ) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .send_to_component(node, instance, msg)
            .map_err(|ds| ds.join("; "))
    }

    /// PLAN-981 B-W1：组件级**带载荷**定向（同 [`Self::age_send_to_component`]
    /// 加 typed 载荷）。
    pub fn age_send_args_to_component(
        &mut self,
        node: usize,
        instance: usize,
        msg: &str,
        args: &[ace_core::source::age_component::InitialValue],
    ) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .send_args_to_component(node, instance, msg, args)
            .map_err(|ds| ds.join("; "))
    }

    /// PLAN-981 B-W1（R64-10 异步面）：启动 AGE 异步（票钉住 pid + body 代数）。
    pub fn age_spawn_async(
        &mut self,
        completion_msg: &str,
        task_src: &str,
    ) -> Result<age_session::AgeAsyncTicket, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .spawn_async(completion_msg, task_src)
            .map_err(|ds| ds.join("; "))
    }

    /// PLAN-981 B-W1：等待异步完成（ACE scheduler 真实执行 + 代际纪律回写）。
    pub fn age_await_async(
        &mut self,
        ticket: age_session::AgeAsyncTicket,
    ) -> Result<age_session::AgeAsyncOutcome, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .await_async(ticket)
            .map_err(|ds| ds.join("; "))
    }

    /// PLAN-981 B-W1（R64-10）：异步票账面（spawned / settled / pending）。
    pub fn age_async_balance(&self) -> Result<(u64, u64, u64), String> {
        self.age
            .as_ref()
            .map(|a| a.async_balance())
            .ok_or_else(|| "this session is not an AGE session".to_string())
    }

    /// PLAN-981 B-W1：定向实例的带载荷投递（同 [`Self::age_send_args`]）。
    pub fn age_send_args_to(
        &mut self,
        instance: usize,
        msg: &str,
        args: &[ace_core::source::age_component::InitialValue],
    ) -> Result<u64, String> {
        self.age
            .as_mut()
            .ok_or_else(|| "this session is not an AGE session".to_string())?
            .send_args_to(instance, msg, args)
            .map_err(|ds| ds.join("; "))
    }
    /// 主组件的呈现出口。
    pub fn age_exit(&self) -> Result<ace_core::source::age_package::AgeViewExit, String> {
        self.age
            .as_ref()
            .map(|a| a.exit())
            .ok_or_else(|| "this session is not an AGE session".into())
    }
    pub fn start(
        &mut self,
        _name: &str,
        _args: &[Scalar],
        _kind: ResultKind,
    ) -> Result<Progress, String> {
        if self.age.is_some() {
            return Err(
                "this is an AGE session; use age_observe/age_lifecycle/update_age_body".into(),
            );
        }
        Err("ace.driver/vm-retired: legacy AutoVM callback execution is retired".into())
    }
    pub fn pump(&mut self) -> Result<Progress, String> {
        Err("ace.driver/vm-retired: legacy AutoVM callback execution is retired".into())
    }
    pub fn call(
        &mut self,
        name: &str,
        args: &[Scalar],
        kind: ResultKind,
    ) -> Result<Option<Scalar>, String> {
        match self.start(name, args, kind)? {
            Progress::Pending => self.pump().map(|_| None),
            Progress::Complete(v) => Ok(v),
        }
    }
    pub fn int(&mut self, name: &str, args: &[Scalar]) -> Result<i32, String> {
        match self.call(name, args, ResultKind::Int)? {
            Some(Scalar::Int(v)) => Ok(v),
            _ => Err("expected int".into()),
        }
    }
    pub fn float(&mut self, name: &str, args: &[Scalar]) -> Result<f32, String> {
        match self.call(name, args, ResultKind::Float)? {
            Some(Scalar::Float(v)) => Ok(v),
            _ => Err("expected float".into()),
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.close()
    }
}
pub mod output;
impl Session {
    pub fn heap_objects(&self) -> usize {
        0
    }
    pub fn globals_with_prefix(&self, _prefix: &str) -> usize {
        0
    }
    pub fn owner_probe(&self) -> impl Fn() -> bool {
        || false
    }
}
pub mod consumer;
pub mod host;

pub mod script;

pub mod squash;

pub mod authoring;
pub mod m1_evidence;
pub mod node_mixed;
pub mod node_mixed_host;
pub mod node_mixed_regions;
pub mod node_mixed_regions_host;
pub mod node_ui;
pub mod research;
pub mod squash_host;
