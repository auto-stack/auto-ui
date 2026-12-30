//! One outstanding owned read per root. Only declared read-only handlers suspend.
use crate::{
    ac_root::Root,
    async_service::{Queue, Request, Ticket},
};
use serde_json::Value;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

enum Step {
    Capture(&'static str),
    Waiting(String),
    Complete(String, Vec<u8>),
    Consumed,
}
thread_local! {
    static STEP: RefCell<Option<Step>> = const {RefCell::new(None)};
}
struct Clear;
impl Drop for Clear {
    fn drop(&mut self) {
        STEP.with(|slot| slot.replace(None));
    }
}

pub fn intercept(service: u32, seq: u32, uri: &str) -> Option<Result<Vec<u8>, i32>> {
    STEP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let state = slot.as_mut()?;
        const MISMATCH: i32 = -1110;
        const PENDING: i32 = 1;
        if service != 1 || seq != 1 {
            return Some(Err(MISMATCH));
        }
        Some(match std::mem::replace(state, Step::Consumed) {
            Step::Capture(path) if uri.split('?').next() == Some(path) => {
                *state = Step::Waiting(uri.to_owned());
                Err(PENDING)
            }
            Step::Complete(expected, bytes) if expected == uri => Ok(bytes),
            _ => Err(MISMATCH),
        })
    })
}

type Event = (&'static str, Vec<Value>);
struct Pending {
    ticket: Ticket,
    event: Event,
    uri: String,
    revision: u64,
}
#[derive(Default)]
struct Driver {
    queue: Option<Queue>,
    pending: Option<Pending>,
    later: VecDeque<Event>,
}
#[derive(Clone, Default, Debug)]
pub struct Events(Rc<RefCell<Driver>>);
impl std::fmt::Debug for Driver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Events")
            .field("busy", &self.pending.is_some())
            .finish()
    }
}
fn attempt(
    root: &mut Root,
    name: &str,
    args: &[Value],
    step: Step,
) -> Result<Option<String>, String> {
    STEP.with(|slot| {
        if slot.borrow().is_some() {
            return Err("nested asynchronous AC entry".to_string());
        }
        slot.replace(Some(step));
        let _clear = Clear;
        let committed = root.try_on(name, args)?;
        match (committed, slot.take()) {
            (true, Some(Step::Consumed | Step::Capture(_))) => Ok(None),
            (false, Some(Step::Waiting(uri))) => Ok(Some(uri)),
            _ => Err("unexpected asynchronous host sequence".to_string()),
        }
    })
}

impl Events {
    pub fn busy(&self) -> bool {
        let d = self.0.borrow();
        d.pending.is_some() || !d.later.is_empty()
    }
    pub fn send(
        &self,
        root: &mut Root,
        name: &'static str,
        args: &[Value],
    ) -> Result<bool, String> {
        if self.busy() {
            let mut d = self.0.borrow_mut();
            if d.later.len() >= 256 {
                return Err("AC UI input queue full".into());
            }
            d.later.push_back((name, args.to_vec()));
            return Ok(false);
        }
        self.0.borrow_mut().start(root, name, args)
    }
    pub fn poll(&self, root: &mut Root) -> Result<bool, String> {
        let mut d = self.0.borrow_mut();
        if d.pending.is_some() {
            let Some((ticket, outcome)) = d.queue.as_mut().unwrap().try_result() else {
                return Ok(false);
            };
            let p = d.pending.take().unwrap();
            if p.ticket != ticket || p.revision != root.version() {
                return Err("stale AC UI response".into());
            }
            let bytes = outcome.unwrap_or_else(|err| {
                let message = format!("AC service {err:?}");
                serde_json::json!({"ok":false,"err_code":message})
                    .to_string()
                    .into_bytes()
            });
            attempt(root, p.event.0, &p.event.1, Step::Complete(p.uri, bytes))?;
            return Ok(true);
        }
        if let Some((name, args)) = d.later.pop_front() {
            return d.start(root, name, &args);
        }
        Ok(false)
    }
}
impl Driver {
    fn start(
        &mut self,
        root: &mut Root,
        name: &'static str,
        args: &[Value],
    ) -> Result<bool, String> {
        let Some(path) = super::async_route(name) else {
            root.on(name, args)?;
            return Ok(true);
        };
        let Some(uri) = attempt(root, name, args, Step::Capture(path))? else {
            return Ok(true);
        };
        if self.queue.is_none() {
            self.queue = Some(Queue::new(1).map_err(|e| e.to_string())?);
        }
        let ticket = self
            .queue
            .as_mut()
            .unwrap()
            .try_submit(Request::Get { uri: uri.clone() })
            .map_err(|_| "AC service worker unavailable".to_string())?;
        self.pending = Some(Pending {
            ticket,
            event: (name, args.to_vec()),
            uri,
            revision: root.version(),
        });
        Ok(false)
    }
}
