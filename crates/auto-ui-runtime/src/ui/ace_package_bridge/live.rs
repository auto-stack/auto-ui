use std::sync::{Arc, Mutex};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use ace_av::age_package::live_session::{WidgetProgram, WidgetSession, WidgetStoreLease, WidgetStoreOwner};
use ace_core::source::age_package::{
    compile_age_package_widget_runtime, AgePackageCompilation, AgePackageComponent,
    AgePackageDescription, AgeWidgetProperty, AgeWidgetRefs, TODO_SERVICE_BINDING,
    WIDGET_CONTEXT_BINDING,
};
use ace_core::source::packages::PACKAGES_CAPABILITY;
use auto_lang_core::file_session::FileSession;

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
}

#[derive(Clone, Copy)]
pub(super) struct LiveBindings<'a> {
    pub file: Option<&'a FileSession>,
    pub directory: Option<&'a FileDirectoryBinding>,
    pub mutation: Option<&'a FileMutationBinding>,
    pub open: Option<&'a FileOpenBinding>,
}

// A mount owns all of its AV cells and arena handles. Its shared program is
// immutable, and no AV reference leaves the lock protecting the mount.
unsafe impl Send for MountedWidget {}

impl LivePackage {
    pub(super) fn uses_http(&self) -> bool {
        self.program.uses_http()
    }

    pub(super) fn prepare(
        units: &[PackageModuleInput],
        entry: &str,
        alias: LegacyWidgetAlias,
        ordinary: &AgePackageCompilation,
        component: &AgePackageComponent,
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
        for site in ordinary.widget_refs.values().flatten() {
            let child = ordinary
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
        // PLAN-118（T-03）：子件带状态但无 outbound/watch/focus/timer 需求
        // 时，旧判据回退无状态重放道——对 031-paint×ColorPicker 这种重模型
        // （重放单帧 ~6M 步、每字段状态函数重复整模型；且冻结核验步数预算
        // 2M 直接拒）不可用。改为**优先 live 道**：live 准备/编译不可用时由
        // 下方 `compile_age_package_widget_runtime` 的 widget-runtime 诊断
        // 回退（既有 Ok(None) 路径），无状态道仍保留给不支持 live 的组件。
        let _ = (requires_child_state, needs_current_models);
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
                // PLAN-120（T-14）：受检包面诊断只有首条会被用户看到；blocker
                // 枚举需要单元归属与全部诊断。`AUTO_UI_PACKAGE_DIAG=1` 时把
                // 单元表与每条诊断按单元切片打到 stderr（默认零输出）。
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
        let program = WidgetProgram::prepare(&compiled, entry)?;
        let live_children = program.has_live_children();
        if requires_child_state && !live_children {
            return Ok(None);
        }
        Ok(Some(Self {
            description: compiled.description,
            widget_refs: compiled.widget_refs,
            program,
            root,
            timers,
            live_children,
            root_forwards: Default::default(),
        }))
    }

    pub(super) fn mount(
        &self,
        generation: u64,
        preferences: &[auto_ui_dialect::preferences::PreferenceBinding],
        backend: Option<Arc<crate::back_proxy::FileBackendSession>>,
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
                    Arc::new(AtomicBool::new(false)), Duration::from_secs(30), start,
                )?
            } else {
                start()?
            };
            (session, frame)
        } else if self.uses_http() {
            let session = self.program.open_with_http_worker(
                generation,
                viewport,
                &limits,
                Arc::new(Mutex::new(crate::ui::ace_state_bridge::UiHttpProvider::with_backend(backend))),
                Duration::from_secs(30),
            )?;
            session.set_widget_host(Arc::clone(&widget_host));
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
        http: Option<(Arc<AtomicBool>, Option<Arc<crate::back_proxy::FileBackendSession>>)>,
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
                cancel, Duration::from_secs(30), update,
            ),
            None => update(),
        };
        if result.is_ok() {
            if let Ok(mut forwards) = self.root_forwards.lock() {
                forwards.extend(session.take_root_forwards());
            }
        }
        result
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
            let args = event.args.iter().map(AceStateValue::to_field_value).collect::<Vec<_>>();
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
                if !cfg!(windows) {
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
