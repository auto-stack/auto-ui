use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use ace_av::age_package::live_session::{
    ParkedStep, ParkedWidgetEvent, WidgetLazyConfig, WidgetLazyStats, WidgetProgram, WidgetSession,
    WidgetStoreLease, WidgetStoreOwner, PARKED,
};
use ace_core::source::age_package::{
    compile_age_package_widget_runtime, AgePackageCompilation, AgePackageComponent,
    AgePackageDescription, AgeWidgetProperty, AgeWidgetRefs, TODO_SERVICE_BINDING,
    WIDGET_CONTEXT_BINDING,
};
use ace_core::source::packages::PACKAGES_CAPABILITY;
use auto_host_runtime::file_session::FileSession;

use super::{
    file_open, frame, frame_limits, AceStateValue, CheckedFileDialogIo, FileDirectoryBinding, FileMutationBinding, FileOpenBinding,
    LegacyWidgetAlias, PackageFrame, PackageModuleInput,
};

pub(super) struct LivePackage {
    description: AgePackageDescription,
    widget_refs: AgeWidgetRefs,
    program: Arc<WidgetProgram>,
    root: usize,
    timers: usize,
    live_children: bool,
    /// PLAN-110：子→父转发进来的根消息（桥排空后按 checked dispatch 重放）。
    root_forwards: std::sync::Mutex<Vec<(String, Vec<ace_av::age_component::ComponentFieldValue>)>>,
}

pub(super) struct MountedWidget {
    session: WidgetSession,
    /// PLAN-120: the FileDialog host mailbox for this mount (one model per
    /// rendered package-widget instance).
    file_dialog: CheckedFileDialogIo,
}

pub(super) struct LiveEvent<'a> {
    pub instance: &'a [usize],
    pub message: &'a str,
    pub args: &'a [AceStateValue],
    /// PLAN-110：键入先写回 `value: .field` 绑定的（字段, 全文），再派发。
    pub input: Option<(&'a str, &'a str)>,
    /// PLAN-110（Q8）：记录载荷（字段按声明序），经 `dispatch_fields` 派发。
    pub record: Option<&'a [ace_av::age_component::ComponentFieldValue]>,
    pub fixture_patches: &'a [(String, ace_av::age_component::ComponentFieldValue)],
}

#[derive(Clone, Copy)]
pub(super) struct LiveBindings<'a> {
    pub file: Option<&'a FileSession>,
    pub directory: Option<&'a FileDirectoryBinding>,
    pub mutation: Option<&'a FileMutationBinding>,
    pub open: Option<&'a FileOpenBinding>,
}

/// PLAN-1134（T-02）：交给实例 owner 的一个事件（同实例已有事件在途时到达）。
#[derive(Clone)]
pub(super) struct OwnedEvent {
    pub instance: Vec<usize>,
    pub message: String,
    pub args: Vec<AceStateValue>,
    /// 桥侧事件台账里本事件的序号（结算终态用）。
    pub seq: u64,
    /// PLAN-110：键入先写回的 `(字段, 全文)`（owner 排队时不丢）。
    pub input: Option<(String, String)>,
    /// PLAN-110（Q8）：记录载荷（字段按声明序）。
    pub record: Option<Vec<ace_av::age_component::ComponentFieldValue>>,
    pub fixture_patches: Vec<(String, ace_av::age_component::ComponentFieldValue)>,
}

/// PLAN-1134（T-02）：实例 owner 产出的一项结果（每项对应一个事件的终态）。
pub(super) enum OwnerProgress {
    /// 事件已提交并建帧（可能在另一个事件仍在途期间）。
    Committed {
        message: String,
        seq: u64,
        frame: PackageFrame,
        /// 挂起期间被并发改写、本事件零提交的字段（空 = 无冲突）。
        conflicts: Vec<String>,
    },
    Failed {
        message: String,
        seq: u64,
        error: String,
    },
    /// owner 即将退出（最后一项结果之后）：桥侧据此在同一次轮询里回收线程，
    /// 让"最后一帧已发布"与"该实例不再在途"同时成立。
    Exit,
}

type OwnerQueue = Arc<Mutex<VecDeque<OwnedEvent>>>;
type OwnerOutbox = Arc<Mutex<VecDeque<OwnerProgress>>>;

pub(super) struct OwnerHandle {
    pub queue: OwnerQueue,
    pub outbox: OwnerOutbox,
    /// 当前**忙**（挂起等 HTTP、或正在执行段）的事件数：非零 = owner 不会很快退出，
    /// 桥侧不必等它的退出标记。
    pub parked: Arc<AtomicUsize>,
    pub worker: Option<std::thread::JoinHandle<Result<(), String>>>,
}

// A mount owns all of its AV cells and arena handles. Its shared program is
// immutable, and no AV reference leaves the lock protecting the mount.
unsafe impl Send for MountedWidget {}

impl LivePackage {
    pub(super) fn uses_http(&self) -> bool {
        self.program.uses_http()
    }

    /// A checked frame may omit model fields (for example list cells).
    /// Never treat its scalar subset as proof that the full model is scalar.
    pub(super) fn exposes_root_model(&self, frame: &PackageFrame) -> bool {
        self.description.components[self.root].fields.iter().all(|(field, _)| {
            frame.states.iter().any(|(name, _)| name == field)
        })
    }

    pub(super) fn has_root_init(&self) -> bool {
        self.description.components[self.root].handler_msgs.iter().any(|msg| msg == "Init")
    }

    pub(super) fn owns_imported_store(&self) -> bool {
        !self.description.components[self.root].imported_stores.is_empty()
    }

    pub(super) fn lazy_stats(&self) -> Option<WidgetLazyStats> {
        self.program.lazy_stats()
    }

    pub(super) fn cache_parts(
        &self,
    ) -> (&Arc<WidgetProgram>, &AgePackageDescription, &AgeWidgetRefs, usize, usize, bool) {
        (
            &self.program,
            &self.description,
            &self.widget_refs,
            self.root,
            self.timers,
            self.live_children,
        )
    }

    pub(super) fn from_cached(
        description: AgePackageDescription,
        widget_refs: AgeWidgetRefs,
        program: Arc<WidgetProgram>,
        root: usize,
        timers: usize,
        live_children: bool,
    ) -> Self {
        Self {
            description,
            widget_refs,
            program,
            root,
            timers,
            live_children,
            root_forwards: Default::default(),
        }
    }

    pub(super) fn prepare_from_compiled(
        compiled: &AgePackageCompilation,
        entry: &str,
        component: &AgePackageComponent,
    ) -> Result<Option<Self>, String> {
        Self::prepare_from_compiled_with(compiled, entry, component, None)
    }

    pub(super) fn prepare_from_compiled_lazy(
        compiled: &AgePackageCompilation,
        entry: &str,
        component: &AgePackageComponent,
        lazy_config: WidgetLazyConfig,
    ) -> Result<Option<Self>, String> {
        Self::prepare_from_compiled_with(compiled, entry, component, Some(lazy_config))
    }

    fn prepare_from_compiled_with(
        compiled: &AgePackageCompilation,
        entry: &str,
        component: &AgePackageComponent,
        lazy_config: Option<WidgetLazyConfig>,
    ) -> Result<Option<Self>, String> {
        if (component.fields.is_empty() && !component.requests_navigation) || !component.params.is_empty() {
            return Ok(None);
        }
        let mut requires_child_state = false;
        let uses_context = |node: &AgePackageComponent| {
            node.members.iter().any(|row| row.role == "bind" && row.name == WIDGET_CONTEXT_BINDING)
        };
        let has_todo_service = component.members.iter()
            .any(|row| row.role == "bind" && row.name == TODO_SERVICE_BINDING);
        let has_shared_store = !component.imported_stores.is_empty();
        let mut needs_current_models = has_todo_service || has_shared_store ||
            component.emits_outbound || component.has_watches || component.requests_focus
            || component.requests_navigation || uses_context(component);
        for site in compiled.widget_refs.values().flatten() {
            let child = compiled
                .description
                .components
                .iter()
                .find(|node| node.module == site.module && node.name == site.node)
                .ok_or("unknown checked child widget")?;
            requires_child_state |= !child.fields.is_empty()
                || child.handler_msgs.len() != child.handler_forwards.len()
                || site
                    .properties
                    .iter()
                    .any(|property| !matches!(property, AgeWidgetProperty::Message { .. }));
            needs_current_models |= child.emits_outbound
                || child.has_watches
                || child.requests_focus
                || child.requests_navigation
                || uses_context(child)
                || child.members.iter().any(|row| row.role == "timer");
        }
        let _ = (requires_child_state, needs_current_models);
        let root = compiled
            .description
            .components
            .iter()
            .position(|node| node.module == entry)
            .ok_or("missing checked widget root")?;
        let timers = compiled
            .widget_runtime
            .iter()
            .find(|runtime| runtime.node == root)
            .ok_or("missing checked widget runtime")?
            .timers
            .len();
        let program = match lazy_config {
            Some(config) => WidgetProgram::prepare_lazy(compiled, entry, config)?,
            None => WidgetProgram::prepare(compiled, entry)?,
        };
        let live_children = program.has_live_children();
        if requires_child_state && !live_children {
            return Ok(None);
        }
        Ok(Some(Self {
            description: compiled.description.clone(),
            widget_refs: compiled.widget_refs.clone(),
            program,
            root,
            timers,
            live_children,
            root_forwards: Default::default(),
        }))
    }

    #[allow(dead_code)]
    pub(super) fn prepare(
        units: &[PackageModuleInput],
        entry: &str,
        alias: LegacyWidgetAlias,
        ordinary: &AgePackageCompilation,
        component: &AgePackageComponent,
    ) -> Result<Option<Self>, String> {
        let _ = ordinary;
        let compiled = match compile_age_package_widget_runtime(
            units,
            entry,
            alias,
            &[PACKAGES_CAPABILITY.into(), "av.text.scan/1".into()],
        ) {
            Ok(compiled) => compiled,
            Err(diagnostics)
                if diagnostics.iter().all(|diagnostic| {
                    diagnostic.code.starts_with("source.age.widget-runtime-")
                }) =>
            {
                if std::env::var_os("AUTO_UI_PACKAGE_DIAG").is_some() {
                    for diagnostic in &diagnostics {
                        eprintln!(
                            "[widget-runtime] {}: {} @{}..{}",
                            diagnostic.code,
                            diagnostic.message,
                            diagnostic.span.start,
                            diagnostic.span.end
                        );
                    }
                }
                return Ok(None)
            }
            Err(diagnostics) => {
                if std::env::var_os("AUTO_UI_PACKAGE_DIAG").is_some() {
                    for (index, unit) in units.iter().enumerate() {
                        eprintln!(
                            "[package-diag] unit {index} {}::{} bytes={}",
                            unit.package,
                            unit.id,
                            unit.source.len()
                        );
                    }
                    for diagnostic in &diagnostics {
                        eprintln!(
                            "[package-diag] {}: {} @{}..{}",
                            diagnostic.code,
                            diagnostic.message,
                            diagnostic.span.start,
                            diagnostic.span.end
                        );
                        for unit in units {
                            let len = unit.source.len();
                            if diagnostic.span.end > len {
                                continue;
                            }
                            let slice = unit
                                .source
                                .get(diagnostic.span.start..diagnostic.span.end)
                                .unwrap_or("<non-boundary>");
                            eprintln!(
                                "[package-diag]   {}::{} => {:?}",
                                unit.package, unit.id, slice
                            );
                        }
                    }
                }
                return Err(super::package_diagnostic(&diagnostics));
            }
        };
        Self::prepare_from_compiled(&compiled, entry, component)
    }

    pub(super) fn mount(
        &self,
        generation: u64,
        preferences: &[auto_ui_dialect::preferences::PreferenceBinding],
        backend: Option<Arc<crate::native_proxy::FileBackendSession>>,
        store: Option<(&WidgetStoreOwner, &str)>,
        bindings: LiveBindings<'_>,
    ) -> Result<(Arc<Mutex<MountedWidget>>, Vec<Arc<WidgetStoreLease>>, PackageFrame), String> {
        let limits = frame_limits();
        let viewport = viewport_width();
        // PLAN-120 (T-14)：控件内建读回通道（进程级共享 provider；会话创建后、
        // 首次派发前注入，装载期 handler 也能读编辑器/控制台）。
        let widget_host = crate::ui::ace_widget_host::UiWidgetHostProvider::shared();
        let mut file_dialog = CheckedFileDialogIo::default();
        let restore = |session: &WidgetSession, file_dialog: &mut CheckedFileDialogIo| {
            for (message, value) in super::preferences::restore(preferences) {
                session.dispatch(message, &[ace_av::age_component::ComponentFieldValue::Str(value)], &limits)?;
            }
            self.update_session(session, file_dialog, 1, None, bindings, &limits)
        };
        let (session, frame) = if let Some((owner, instance)) = store {
            let session = self.program.link_routed(generation, viewport, owner, instance)?;
            session.set_widget_host(Arc::clone(&widget_host));
            let mut start = || session.start_routed(&limits, || restore(&session, &mut file_dialog));
            let frame = if self.uses_http() {
                session.with_http_worker(
                    Arc::new(Mutex::new(crate::ui::ace_state_bridge::UiHttpProvider::with_backend(backend))),
                    Arc::new(AtomicBool::new(false)), crate::ui::ace_state_bridge::checked_http_timeout(), start,
                )?
            } else {
                start()?
            };
            (session, frame)
        } else if self.uses_http() {
            let session = self.program.open_with_http_worker_and_host(
                generation,
                viewport,
                &limits,
                Arc::new(Mutex::new(crate::ui::ace_state_bridge::UiHttpProvider::with_backend(backend))),
                Arc::clone(&widget_host),
                crate::ui::ace_state_bridge::checked_http_timeout(),
            )?;
            let frame = session.transaction(|| restore(&session, &mut file_dialog))?;
            (session, frame)
        } else {
            // PLAN-120（T-14）：入口/初始化执行期就读控件内建的 app（041 的
            // store `.Init` 读 `Env.get(…)`）必须**在 start 之前**挂好通道。
            let session = self.program.open_with_viewport_host(
                generation,
                viewport,
                &limits,
                Arc::clone(&widget_host),
            )?;
            let frame = session.transaction(|| restore(&session, &mut file_dialog))?;
            (session, frame)
        };
        let leases = session.store_leases();
        Ok((Arc::new(Mutex::new(MountedWidget { session, file_dialog })), leases, frame))
    }

    pub(super) fn refresh_store(
        &self,
        mount: &Mutex<MountedWidget>,
        revision: u64,
        bindings: LiveBindings<'_>,
    ) -> Result<Option<PackageFrame>, String> {
        let mut mounted = mount.lock().map_err(|_| "checked widget mount is unavailable")?;
        let MountedWidget { session, file_dialog } = &mut *mounted;
        let session: &WidgetSession = session;
        if !session.routed_store_changed()? {
            return Ok(None);
        }
        let limits = frame_limits();
        session.set_viewport_width(viewport_width());
        session.routed_transaction(&limits, || {
            self.update_session(session, file_dialog, revision, None, bindings, &limits)
        }).map(Some)
    }

    fn frame(&self, session: &WidgetSession, revision: u64) -> Result<PackageFrame, String> {
        let limits = frame_limits();
        let view = session.package_view(&self.description, &self.widget_refs, &limits)?;
        let states = states(session)?;
        let timers = (0..self.timers)
            .map(|index| session.timer_enabled(index, &limits))
            .collect::<Result<Vec<_>, _>>()?;
        let mut frame = frame::assemble(
            &self.description,
            &self.widget_refs,
            self.root,
            revision,
            view,
            states,
            timers,
            self.live_children,
        )?;
        // PLAN-118（T-03）：画布场景数据道——按 canvas 元素的 `scene` 名从
        // live 会话读回五平行列表并解析成 CanvasScene（渲染与 onhit 命中
        // 共用的数据面）。
        {
            let view = frame.view().to_vec();
            let mut path = Vec::new();
            let mut found = Vec::new();
            collect_canvas_scenes(session, &view, &mut path, &mut found)?;
            for (path, scene) in found {
                frame.set_scene(path, scene);
            }
        }
        // PLAN-1135: the children that wait for a visible range.
        frame.viewports = session.child_instances().into_iter().filter_map(|child| {
            child.viewport_handler.map(|handler| crate::ui::ace_package_bridge::PackageViewport {
                position: child.position,
                node: child.node,
                handler,
            })
        }).collect();
        frame.focus_requests = session.take_focus_requests();
        frame.navigation_requests = session.take_navigation_requests();
        if self.live_children {
            frame.child_timers = session.child_timers().into_iter().map(|timer| frame::ChildTimer {
                key: frame::ChildTimerKey {
                    owner: frame::ChildTimerOwner::Live(timer.mount),
                    message: timer.message,
                    every_ms: timer.every_ms,
                },
                node: timer.node,
                instance: timer.component,
                anchor: self.description.components[timer.node].head_span.start,
            }).collect();
        }
        Ok(frame)
    }

    pub(super) fn todo_reply(
        &self,
        mount: &Mutex<MountedWidget>,
        revision: u64,
        message: &str,
        value: ace_av::age_package::live_session::HostInput,
    ) -> Result<PackageFrame, String> {
        let mounted = mount.lock().map_err(|_| "checked widget mount is unavailable")?;
        let session = &mounted.session;
        let limits = frame_limits();
        session.routed_transaction(&limits, || {
            session.todo_service_reply(message, value, &limits)?;
            self.frame(session, revision)
        })
    }

    pub(super) fn update(
        &self,
        mount: &Mutex<MountedWidget>,
        revision: u64,
        event: Option<LiveEvent<'_>>,
        bindings: LiveBindings<'_>,
        http: Option<(Arc<AtomicBool>, Option<Arc<crate::native_proxy::FileBackendSession>>)>,
    ) -> Result<PackageFrame, String> {
        let mut mounted = mount
            .lock()
            .map_err(|_| "checked widget mount is unavailable")?;
        let MountedWidget { session, file_dialog } = &mut *mounted;
        let session: &WidgetSession = session;
        session.set_viewport_width(viewport_width());
        let limits = frame_limits();
        let update = || session.routed_transaction(&limits, || {
            self.update_session(session, file_dialog, revision, event, bindings, &limits)
        });
        let result = match http {
            Some((cancel, backend)) => session.with_http_worker(
                Arc::new(Mutex::new(crate::ui::ace_state_bridge::UiHttpProvider::with_backend(backend))),
                cancel, crate::ui::ace_state_bridge::checked_http_timeout(), update,
            ),
            None => update(),
        };
        if result.is_ok() {
            self.collect_root_forwards(session);
        }
        result
    }

    /// PLAN-110（Q8）：把会话登记的子→父根转发转存到桥的重放队列（owner 与非 owner
    /// 路径共用）。
    pub(super) fn collect_root_forwards(&self, session: &WidgetSession) {
        if let Ok(mut forwards) = self.root_forwards.lock() {
            forwards.extend(session.take_root_forwards());
        }
    }

    /// PLAN-110（Q8）：根消息及其记录载荷字段（声明序）。
    pub(super) fn payload_messages(&self) -> Vec<(String, Vec<String>)> {
        self.program.payload_messages()
    }

    pub(super) fn take_root_forwards(
        &self,
    ) -> Vec<(String, Vec<ace_av::age_component::ComponentFieldValue>)> {
        self.root_forwards
            .lock()
            .map(|mut forwards| forwards.drain(..).collect())
            .unwrap_or_default()
    }

    /// PLAN-1134（T-02）：**实例 owner 循环**。只要该实例有事件在 HTTP 上在途，本线程
    /// 就拥有它的状态：新到的事件进队列，由本线程在挂起事件的段之间执行并立即建帧
    /// 交回 UI——"等待期间可提交独立输入"。锁的粒度是**一轮**：一轮内先跑完本轮取到的
    /// 全部排队事件、再把每个挂起事件推进一段，然后才释放 widget 互斥锁去等 HTTP；
    /// 所以一轮里排队事件多（或 handler 慢）时，锁会一直持有到这一轮结束（见
    /// D-1134-01）。续跑事件按 [`WidgetSession::resume_parked_event`] 只提交自己的
    /// 字段增量。同实例的事件不并发：后到者排队（不按消息合并——同消息的两次点击
    /// 是两个意图）。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_owner(
        self: &Arc<Self>,
        mount: Arc<Mutex<MountedWidget>>,
        backend: Option<Arc<crate::native_proxy::FileBackendSession>>,
        cancel: Arc<AtomicBool>,
        timeout: Duration,
        first_revision: u64,
        queue: OwnerQueue,
        outbox: OwnerOutbox,
        parked_count: Arc<AtomicUsize>,
        file: Option<Arc<FileSession>>,
        directory: Option<FileDirectoryBinding>,
        mutation: Option<FileMutationBinding>,
        open: Option<FileOpenBinding>,
    ) -> Result<(), String> {
        let bindings = LiveBindings {
            file: file.as_deref(),
            directory: directory.as_ref(),
            mutation: mutation.as_ref(),
            open: open.as_ref(),
        };
        let push = |outbox: &OwnerOutbox, progress: OwnerProgress| {
            outbox.lock().unwrap_or_else(|error| error.into_inner()).push_back(progress);
            // PLAN-1134（D-1134-07）：owner 交出结果即唤醒空闲宿主，不必等下一拍
            // 计时器才发现（包车道的完成发生在 owner 线程上，UI 线程无从轮询）。
            crate::ui::ace_node_desktop::notify_backend_completion();
        };
        let mut parked: Vec<(ParkedWidgetEvent, OwnedEvent, u64)> = Vec::new();
        let mut next_revision = first_revision;
        // 在途请求归属于发起它的 provider：owner 全程复用同一个（挂起帧续跑时不能换）。
        let provider: Arc<Mutex<dyn ace_av::component_event_sessions::HttpProvider>> = Arc::new(Mutex::new(
            crate::ui::ace_state_bridge::UiHttpProvider::with_backend(backend.clone()),
        ));
        loop {
            if cancel.load(Ordering::Relaxed) {
                for (event, _, seq) in parked.drain(..) {
                    push(&outbox, OwnerProgress::Failed {
                        message: event.message,
                        seq,
                        error: "cancelled: the instance released its owner".into(),
                    });
                }
                for event in queue.lock().unwrap_or_else(|error| error.into_inner()).drain(..) {
                    push(&outbox, OwnerProgress::Failed {
                        message: event.message,
                        seq: event.seq,
                        error: "cancelled: the instance released its owner".into(),
                    });
                }
                push(&outbox, OwnerProgress::Exit);
                return Ok(());
            }
            parked.retain_mut(|(event, _, seq)| {
                if event.started.elapsed() >= timeout {
                    push(&outbox, OwnerProgress::Failed {
                        message: event.message.clone(),
                        seq: *seq,
                        error: "http.client: checked widget operation timed out".into(),
                    });
                    false
                } else {
                    true
                }
            });
            let next_event = queue
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .pop_front();
            if next_event.is_none() && parked.is_empty() {
                push(&outbox, OwnerProgress::Exit);
                return Ok(());
            }
            {
                let mut mounted = mount
                    .lock()
                    .map_err(|_| "checked widget mount is unavailable".to_string())?;
                // 正在执行段：桥侧据此知道 owner 不会很快退出（长 handler 期间不空等）。
                parked_count.fetch_add(1, Ordering::Relaxed);
                let MountedWidget { session, file_dialog } = &mut *mounted;
                session.set_viewport_width(viewport_width());
                let limits = frame_limits();
                let parked = &mut parked;
                let next_revision = &mut next_revision;
                let outbox = &outbox;
                session.with_http_worker_owner(Arc::clone(&provider), cancel.clone(), timeout, || {
                    let step_parked = |
                        parked: &mut Vec<(ParkedWidgetEvent, OwnedEvent, u64)>,
                        next_revision: &mut u64,
                        file_dialog: &mut CheckedFileDialogIo,
                    | {
                        // One segment per parked event (round-robin): a segment either completes
                        // the event or parks it again. The segment re-enters the event's own
                        // dispatch path (root or child instance); `execute` resumes from the frame.
                        for (mut parked_event, owned, seq) in std::mem::take(parked) {
                            let resumed = session.resume_parked_event(&mut parked_event, &limits, || {
                                let args = owned.args.iter().filter_map(AceStateValue::to_field_value).collect::<Vec<_>>();
                                if owned.instance.is_empty() {
                                    session.dispatch(&owned.message, &args, &limits)
                                } else {
                                    session.dispatch_child(&owned.instance, &owned.message, &args, &limits)
                                }
                            });
                            let message = owned.message.clone();
                            match resumed {
                                Ok(ParkedStep::Parked) => parked.push((parked_event, owned, seq)),
                                Ok(ParkedStep::Done { conflicts }) => {
                                    *next_revision += 1;
                                    let revision = *next_revision;
                                    let tail = session.routed_transaction(&limits, || {
                                        self.update_session(session, file_dialog, revision, None, bindings, &limits)
                                    });
                                    if tail.is_ok() {
                                        self.collect_root_forwards(session);
                                    }
                                    match tail {
                                        Ok(frame) => push(outbox, OwnerProgress::Committed {
                                            message,
                                            seq,
                                            frame,
                                            conflicts,
                                        }),
                                        Err(error) => {
                                            eprintln!("[ace-owner] failed msg={} err={error}", message);
                                            push(outbox, OwnerProgress::Failed {
                                                message,
                                                seq,
                                                error,
                                            });
                                        }
                                    }
                                }
                                Err(error) => {
                                    eprintln!("[ace-owner] failed msg={} err={error}", message);
                                    push(outbox, OwnerProgress::Failed {
                                        message,
                                        seq,
                                        error,
                                    });
                                }
                            }
                        }
                    };
                    if !parked.is_empty() {
                        step_parked(parked, next_revision, file_dialog);
                    }
                    let mut event_parked = false;
                    if let Some(event) = next_event {
                        let mut patch_failed = false;
                        if !event.fixture_patches.is_empty() {
                            if let Err(error) = session.routed_transaction(&limits, || {
                                session.set_root_scalars(&event.fixture_patches).map(|_| ())
                            }) {
                                eprintln!("[ace-owner] failed msg={} err={error}", event.message);
                                push(outbox, OwnerProgress::Failed {
                                    message: event.message.clone(),
                                    seq: event.seq,
                                    error,
                                });
                                patch_failed = true;
                            }
                        }
                        if !patch_failed {
                            *next_revision += 1;
                            let revision = *next_revision;
                            let live = LiveEvent {
                                instance: &event.instance,
                                message: &event.message,
                                args: &event.args,
                                input: event.input.as_ref().map(|(field, text)| (field.as_str(), text.as_str())),
                                record: event.record.as_deref(),
                                fixture_patches: &[],
                            };
                            let outcome = session.routed_transaction(&limits, || {
                                self.update_session(session, file_dialog, revision, Some(live), bindings, &limits)
                            });
                            // PLAN-131（红点修复）：子→父的根转发由会话在本次事件里登记；
                            // 与非 owner 路径（`update`）同一纪律——交出结果**之前**先收进
                            // `root_forwards`，桥发布这项结果时统一重放。owner 路径此前漏了
                            // 这一步，有状态子组件的转发被静默丢掉。
                            if outcome.is_ok() {
                                self.collect_root_forwards(session);
                            }
                            match outcome {
                                Ok(frame) => push(outbox, OwnerProgress::Committed {
                                    message: event.message,
                                    seq: event.seq,
                                    frame,
                                    conflicts: Vec::new(),
                                }),
                                Err(error) if error == PARKED => {
                                    match session.take_parked(&event.message) {
                                        Some(event_parked_item) => {
                                            parked.push((event_parked_item, event.clone(), event.seq));
                                            event_parked = true;
                                        }
                                        None => push(outbox, OwnerProgress::Failed {
                                            message: event.message,
                                            seq: event.seq,
                                            error: "ace.desktop.widget-parked: handler parked without a frame".into(),
                                        }),
                                    }
                                }
                                Err(error) => {
                                    eprintln!("[ace-owner] failed msg={} err={error}", event.message);
                                    push(outbox, OwnerProgress::Failed {
                                        message: event.message,
                                        seq: event.seq,
                                        error,
                                    });
                                }
                            }
                        }
                    }
                    if event_parked && !parked.is_empty() {
                        step_parked(parked, next_revision, file_dialog);
                    }
                });
            }
            // 段结束：忙计数回到"挂起事件数"。
            let has_parked = !parked.is_empty();
            parked_count.store(parked.len(), Ordering::Relaxed);
            if has_parked {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    fn update_session(
        &self,
        session: &WidgetSession,
        file_dialog: &mut CheckedFileDialogIo,
        revision: u64,
        event: Option<LiveEvent<'_>>,
        bindings: LiveBindings<'_>,
        limits: &ace_av::age_package::ExecLimits,
    ) -> Result<PackageFrame, String> {
        let LiveBindings { file, directory, mutation, open } = bindings;
        if let Some(event) = event {
            if !event.fixture_patches.is_empty() {
                session.set_root_scalars(event.fixture_patches)?;
            }
            if !event.message.is_empty() {
                let args = event.args.iter().filter_map(AceStateValue::to_field_value).collect::<Vec<_>>();
                if event.instance.is_empty()
                    && (mutation.is_some_and(|binding| binding.reply_name() == event.message)
                        || directory.is_some_and(|binding| binding.reply_name() == event.message))
                {
                    return Err("ace.desktop.file-reply: only the file binding can deliver its reply".into());
                }
                if let Some(fields) = event.record {
                    session.dispatch_fields(event.message, fields, limits)?;
                } else {
                    session.dispatch_input(event.instance, event.message, &args, event.input, limits)?;
                }
            }
        }
        // PLAN-120: drive the FileDialog host mailbox (fd_command → model →
        // fd_view/fd_event) before composing the frame, so the child's next
        // Tick and this frame see the same instance state.
        if file_dialog.pump(session) {
            log::trace!("ace.desktop.file-dialog: mailbox changed");
        }
        let current = states(session)?;
        if let Some(binding) = mutation {
            if let Some(action) = binding.pending_request(&current)? {
                let access = file.ok_or("ace.desktop.file-session: no live mutation binding")?;
                let prepare = |ok| session.preview_update(|| {
                    session.dispatch(binding.reply_name(), &[ace_av::age_component::ComponentFieldValue::Bool(ok)], limits)?;
                    let frame = self.frame(session, revision)?;
                    if binding.pending_request(&frame.states)?.is_some() {
                        return Err("ace.desktop.file-reply: mutation reply must clear the pending request".into());
                    }
                    Ok(frame)
                });
                let accepted = prepare(true)?;
                let refused = prepare(false)?;
                let committed = if action.execute(access) { accepted.commit() } else { refused.commit() };

                // The mutation is committed even if refreshing its directory fails.
                let refreshed = session.transaction(|| {
                    self.refresh_directory(session, revision, file, directory, &committed.states)
                });
                return Ok(match refreshed {
                    Ok(Some(frame)) => frame,
                    Ok(None) => committed,
                    Err(error) => {
                        log::warn!("ace.desktop.file-reply: mutation refresh failed: {error}");
                        committed
                    }
                });
            }
        }
        if let Some(binding) = open {
            if let Some(path) = binding.pending_path(&current)? {
                let access = file.ok_or("ace.desktop.file-session: no live open binding")?;
                let prepare = |status| session.preview_update(|| {
                    session.dispatch(binding.reply_name(), &[ace_av::age_component::ComponentFieldValue::Int(status)], limits)?;
                    let frame = self.frame(session, revision)?;
                    if binding.pending_path(&frame.states)?.is_some() {
                        return Err("ace.desktop.file-reply: open reply must clear the pending request".into());
                    }
                    Ok(frame)
                });
                if !cfg!(any(windows, target_os = "linux")) {
                    return Ok(prepare(file_open::UNAVAILABLE)?.commit());
                }
                let opened = prepare(file_open::OPENED)?;
                let denied = prepare(file_open::DENIED)?;
                return Ok(if file_open::open_document(access, path) { opened.commit() } else { denied.commit() });
            }
        }
        if let Some(frame) = self.refresh_directory(session, revision, file, directory, &current)? {
            return Ok(frame);
        }
        self.frame(session, revision)
    }

    fn refresh_directory(
        &self,
        session: &WidgetSession,
        revision: u64,
        file: Option<&FileSession>,
        binding: Option<&FileDirectoryBinding>,
        current: &[(String, AceStateValue)],
    ) -> Result<Option<PackageFrame>, String> {
        let Some(binding) = binding else {
            return Ok(None);
        };
        let Some(path) = binding.pending_path(current)? else {
            return Ok(None);
        };
        let access = file.ok_or("ace.desktop.file-session: no live directory binding")?;
        let listing = FileDirectoryBinding::list(access, path);
        session.directory_reply(
            binding.reply_name(),
            binding.host_reply(listing),
            &frame_limits(),
        )?;
        let frame = self.frame(session, revision)?;
        if binding.pending_path(&frame.states)?.is_some() {
            return Err(
                "ace.desktop.file-reply: directory reply must clear the pending request".into(),
            );
        }
        Ok(Some(frame))
    }
}

fn viewport_width() -> i32 {
    crate::ui::style::theme::window_width().round() as i32
}

fn states(session: &WidgetSession) -> Result<Vec<(String, AceStateValue)>, String> {
    Ok(session
        .scalar_states()?
        .into_iter()
        .map(|(name, value)| (name, AceStateValue::from(&value)))
        .collect())
}
/// PLAN-118（T-03）：收集 live 视图里的 canvas 场景（路径按 `frame::assemble`
/// 的元素路径约定：同一层 children 的下标）。
fn collect_canvas_scenes(
    session: &ace_av::age_package::live_session::WidgetSession,
    items: &[ace_av::age_package::WidgetViewItem],
    path: &mut Vec<usize>,
    out: &mut Vec<(Vec<usize>, crate::ui::view::CanvasScene)>,
) -> Result<(), String> {
    for (index, item) in items.iter().enumerate() {
        let ace_av::age_package::WidgetViewItem::Element(element) = item else { continue };
        path.push(index);
        if element.tag == "canvas" {
            if let Some((_, name)) = element
                .properties
                .iter()
                .find(|(key, _)| key == "scene")
            {
                let read = |suffix: &str| -> Vec<String> {
                    session
                        .list_field(&format!("{name}_{suffix}"))
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                };
                let scene = super::scene::parse_scene(
                    &read("pts"),
                    &read("meta"),
                    &read("nodes"),
                    &read("edges"),
                    &read("labels"),
                );
                out.push((path.clone(), scene));
            }
        }
        collect_canvas_scenes(session, &element.children, path, out)?;
        path.pop();
    }
    Ok(())
}
