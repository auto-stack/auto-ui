// Static Calendar service table. See ace-native acmod_host.rs v1 for the ABI.
// The two checked HTTP imports are synchronous in-process calls to the same
// repository as the native A2R application. There is no listening socket.
pub mod calendar_host {
    use serde_json::Value;
    use std::cell::RefCell;
    const UNSUPPORTED: i32 = -1102;
    const DENIED: i32 = -1103;
    const FAILURE: i32 = -1107;
    const FRAME: i32 = -1108;
    const BUDGET: i32 = -1109;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Arg {
        kind: u32,
        a: u64,
        b: u64,
    }

    #[repr(C)]
    struct Frame {
        argc: u32,
        status: i32,
        args: [Arg; 4],
        out: Arg,
    }

    #[repr(C)]
    struct Table {
        abi: u32,
        count: u32,
        ctx: i64,
        call: unsafe extern "system" fn(i64, u32, u32, *mut Frame) -> i32,
    }
    const _: () = {
        assert!(std::mem::size_of::<Arg>() == 24);
        assert!(std::mem::size_of::<Frame>() == 128);
        assert!(std::mem::offset_of!(Frame, out) == 104);
        assert!(std::mem::size_of::<Table>() == 24);
    };
    static TABLE: Table = Table {
        abi: 1,
        count: 27,
        ctx: 0,
        call,
    };
    thread_local! {
        // AC copies the out slice before its next host call. The buffer
        // stays alive across the return, independently for each OS thread.
        static REPLY:RefCell<Vec<u8>>=const { RefCell::new(Vec::new()) };
    }

    unsafe extern "system" {
        #[link_name = "acmod.host.bind.v1"]
        fn bind_entry(root: i64, table: i64) -> i32;
    }

    /// # Safety
    /// The calling thread must hold the active context guard for a live,
    /// opened root. Bind exactly once, before the first init invocation.
    pub unsafe fn bind(root: i64) -> Result<(), String> {
        let status = unsafe { bind_entry(root, std::ptr::addr_of!(TABLE) as i64) };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("calendar host.bind: {status}"))
        }
    }

    unsafe fn text(arg: &Arg) -> Result<&str, i32> {
        if arg.kind != 1 {
            return Err(FRAME);
        }
        if arg.b == 0 {
            return Ok("");
        }
        if arg.a == 0 || arg.b > isize::MAX as u64 {
            return Err(FRAME);
        }
        let bytes = unsafe { std::slice::from_raw_parts(arg.a as *const u8, arg.b as usize) };
        std::str::from_utf8(bytes).map_err(|_| FRAME)
    }

    unsafe extern "system" fn call(_: i64, service: u32, _seq: u32, ptr: *mut Frame) -> i32 {
        let Some(frame) = (unsafe { ptr.as_mut() }) else {
            return FRAME;
        };
        frame.out = Arg::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let payload = match (service, frame.argc) {
                (1, 1) => "",
                (3, 2) => unsafe { text(&frame.args[1])? },
                (1 | 3, _) => return Err(FRAME),
                _ => return Err(UNSUPPORTED),
            };
            let uri = unsafe { text(&frame.args[0])? };
            let bytes = dispatch(service, uri, payload)?;
            if bytes.len() > i32::MAX as usize {
                return Err(BUDGET);
            }
            REPLY.with(|cell| {
                let mut owner = cell.borrow_mut();
                *owner = bytes;
                frame.out = Arg {
                    kind: 1,
                    a: owner.as_ptr() as u64,
                    b: owner.len() as u64,
                };
            });
            Ok(())
        }));
        frame.status = result.unwrap_or(Err(FAILURE)).err().unwrap_or(0);
        frame.status
    }

    struct Args(Value);
    impl Args {
        fn parse(service: u32, query: &str, payload: &str, names: &[&str]) -> Result<Self, i32> {
            if service == 3 {
                if !query.is_empty() {
                    return Err(FRAME);
                }
                let value: Value = serde_json::from_str(payload).map_err(|_| FRAME)?;
                if value.as_object().map(|o| o.len()) != Some(names.len()) {
                    return Err(FRAME);
                }
                return Ok(Self(value));
            }
            // The AC API projector concatenates named fields in declaration
            // order without URL escaping. Split only at declared delimiters.
            let mut json = serde_json::Map::new();
            let mut rest = query;
            for (i, &name) in names.iter().enumerate() {
                let value = rest
                    .strip_prefix(name)
                    .and_then(|s| s.strip_prefix('='))
                    .ok_or(FRAME)?;
                let field = if let Some(next) = names.get(i + 1) {
                    let sep = format!("&{next}=");
                    let at = value.rfind(&sep).ok_or(FRAME)?;
                    rest = &value[at + 1..];
                    &value[..at]
                } else {
                    rest = "";
                    value
                };
                json.insert(name.to_owned(), Value::String(field.into()));
            }
            if !rest.is_empty() {
                return Err(FRAME);
            }
            Ok(Self(Value::Object(json)))
        }
        fn str(&self, key: &str) -> Result<&str, i32> {
            self.0[key].as_str().ok_or(FRAME)
        }
        fn int(&self, key: &str) -> Result<i64, i32> {
            self.0[key]
                .as_i64()
                .or_else(|| self.0[key].as_str()?.parse().ok())
                .ok_or(FRAME)
        }
        fn bool(&self, key: &str) -> Result<bool, i32> {
            self.0[key].as_bool().ok_or(FRAME)
        }
    }
    fn dispatch(service: u32, uri: &str, payload: &str) -> Result<Vec<u8>, i32> {
        let route = uri.strip_prefix("auto:app:").ok_or(DENIED)?;
        let (path, query) = route.split_once('?').unwrap_or((route, ""));
        match (service, path) {
            // GENERATED ROUTES
            _ => Err(UNSUPPORTED),
        }
    }

    // GENERATED MODULES
}
