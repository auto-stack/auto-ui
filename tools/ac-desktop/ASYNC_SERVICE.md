# Optional background requests for AC desktop hosts

Pass `--async-services` to `independent.py` or `async_services=True` to
`service_link.stage` to expose `crate::async_service` in an HTTP-enabled host.
The generated API uses the existing checked `auto:app:` GET and POST routes.
It never opens a socket. Existing AC imports and event handlers remain synchronous.
The flag alone starts no worker. A host must create a queue and explicitly
submit independent operations that can safely run off the UI thread.

```rust
use crate::async_service::{Queue, Request};

// Keep the queue in host state across UI updates.
let mut jobs = Queue::new(8)?;
let request = Request::Get { uri: "auto:app:/api/v1/now".into() };
match jobs.try_submit(request) {
    Ok(ticket) => remember(ticket),
    Err(rejection) => report_rejection(rejection),
}

// In a later UI update, match the reply to its original owner.
while let Some((ticket, reply)) = jobs.try_result() {
    handle_completion(ticket, reply);
}
```

Each queue runs one FIFO worker. Only owned strings cross to the worker.
POST takes `Request::Post { uri, payload }` with the same JSON body as a
synchronous call. No active root, event, continuation or FFI frame is retained.
Use one queue for operations that must be ordered together. Separate queues
and synchronous calls can execute concurrently. UI-affine operations must
stay on the UI thread.

- Capacity bounds the number of accepted calls with uncollected replies,
  including the running call. The caller should also bound request sizes.
- Submission and polling never wait for service completion. A full, closed
  or ticket-exhausted queue returns the unsubmitted request to its caller.
  Tickets are unique within a queue. `None` means no result is ready.
- The worker dispatches each accepted request at most once. Results are
  owned JSON bytes or an explicit failure. A service error preserves its
  status code. JSON values such as `false` can still indicate application
  failure. Check both layers.
- Unwinding Rust panics produce `Panicked`. Worker disconnection without
  an answer yields `OutcomeUnknown` for each outstanding ticket. Side effects
  may already have happened. Never automatically replay requests or events.
  Process aborts and indefinitely blocked calls cannot be recovered here.
- To shut down, call `close()` and continue polling over subsequent updates
  until `pending() == 0`. Dropping the queue discards replies. Accepted
  work can continue as long as the process lives. There is no cancellation
  or durable storage.

## Standalone checks

Prepare the Rust test binary from this directory, then run the tests.

```powershell
rustc --edition=2021 --test test_async_service.rs -o "$env:TEMP/ac-queue-test.exe"
& "$env:TEMP/ac-queue-test.exe"
python -B -m unittest test_service_link
```

## Read-only UI events

An HTTP-only root without an existing timer can use a more specific mode.
For the current desktop Calendar build, pass both of these options to
independent.py.

~~~text
--async-read RunSearch=/api/v1/events/search
--async-read ExportIcs=/api/v1/export/ics
~~~

This switch enables the queue and connects the named root messages to
the Iced event loop. Each selected handler must be deterministic, may
perform zero or one declared application GET, and must have no external
effects before or after that read. Do not select a mutating handler.
The GET result is expected to be a JSON object with ok and err_code for
an error. No POST or editor operation can be submitted by this adapter.

The first attempt yields at the call and the static ABI rolls the event
back. Only the owned URI crosses to the worker. The active root subscribes
to an 8 ms tick while work is pending. The UI thread verifies the ticket
and revision before re-entering the event. The host gives it the stored
response at the same sequence and URI without dispatching another GET.
Unexpected service, sequence or path fails closed. An empty query stays
synchronous. Each root can hold one read and up to 256 later root
dispatches in arrival order. Overflow or a stale revision is reported on
stderr. A stalled read delays the remaining dispatches. Closing the root
can discard the result. Worker execution is not cancelled.

For verification, compile async_calendar_probe.rs in place of the entry
point of a generated Calendar host. Keep the identical AC object set and
service modules. Run in an isolated calendar test directory with a fixed
test date. Running without arguments checks suspension, rendering, captured
input, FIFO delivery, independent roots, drop and a non-suspending branch.
Run a second instance with --iced-probe to exercise the actual renderer
subscription and check that polling stops after the response.
