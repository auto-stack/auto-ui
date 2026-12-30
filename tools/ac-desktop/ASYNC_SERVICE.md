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
