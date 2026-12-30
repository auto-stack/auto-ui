// Opt-in host API for independent calls to the generated application routes.
// No borrowed frame, UI handle, active root or continuation crosses threads.
use std::io;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError};

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Get { uri: String },
    Post { uri: String, payload: String },
}

/// A ticket is unique within its owning queue. Never compare across queues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket(u64);

/// A rejected request has never been dispatched. Ownership returns to the caller.
#[derive(Debug, PartialEq, Eq)]
pub enum Rejected {
    Full(Request),
    Closed(Request),
    Exhausted(Request),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Service(i32),
    Panicked,
    /// The worker ended without a reply. A side effect might have occurred.
    OutcomeUnknown,
}

pub type Reply = Result<Vec<u8>, Failure>;

/// One FIFO worker per queue. The capacity includes jobs in flight and
/// replies awaiting collection. Closing stops admission without waiting.
/// Keep polling until pending() is zero if every outcome must be observed.
pub struct Queue {
    jobs: Option<SyncSender<Request>>,
    replies: Receiver<Reply>,
    capacity: u16,
    accepted: u64,
    returned: u64,
}

impl Queue {
    pub fn new(capacity: u16) -> io::Result<Self> {
        if capacity == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "empty service queue",
            ));
        }
        let (jobs, incoming) = sync_channel(usize::from(capacity));
        let (outgoing, replies) = sync_channel(usize::from(capacity));
        std::thread::Builder::new()
            .name("ac-http-service".into())
            .spawn(move || {
                for request in incoming {
                    let result = std::panic::catch_unwind(|| match request {
                        Request::Get { uri } => super::dispatch(1, &uri, ""),
                        Request::Post { uri, payload } => super::dispatch(3, &uri, &payload),
                    });
                    let reply = match result {
                        Ok(Ok(bytes)) if bytes.len() > i32::MAX as usize => {
                            Err(Failure::Service(-1109))
                        }
                        Ok(response) => response.map_err(Failure::Service),
                        Err(_) => Err(Failure::Panicked),
                    };
                    // Each accepted job reserves one reply slot. A dropped
                    // receiver discards replies, not already accepted jobs.
                    let _ = outgoing.send(reply);
                }
            })?;
        Ok(Self {
            jobs: Some(jobs),
            replies,
            capacity,
            accepted: 0,
            returned: 0,
        })
    }

    pub fn pending(&self) -> u64 {
        self.accepted - self.returned
    }

    pub fn close(&mut self) {
        self.jobs = None;
    }

    pub fn try_submit(&mut self, request: Request) -> Result<Ticket, Rejected> {
        let Some(jobs) = self.jobs.as_ref() else {
            return Err(Rejected::Closed(request));
        };
        if self.pending() >= u64::from(self.capacity) {
            return Err(Rejected::Full(request));
        }
        let Some(next) = self.accepted.checked_add(1) else {
            return Err(Rejected::Exhausted(request));
        };
        match jobs.try_send(request) {
            Ok(()) => {
                self.accepted = next;
                Ok(Ticket(next))
            }
            Err(TrySendError::Full(req)) => Err(Rejected::Full(req)),
            Err(TrySendError::Disconnected(req)) => {
                self.close();
                Err(Rejected::Closed(req))
            }
        }
    }

    /// Every accepted call has exactly one outcome in acceptance order.
    /// Never retry a failed or uncertain call here.
    pub fn try_result(&mut self) -> Option<(Ticket, Reply)> {
        if self.pending() == 0 {
            return None;
        }
        let reply = match self.replies.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                self.close();
                Err(Failure::OutcomeUnknown)
            }
        };
        self.returned += 1;
        Some((Ticket(self.returned), reply))
    }
}
