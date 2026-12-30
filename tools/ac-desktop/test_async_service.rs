// Standalone debug test fixture. See ASYNC_SERVICE.md for preparation.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

mod async_service {
    include!("async_service.rs");

    pub(super) fn interrupted() -> Queue {
        let (_, replies) = sync_channel(2);
        Queue {
            jobs: None,
            replies,
            capacity: 2,
            accepted: 2,
            returned: 0,
        }
    }
}
use async_service::{Failure, Queue, Rejected, Reply, Request, Ticket};

static START: OnceLock<Sender<()>> = OnceLock::new();
static RELEASE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
static SIDE_EFFECTS: AtomicUsize = AtomicUsize::new(0);

fn dispatch(op: u32, uri: &str, payload: &str) -> Result<Vec<u8>, i32> {
    match uri {
        "pause" => {
            START.get().unwrap().send(()).unwrap();
            let (lock, wake) = &RELEASE;
            let (released, _) = wake
                .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(3), |ready| {
                    !*ready
                })
                .unwrap();
            assert!(*released, "submit or poll blocked");
            Ok(vec![op as u8])
        }
        "post" => {
            assert_eq!(op, 3);
            Ok(payload.as_bytes().to_vec())
        }
        "side-effect" => {
            SIDE_EFFECTS.fetch_add(1, Ordering::SeqCst);
            panic!("failed after mutation")
        }
        "bad-route" => Err(-1102),
        _ => Ok(uri.as_bytes().to_vec()),
    }
}

fn get(uri: &str) -> Request {
    Request::Get {
        uri: uri.to_owned(),
    }
}

fn receive(queue: &mut Queue) -> (Ticket, Reply) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(item) = queue.try_result() {
            return item;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
}

#[test]
fn bounded_even_while_work_is_running_and_close_does_not_discard_jobs() {
    assert_eq!(
        Queue::new(0).err().unwrap().kind(),
        std::io::ErrorKind::InvalidInput
    );
    let (start, started) = channel();
    START.set(start).unwrap();
    let mut queue = Queue::new(2).unwrap();
    let first = queue.try_submit(get("pause")).unwrap();
    started.recv_timeout(Duration::from_secs(2)).unwrap();
    let second = queue
        .try_submit(Request::Post {
            uri: "post".to_owned(),
            payload: "后台 📗".to_owned(),
        })
        .unwrap();
    assert_eq!(
        queue.try_submit(get("third")),
        Err(Rejected::Full(get("third")))
    );
    assert!(queue.try_result().is_none());
    assert_eq!(queue.pending(), 2);
    queue.close();
    assert_eq!(
        queue.try_submit(get("fourth")),
        Err(Rejected::Closed(get("fourth")))
    );
    *RELEASE.0.lock().unwrap() = true;
    RELEASE.1.notify_one();
    assert_eq!(receive(&mut queue), (first, Ok(vec![1])));
    assert_eq!(
        receive(&mut queue),
        (second, Ok("后台 📗".as_bytes().to_vec()))
    );
    assert_eq!(queue.pending(), 0);
    assert_eq!(queue.try_result(), None);
}

#[test]
fn failures_are_reported_in_order_and_never_replayed() {
    let mut queue = Queue::new(2).unwrap();
    let first = queue.try_submit(get("side-effect")).unwrap();
    let second = queue.try_submit(get("bad-route")).unwrap();
    assert_eq!(receive(&mut queue), (first, Err(Failure::Panicked)));
    let third = queue.try_submit(get("later")).unwrap();
    queue.close();
    assert_eq!(receive(&mut queue), (second, Err(Failure::Service(-1102))));
    assert_eq!(receive(&mut queue), (third, Ok(b"later".to_vec())));
    assert_eq!(queue.try_result(), None);
    assert_eq!(SIDE_EFFECTS.load(Ordering::SeqCst), 1);
}

#[test]
fn worker_exit_does_not_leave_accepted_tickets_pending() {
    let mut queue = async_service::interrupted();
    let a = queue.try_result().unwrap();
    let b = queue.try_result().unwrap();
    assert_ne!(a.0, b.0);
    assert_eq!(a.1, Err(Failure::OutcomeUnknown));
    assert_eq!(b.1, Err(Failure::OutcomeUnknown));
    assert_eq!(queue.pending(), 0);
    assert_eq!(queue.try_result(), None);
}
