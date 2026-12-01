//! PLAN-1172 (AC-HOST B layer): the host side of the AC guest's service
//! table.
//!
//! A state-root module that touches a host service (HTTP, the editor,
//! files) calls it through a table the engine binds per instance. This
//! module owns that side for the AutoUI bridge:
//!
//! - [`AcHostProvider`] is what the host offers: one provider answers the
//!   catalog services it was granted, immediately or as a job it polls.
//! - [`HostRuntime`] is the per-engine state: the bound table, one
//!   generation per instance, and one **journal per dispatch**. Every
//!   service call takes the next sequence number of its attempt; a
//!   suspended attempt (the entry answered `1`) is replayed from its entry
//!   once its pending jobs settle, and the replay reads the journal instead
//!   of asking the host again — so an external effect happens exactly once.
//!
//! Instance isolation is structural: a journal belongs to one dispatch of
//! one instance, and a late result for a released instance has no journal
//! to land in (the runtime is dropped with the engine).

use std::collections::BTreeMap;

use ace_native::acmod_host::{
    self, HostFrame, HostTable, SERVICES, HOST_PENDING,
};

use super::ace_state_bridge::AceStateValue;

/// One suspended dispatch per instance, as the AV arm parks one Http
/// dispatch per session; a second one is dropped as busy, silently.
pub const IN_FLIGHT_PER_INSTANCE: usize = 1;
/// A dispatch that suspends more often than this is refused by name.
pub const ATTEMPT_LIMIT: u32 = 64;
/// Journal entries one dispatch may take.
pub const JOURNAL_LIMIT: usize = 4096;
/// Text one argument or result may carry (`http.client/1`'s 1 MiB).
pub const TEXT_LIMIT: usize = 1 << 20;

/// One argument of a host call, owned by the host.
#[derive(Clone, Debug, PartialEq)]
pub enum HostArgValue {
    Text(String),
    Int(i64),
    F64(f64),
}

/// One host answer, by the service's shape.
#[derive(Clone, Debug, PartialEq)]
pub enum HostValue {
    Text(String),
    Int(i32),
    Bool(bool),
    Unit,
}

/// How a call was received.
#[derive(Debug)]
pub enum HostStart {
    /// Answered in the call.
    Done(Result<HostValue, i32>),
    /// Registered; the engine polls `job` until it settles.
    Job(u64),
}

/// What the host offers to the AC guest. Calls arrive on the engine's
/// thread, inside a dispatch; the provider never dispatches itself.
pub trait AcHostProvider: Send + Sync {
    /// The catalog ids (`acmod_host::SERVICES` indexes) served right now.
    fn services(&self) -> Vec<u32>;
    /// One call of `instance`. `Err(status)` is a named `acmod_host::ST_*`
    /// refusal.
    fn start(
        &mut self,
        instance: usize,
        service: u32,
        args: &[HostArgValue],
    ) -> Result<HostStart, i32>;
    /// Has the job settled? `None` keeps the dispatch suspended.
    fn poll(&mut self, job: u64) -> Option<Result<HostValue, i32>>;
    /// The dispatch is gone (dropped as busy, instance released).
    fn cancel(&mut self, _job: u64) {}

    /// File services (a host that serves them overrides these): let
    /// `instance` read below `root`.
    fn grant_file_read(&mut self, _instance: usize, _root: &std::path::Path) -> Result<(), String> {
        Err("ace.host.file: this host serves no files".to_string())
    }
    /// Let `instance` also perform `writes` below `root`.
    fn grant_file_writes(
        &mut self,
        _instance: usize,
        _root: &std::path::Path,
        _writes: auto_lang_core::file_session::FileWritePermissions,
    ) -> Result<(), String> {
        Err("ace.host.file: this host serves no files".to_string())
    }
    /// Take `instance`'s file root away.
    fn revoke_file(&mut self, _instance: usize) {}
}

/// A suspended dispatch that replayed to a commit.
#[derive(Debug)]
pub struct HostCompletion {
    pub identity: String,
    pub msg: String,
    pub states: Vec<(String, AceStateValue)>,
    pub texts: Option<Vec<String>>,
}

/// A suspended dispatch that failed on its replay.
#[derive(Debug)]
pub struct HostFailure {
    pub identity: String,
    pub msg: String,
    pub error: String,
}

enum EntryState {
    Pending { job: u64 },
    Settled(Result<HostValue, i32>),
}

impl EntryState {
    /// The settled answer, cloned (`None` while the job is pending).
    fn clone_result(&self) -> Option<Result<HostValue, i32>> {
        match self {
            EntryState::Pending { .. } => None,
            EntryState::Settled(result) => Some(result.clone()),
        }
    }
}

struct Entry {
    service: u32,
    key: u64,
    state: EntryState,
}

struct Dispatch {
    msg: String,
    args: Vec<AceStateValue>,
    entries: BTreeMap<u32, Entry>,
    attempts: u32,
}

struct InstanceHost {
    generation: u64,
    bound: bool,
    /// The host still lets this instance call its services (a revocation
    /// turns it off and cancels what is in flight).
    authorized: bool,
    suspended: Vec<Dispatch>,
}

/// The per-engine host state behind the bound table.
pub struct HostRuntime {
    provider: Box<dyn AcHostProvider>,
    table: Box<HostTable>,
    instances: Vec<InstanceHost>,
    /// The dispatch the entry being called belongs to.
    current: Option<(usize, usize)>,
    /// Text handed to the module as a borrowed result.
    lent: Vec<String>,
    /// Evidence: calls the provider really received.
    pub provider_calls: u64,
}

impl HostRuntime {
    pub fn new(
        provider: Box<dyn AcHostProvider>,
        instances: usize,
        call: unsafe extern "system" fn(i64, u32, u32, *mut HostFrame) -> i32,
    ) -> Box<Self> {
        Box::new(HostRuntime {
            provider,
            table: Box::new(HostTable::new(
                SERVICES.len() as u32,
                0,
                call,
            )),
            instances: (0..instances)
                .map(|_| InstanceHost {
                    generation: 1,
                    bound: false,
                    authorized: true,
                    suspended: Vec::new(),
                })
                .collect(),
            current: None,
            lent: Vec::new(),
            provider_calls: 0,
        })
    }

    /// The table to bind, with `ctx` pointing at this runtime.
    pub fn table(&mut self) -> &HostTable {
        self.table.ctx = self as *mut Self as i64;
        &self.table
    }

    pub fn provider_mut(&mut self) -> &mut dyn AcHostProvider {
        &mut *self.provider
    }

    pub fn bound(&self, instance: usize) -> bool {
        self.instances.get(instance).is_some_and(|i| i.bound)
    }

    pub fn set_bound(&mut self, instance: usize, bound: bool) {
        if let Some(i) = self.instances.get_mut(instance) {
            i.bound = bound;
        }
    }

    pub fn in_flight(&self, instance: usize) -> usize {
        self.instances
            .get(instance)
            .map(|i| i.suspended.len())
            .unwrap_or(0)
    }

    /// A new dispatch of `instance` is about to be called.
    pub fn begin(&mut self, instance: usize, msg: &str, args: &[AceStateValue]) -> Result<usize, String> {
        let slot = self
            .instances
            .get_mut(instance)
            .ok_or_else(|| format!("unknown instance {instance}"))?;
        if !slot.bound {
            return Err(
                "ace.desktop.ac-module: ac.host.unbound: the instance was not bound (no init?)"
                    .to_string(),
            );
        }
        slot.suspended.push(Dispatch {
            msg: msg.to_string(),
            args: args.to_vec(),
            entries: BTreeMap::new(),
            attempts: 1,
        });
        self.current = Some((instance, slot.suspended.len() - 1));
        Ok(slot.suspended.len() - 1)
    }

    /// The entry call returned. `true` when the attempt suspended and the
    /// dispatch stays in flight.
    pub fn end(&mut self, instance: usize, status: i32) -> bool {
        self.current = None;
        self.lent.clear();
        let Some(slot) = self.instances.get_mut(instance) else {
            return false;
        };
        let suspended = status == acmod_host::SUSPENDED;
        if !suspended {
            // Committed or failed: nothing of the attempt is kept.
            slot.suspended.pop();
            return false;
        }
        // One suspended dispatch per instance (the AV park rule): a second
        // is dropped as busy. Its pending calls were never executed.
        let busy = slot.suspended.len() > IN_FLIGHT_PER_INSTANCE;
        if busy {
            if let Some(dropped) = slot.suspended.pop() {
                for entry in dropped.entries.values() {
                    if let EntryState::Pending { job } = entry.state {
                        self.provider.cancel(job);
                    }
                }
            }
        }
        !busy
    }

    /// The table call: `call(ctx, service, seq, frame)`.
    ///
    /// Safety: `ctx` is this runtime, borrowed for the entry call only.
    pub unsafe fn on_call(
        &mut self,
        service: u32,
        seq: u32,
        frame: &mut HostFrame,
    ) -> i32 {
        let Some((instance, index)) = self.current else {
            return acmod_host::ST_REENTRY;
        };
        let args = match read_args(frame) {
            Ok(args) => args,
            Err(status) => return status,
        };
        let key = args_key(service, &args);
        let Some(current) = self.instances.get_mut(instance) else {
            return acmod_host::ST_REENTRY;
        };
        // A revoked instance is refused by name before anything is issued.
        if !current.authorized {
            return acmod_host::ST_DENIED;
        }
        let Some(dispatch) = current.suspended.get_mut(index) else {
            return acmod_host::ST_REENTRY;
        };
        if let Some(entry) = dispatch.entries.get(&seq) {
            // A replayed attempt: the same call must be the same call.
            if entry.service != service || entry.key != key {
                return acmod_host::ST_JOURNAL_MISMATCH;
            }
            let settled = entry.state.clone_result();
            return match settled {
                Some(Ok(value)) => write_out(self, &value, frame),
                Some(Err(status)) => status,
                None => HOST_PENDING,
            };
        }
        if dispatch.entries.len() >= JOURNAL_LIMIT {
            return acmod_host::ST_BUDGET;
        }
        // Beyond the instance's in-flight limit a dispatch gives way at
        // its next SUSPENDABLE call (see `end`): the host is not asked and
        // nothing is issued. An immediate service still answers — a read
        // during another dispatch's suspension is not blocked.
        if SERVICES[service as usize].suspend && current.suspended.len() > IN_FLIGHT_PER_INSTANCE {
            return HOST_PENDING;
        }
        self.provider_calls += 1;
        let started = self.provider.start(instance, service, &args);
        let (state, answer) = match started {
            Err(status) => (EntryState::Settled(Err(status)), status),
            Ok(HostStart::Done(Err(status))) => (EntryState::Settled(Err(status)), status),
            Ok(HostStart::Done(Ok(value))) => {
                let answer = write_out(self, &value, frame);
                (EntryState::Settled(Ok(value)), answer)
            }
            Ok(HostStart::Job(job)) => (EntryState::Pending { job }, HOST_PENDING),
        };
        let Some(current) = self.instances.get_mut(instance) else {
            return acmod_host::ST_REENTRY;
        };
        let Some(dispatch) = current.suspended.get_mut(index) else {
            return acmod_host::ST_REENTRY;
        };
        dispatch
            .entries
            .insert(seq, Entry { service, key, state });
        answer
    }

    /// Ask the provider about every pending job. Answers the dispatches
    /// whose calls have all settled, as `(instance, index)`: each is ready
    /// for its replay.
    pub fn settle(&mut self) -> Vec<(usize, usize)> {
        let mut ready = Vec::new();
        for instance in 0..self.instances.len() {
            let Some(slot) = self.instances.get_mut(instance) else {
                continue;
            };
            for (index, dispatch) in slot.suspended.iter_mut().enumerate() {
                if dispatch.entries.is_empty() {
                    continue;
                }
                let mut all_settled = true;
                for entry in dispatch.entries.values_mut() {
                    if let EntryState::Pending { job } = entry.state {
                        match self.provider.poll(job) {
                            Some(result) => entry.state = EntryState::Settled(result),
                            None => all_settled = false,
                        }
                    }
                }
                if all_settled {
                    ready.push((instance, index));
                }
            }
        }
        ready
    }

    /// Start the replay of a ready dispatch: the attempt is counted and
    /// the entry call that follows belongs to it.
    pub fn begin_replay(
        &mut self,
        instance: usize,
        index: usize,
    ) -> Result<(String, Vec<AceStateValue>), String> {
        let slot = self
            .instances
            .get(instance)
            .ok_or_else(|| format!("unknown instance {instance}"))?;
        let dispatch = slot
            .suspended
            .get(index)
            .ok_or_else(|| format!("no in-flight dispatch {index}"))?;
        if dispatch.attempts >= ATTEMPT_LIMIT {
            return Err(format!(
                "ace.desktop.ac-module: ac.host.attempt-limit: `{}` suspended {} times",
                dispatch.msg, dispatch.attempts
            ));
        }
        let started = (dispatch.msg.clone(), dispatch.args.clone());
        self.instances[instance].suspended[index].attempts += 1;
        self.current = Some((instance, index));
        Ok(started)
    }

    /// The entry call of the current dispatch returned `status`. A commit
    /// or a failure ends the dispatch; a suspension keeps it in flight.
    pub fn replayed(&mut self, status: i32) -> bool {
        let Some((instance, index)) = self.current.take() else {
            return false;
        };
        self.lent.clear();
        if status != acmod_host::SUSPENDED {
            if let Some(slot) = self.instances.get_mut(instance) {
                if index < slot.suspended.len() {
                    slot.suspended.remove(index);
                }
            }
        }
        status == acmod_host::SUSPENDED
    }

    /// The message of one in-flight dispatch.
    pub fn dispatch_msg(&self, instance: usize, index: usize) -> Option<String> {
        self.instances
            .get(instance)?
            .suspended
            .get(index)
            .map(|dispatch| dispatch.msg.clone())
    }

    /// Drop one in-flight dispatch (the AV busy rule: a second suspended
    /// dispatch of the instance gives way). Its pending jobs are cancelled.
    pub fn drop_dispatch(&mut self, instance: usize, index: usize) -> bool {
        let Some(slot) = self.instances.get_mut(instance) else {
            return false;
        };
        if index >= slot.suspended.len() {
            return false;
        }
        let dispatch = slot.suspended.remove(index);
        for entry in dispatch.entries.values() {
            if let EntryState::Pending { job } = entry.state {
                self.provider.cancel(job);
            }
        }
        true
    }

    /// Revoke (`None` = every instance): in-flight dispatches are dropped
    /// and their jobs cancelled; further calls are refused by name until
    /// `grant` restores them.
    pub fn revoke(&mut self, instance: Option<usize>) -> usize {
        let mut dropped = 0;
        for index in 0..self.instances.len() {
            if instance.is_some_and(|only| only != index) {
                continue;
            }
            self.instances[index].authorized = false;
            while !self.instances[index].suspended.is_empty() {
                self.drop_dispatch(index, 0);
                dropped += 1;
            }
            self.instances[index].generation += 1;
        }
        dropped
    }

    /// Restore an instance's services after a revocation.
    pub fn grant(&mut self, instance: usize) {
        if let Some(slot) = self.instances.get_mut(instance) {
            slot.authorized = true;
        }
    }

    /// Cancel everything still in flight: the lane is closing. The late
    /// answers of the cancelled jobs have no journal to land in.
    pub fn cancel_all(&mut self) -> usize {
        let mut dropped = 0;
        for slot in self.instances.iter_mut() {
            while !slot.suspended.is_empty() {
                let dispatch = slot.suspended.remove(0);
                for entry in dispatch.entries.values() {
                    if let EntryState::Pending { job } = entry.state {
                        self.provider.cancel(job);
                    }
                }
                dropped += 1;
            }
            slot.generation += 1;
        }
        self.current = None;
        dropped
    }

    /// Cancel everything still in flight (the engine is going away) and
    /// retire the instance generations: nothing settles afterwards.
    pub fn release(&mut self) {
        self.current = None;
        for slot in self.instances.iter_mut() {
            for dispatch in slot.suspended.drain(..) {
                for entry in dispatch.entries.values() {
                    if let EntryState::Pending { job } = entry.state {
                        self.provider.cancel(job);
                    }
                }
            }
            slot.generation += 1;
            slot.bound = false;
        }
    }
}

/// The table entry the engine binds: `ctx` is the engine's runtime.
pub unsafe extern "system" fn host_table_call(
    ctx: i64,
    service: u32,
    seq: u32,
    frame: *mut HostFrame,
) -> i32 {
    // Safety: the engine sets `ctx` to its runtime for the entry call.
    unsafe { (*(ctx as *mut HostRuntime)).on_call(service, seq, &mut *frame) }
}

fn read_args(frame: &HostFrame) -> Result<Vec<HostArgValue>, i32> {
    let mut args = Vec::with_capacity(frame.argc as usize);
    for arg in frame.args.iter().take(frame.argc as usize) {
        args.push(match arg.kind {
            1 => {
                if arg.b as usize > TEXT_LIMIT {
                    return Err(acmod_host::ST_BUDGET);
                }
                // Safety: the module lends the text for the call.
                let bytes = unsafe {
                    std::slice::from_raw_parts(arg.a as *const u8, arg.b as usize)
                };
                HostArgValue::Text(String::from_utf8_lossy(bytes).into_owned())
            }
            2 => HostArgValue::Int(arg.a as i64),
            3 => HostArgValue::F64(f64::from_bits(arg.a)),
            _ => return Err(acmod_host::ST_FRAME),
        });
    }
    Ok(args)
}

/// A journal hit must be the same call: service and arguments.
fn args_key(service: u32, args: &[HostArgValue]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ u64::from(service);
    for arg in args {
        let bytes: Vec<u8> = match arg {
            HostArgValue::Text(text) => text.as_bytes().to_vec(),
            HostArgValue::Int(value) => value.to_le_bytes().to_vec(),
            HostArgValue::F64(value) => value.to_bits().to_le_bytes().to_vec(),
        };
        for byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x1000_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
    hash
}

/// Put one answer in the frame; a text stays owned by the runtime until
/// the call returns.
fn write_out(runtime: &mut HostRuntime, value: &HostValue, frame: &mut HostFrame) -> i32 {
    match value {
        HostValue::Text(text) => {
            if text.len() > TEXT_LIMIT {
                return acmod_host::ST_BUDGET;
            }
            runtime.lent.push(text.clone());
            let last = runtime.lent.last().expect("just pushed");
            frame.out.kind = 1;
            frame.out.a = last.as_ptr() as u64;
            frame.out.b = last.len() as u64;
            0
        }
        HostValue::Int(value) => {
            frame.out.kind = 2;
            frame.out.a = *value as i64 as u64;
            0
        }
        HostValue::Bool(value) => {
            frame.out.kind = 4;
            frame.out.a = u64::from(*value);
            0
        }
        HostValue::Unit => {
            frame.out.kind = 0;
            0
        }
    }
}

/// The capabilities the host grants by default to an AC module.
/// The largest text a file service reads or writes (`widget.host/1`'s
/// 1 MiB, the same ceiling as an HTTP body here).
pub const FILE_TEXT_LIMIT: u64 = 1 << 20;

pub fn default_grants() -> Vec<String> {
    ["http.client/1", "widget.editor/1", "widget.host/1"]
        .iter()
        .map(|grant| grant.to_string())
        .collect()
}

/// The host's own services, behind the same checked providers the AV arm
/// uses: HTTP goes through [`super::ace_state_bridge::UiHttpProvider`]
/// (one job thread per request; a scoped `auto:back:` URL reaches the
/// checked backend), the editor through the shared
/// [`super::ace_widget_host::UiWidgetHostProvider`]. A job older than the
/// checked timeout settles as [`acmod_host::ST_DEADLINE`]; its late answer
/// is discarded when the provider is next polled.
pub struct UiAcHostProvider {
    http: std::sync::Arc<std::sync::Mutex<super::ace_state_bridge::UiHttpProvider>>,
    editor: std::sync::Arc<std::sync::Mutex<dyn ace_av::age_package::live_session::WidgetHostProvider>>,
    /// Job → when it was issued.
    issued: BTreeMap<u64, std::time::Instant>,
    /// Jobs answered `deadline` whose thread is still running.
    expired: Vec<u64>,
    timeout: std::time::Duration,
    /// One file session per instance: nothing is readable until the host
    /// grants a root (the checked file contract of the AV arm).
    files: Vec<std::sync::Arc<auto_lang_core::file_session::FileSession>>,
}

impl Default for UiAcHostProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl UiAcHostProvider {
    pub fn new() -> Self {
        UiAcHostProvider {
            http: std::sync::Arc::new(std::sync::Mutex::new(
                super::ace_state_bridge::UiHttpProvider::new(),
            )),
            editor: super::ace_widget_host::UiWidgetHostProvider::shared(),
            issued: BTreeMap::new(),
            expired: Vec::new(),
            timeout: super::ace_state_bridge::checked_http_timeout(),
            files: Vec::new(),
        }
    }

    fn file_session(
        &mut self,
        instance: usize,
    ) -> std::sync::Arc<auto_lang_core::file_session::FileSession> {
        while self.files.len() <= instance {
            self.files.push(Default::default());
        }
        self.files[instance].clone()
    }

    /// Let `instance` read below `root`.
    pub fn grant_read(
        &mut self,
        instance: usize,
        root: &std::path::Path,
    ) -> Result<(), String> {
        self.file_session(instance)
            .grant_read(root)
            .map_err(|error| format!("{error:?}"))
    }

    /// Let `instance` read below `root` and perform `writes` there.
    pub fn grant_writes(
        &mut self,
        instance: usize,
        root: &std::path::Path,
        writes: auto_lang_core::file_session::FileWritePermissions,
    ) -> Result<(), String> {
        self.file_session(instance)
            .grant(root, writes)
            .map_err(|error| format!("{error:?}"))
    }

    /// Take `instance`'s file root away.
    pub fn revoke_root(&mut self, instance: usize) {
        if let Some(session) = self.files.get(instance) {
            session.revoke();
        }
    }

    /// The file family: every path is checked against the instance's grant.
    fn file_call(
        &mut self,
        instance: usize,
        symbol: &str,
        args: &[HostArgValue],
    ) -> Result<HostStart, i32> {
        let path = std::path::PathBuf::from(Self::text(args, 0)?);
        let session = self.file_session(instance);
        // The session names files by their absolute path; a module hands a
        // path relative to the granted root.
        let root = session
            .read_root()
            .map_err(|error| {
                eprintln!("ac.host.file: `{symbol}` refused: {error:?}");
                acmod_host::ST_DENIED
            })?;
        let path = if path.is_absolute() {
            path
        } else {
            std::path::Path::new(&root).join(path)
        };
        let denied = |error: auto_lang_core::file_session::FileAccessError| {
            eprintln!("ac.host.file: `{symbol}` refused: {error:?}");
            acmod_host::ST_DENIED
        };
        // Every file is opened through the session's authorized target:
        // the path is resolved inside the grant or the call is refused.
        let bounded = |path: &std::path::Path, limit: u64| -> Result<Vec<u8>, i32> {
            let mut bytes = Vec::new();
            session
                .with_open_target(path, |target| {
                    use std::io::Read;
                    let file = std::fs::File::open(target)?;
                    file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
                    Ok(())
                })
                .map_err(denied)?;
            if bytes.len() as u64 > limit {
                return Err(acmod_host::ST_BUDGET);
            }
            Ok(bytes)
        };
        let answered = match symbol {
            "auto.widget.file.exists.v1" => session
                .with_open_target(&path, |target| Ok(target.is_file()))
                .map(HostValue::Bool)
                .map_err(denied),
            "auto.widget.file.read-text.v1" => bounded(&path, FILE_TEXT_LIMIT)
                .map(|bytes| HostValue::Text(String::from_utf8_lossy(&bytes).into_owned())),
            // Path arithmetic touches no file: the session only bounds it.
            "auto.widget.fs.join.v1" => {
                let base = Self::text(args, 0)?;
                let more = Self::text(args, 1)?;
                let joined = std::path::Path::new(&base).join(&more);
                Ok(HostValue::Text(joined.to_string_lossy().into_owned()))
            }
            "auto.widget.file.write-text.v1" => {
                let text = Self::text(args, 1)?;
                if text.len() as u64 > FILE_TEXT_LIMIT {
                    return Err(acmod_host::ST_BUDGET);
                }
                // A new file is a `create` mutation of the session (the
                // host must have granted it); an existing one is written
                // through its authorized target.
                let exists = session
                    .with_open_target(&path, |target| Ok(target.is_file()))
                    .unwrap_or(false);
                if !exists {
                    session
                        .mutate(auto_lang_core::file_session::FileMutation::CreateFile(&path))
                        .map_err(denied)?;
                }
                session
                    .with_open_target(&path, |target| std::fs::write(target, text.as_bytes()))
                    .map(|_| HostValue::Unit)
                    .map_err(denied)
            }
            _ => Err(acmod_host::ST_UNSUPPORTED),
        };
        answered
            .map_err(|status| status)
            .map(|value| HostStart::Done(Ok(value)))
    }

    /// The HTTP jobs issued so far (evidence).
    pub fn http_jobs_issued(&self) -> usize {
        self.issued.len() + self.expired.len()
    }

    fn text(args: &[HostArgValue], index: usize) -> Result<String, i32> {
        match args.get(index) {
            Some(HostArgValue::Text(text)) => Ok(text.clone()),
            Some(_) => Err(acmod_host::ST_FRAME),
            None => Err(acmod_host::ST_FRAME),
        }
    }
}

// The checked HTTP provider's job surface (`http_start`/`http_poll`).
use ace_av::component_event_sessions::HttpProvider as _;

impl AcHostProvider for UiAcHostProvider {
    fn services(&self) -> Vec<u32> {
        // HTTP and the editor; files are granted separately (T-04).
        SERVICES
            .iter()
            .enumerate()
            .filter(|(_, spec)| {
                spec.capability != "widget.host/1" || spec.symbol != "auto.widget.fs.tree.v1"
            })
            .map(|(id, _)| id as u32)
            .collect()
    }

    fn start(
        &mut self,
        instance: usize,
        service: u32,
        args: &[HostArgValue],
    ) -> Result<HostStart, i32> {
        let Some(spec) = SERVICES.get(service as usize) else {
            return Err(acmod_host::ST_UNSUPPORTED);
        };
        if !self.services().contains(&service) {
            return Err(acmod_host::ST_UNSUPPORTED);
        }
        if spec.capability == "widget.host/1" {
            return self.file_call(instance, &spec.symbol, args);
        }
        if spec.capability == "http.client/1" {
            let url = Self::text(args, 0)?;
            let body = if spec.shape == acmod_host::Shape::Text2Text {
                Some(Self::text(args, 1)?)
            } else {
                None
            };
            // The provider's job thread derives the verb from the symbol.
            let job = self
                .http
                .lock()
                .map_err(|_| acmod_host::ST_HOST_FAILURE)?
                .http_start(&spec.symbol, &url, body.as_deref());
            self.issued.insert(job, std::time::Instant::now());
            return Ok(HostStart::Job(job));
        }
        // The editor family: one text key, a number or a flag back.
        let key = Self::text(args, 0)?;
        let mut editor = self
            .editor
            .lock()
            .map_err(|_| acmod_host::ST_HOST_FAILURE)?;
        let answered = match spec.symbol {
            "auto.widget.editor.cursor-line.v1" => editor
                .editor_cursor_line(&key)
                .map(HostValue::Int),
            "auto.widget.editor.cursor-col.v1" => editor
                .editor_cursor_col(&key)
                .map(HostValue::Int),
            "auto.widget.editor.selection-len.v1" => editor
                .editor_selection_len(&key)
                .map(HostValue::Int),
            _ => Err(ace_av_core::host::HostError::Io(format!(
                "{} is not served by this host yet",
                spec.symbol
            ))),
        };
        answered
            .map_err(|_| acmod_host::ST_HOST_FAILURE)
            .map(|value| HostStart::Done(Ok(value)))
    }

    fn grant_file_read(&mut self, instance: usize, root: &std::path::Path) -> Result<(), String> {
        UiAcHostProvider::grant_read(self, instance, root)
    }

    fn grant_file_writes(
        &mut self,
        instance: usize,
        root: &std::path::Path,
        writes: auto_lang_core::file_session::FileWritePermissions,
    ) -> Result<(), String> {
        UiAcHostProvider::grant_writes(self, instance, root, writes)
    }

    fn revoke_file(&mut self, instance: usize) {
        UiAcHostProvider::revoke_root(self, instance);
    }

    fn poll(&mut self, job: u64) -> Option<Result<HostValue, i32>> {
        // Reap an expired job's thread once it ends: the answer is dropped.
        if let Some(index) = self.expired.iter().position(|id| *id == job) {
            let settled = self
                .http
                .lock()
                .ok()
                .and_then(|mut http| http.http_poll(job));
            if settled.is_some() {
                self.expired.remove(index);
            }
            return None;
        }
        let issued = self.issued.get(&job).copied();
        let Some(issued) = issued else {
            return Some(Err(acmod_host::ST_HOST_FAILURE));
        };
        if issued.elapsed() > self.timeout {
            self.issued.remove(&job);
            self.expired.push(job);
            return Some(Err(acmod_host::ST_DEADLINE));
        }
        let answered = self
            .http
            .lock()
            .ok()
            .and_then(|mut http| http.http_poll(job));
        answered.map(|result| {
            self.issued.remove(&job);
            match result {
                Ok(text) => Ok(HostValue::Text(text)),
                Err(ace_av::component_event_sessions::HttpFailure::Rejected(_)) => {
                    Err(acmod_host::ST_DENIED)
                }
                Err(ace_av::component_event_sessions::HttpFailure::Request(_)) => {
                    Err(acmod_host::ST_HOST_FAILURE)
                }
            }
        })
    }
}
