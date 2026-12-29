//! Value stack for AC native service objects. The caller owns a separate
//! context for each request. No global current frame, interpreter or JIT.
use serde_json::Value as V;
use std::sync::OnceLock;
type Fallible<T> = Result<T, String>;
const NONE: u32 = u32::MAX;
#[derive(Default)]
struct Context {
    values: Vec<V>,
    frames: Vec<usize>,
    args: Vec<V>,
    result: V,
    error: String,
}
impl Context {
    fn step(&mut self, key: &str, out: u32, x: &[u32]) -> Fallible<i32> {
        let base = self.frames.last().copied().unwrap_or(0);
        let slots = &mut self.values[base..];
        let dst = out as usize;
        let a = x.first().copied().unwrap_or(NONE) as usize;
        match key {
            "enter" => {
                if self.args.len() != a
                    || a > dst
                    || self.frames.len() >= 256
                    || self.values.len() + dst > 2_000_000
                {
                    self.args.clear();
                    return Err("bad service argument count or stack limit exceeded".into());
                }
                let start = self.values.len();
                self.frames.push(start);
                self.values.append(&mut self.args);
                self.values.resize(start + dst, V::Null);
            }
            "leave" | "abort" => {
                self.result = if out == NONE {
                    V::Null
                } else {
                    slots[dst].take()
                };
                self.frames.pop().ok_or("frame underflow")?;
                self.values.truncate(base);
                return Ok((key == "abort") as i32);
            }
            "truth" => return Ok(crate::service_values::truth(&slots[dst]) as i32),
            "lit" => slots[dst] = constants()?[a].clone(),
            "copy" => slots[dst] = slots[a].clone(),
            "push" => self.args.push(slots[dst].clone()),
            "pull" => slots[dst] = self.result.take(),
            "take_error" => slots[dst] = std::mem::take(&mut self.error).into(),
            _ => {
                let n = x.iter().position(|s| *s == NONE).unwrap_or(x.len());
                slots[dst] = crate::service_values::eval(key, slots, &x[..n])
                    .map_err(|e| format!("{key}: {e}"))?;
            }
        }
        Ok(0)
    }
    fn call(&mut self, k: &str, out: u32, x: &[u32]) -> i32 {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.step(k, out, x)));
        match r {
            Ok(Ok(code)) => code,
            Ok(Err(e)) => {
                self.error = e;
                1
            }
            Err(_) => {
                self.error = format!("service failure in {k}");
                1
            }
        }
    }
}
fn constants() -> Fallible<&'static [V]> {
    static DATA: OnceLock<Fallible<Vec<V>>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_slice(include_bytes!("constants.json")).map_err(|e| e.to_string())
    })
    .as_deref()
    .map_err(Clone::clone)
}
macro_rules! binding {
    ($sym:ident, $k:literal $(, $arg:ident)*) => {
        #[no_mangle]
        extern "C" fn $sym(cx: &mut Context, out: u32, $($arg:u32),*) -> i32 {
            cx.call($k, out, &[$($arg),*])
        }
    };
}
pub(crate) fn invoke(id: usize, args: Vec<V>) -> Fallible<V> {
    constants()?;
    let mut state = Context {
        args,
        ..Default::default()
    };
    // The object is validated at link time and may borrow this state only
    // synchronously. No Rust reference to a frame survives a nested call.
    let ptr = std::ptr::addr_of_mut!(state).cast::<std::ffi::c_void>();
    let code = unsafe { entry(id, ptr)? };
    if code != 0 {
        return Err(state.error);
    }
    if !state.frames.is_empty() || !state.args.is_empty() {
        return Err("unbalanced service frame".into());
    }
    Ok(state.result)
}
include!("service_symbols.rs");
