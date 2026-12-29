//! Value stack for AC native service objects. The caller owns a separate
//! context for each request. No global current frame, interpreter or JIT.
use serde_json::Value as V;
use std::sync::OnceLock;
type Fallible<T> = Result<T, String>;
const NONE: u32 = u32::MAX;
#[derive(Clone, Copy, Default)]
struct Frame {
    base: usize,
    first: usize,
    end: usize,
}

#[derive(Default)]
struct Context {
    values: Vec<V>,
    frames: Vec<Frame>,
    // Absolute indices into values, never pointers across a Vec resize.
    // A callee may read a suspended caller's parameter until its first
    // assignment or mutation. Repeated arguments have distinct bindings.
    arguments: Vec<usize>,
    result: V,
    error: String,
}

impl Context {
    fn enter(&mut self, size: usize, arity: usize) -> Fallible<i32> {
        let first = self.frames.last().map_or(0, |f| f.end);
        let end = self.arguments.len();
        // Top-level arguments are already owned by this request.
        let (base, supplied) = if self.frames.is_empty() {
            (0, self.values.len())
        } else {
            (self.values.len(), end - first)
        };
        if supplied != arity || arity > size || self.frames.len() >= 256 || base + size > 2_000_000
        {
            self.arguments.truncate(first);
            return Err("bad service argument count or stack limit exceeded".into());
        }
        self.frames.push(Frame { base, first, end });
        self.values.resize(base + size, V::Null);
        Ok(0)
    }

    fn step(&mut self, key: &str, out: u32, x: &[u32]) -> Fallible<i32> {
        let dst = out as usize;
        let a = x.first().copied().unwrap_or(NONE) as usize;
        if key == "enter" {
            return self.enter(dst, a);
        }
        let frame = *self.frames.last().ok_or("frame underflow")?;
        let base = frame.base;
        let bindings = &mut self.arguments[frame.first..frame.end];
        let resolve = |slot: usize| bindings.get(slot).copied().unwrap_or(base + slot);
        match key {
            "leave" | "abort" => {
                self.result = if out == NONE {
                    V::Null
                } else {
                    let source = resolve(dst);
                    if source < base {
                        self.values[source].clone()
                    } else {
                        self.values[source].take()
                    }
                };
                self.frames.pop();
                self.arguments.truncate(frame.first);
                self.values.truncate(base);
                return Ok((key == "abort") as i32);
            }
            "truth" => return Ok(crate::service_values::truth(&self.values[resolve(dst)]) as i32),
            "push" => {
                // The service object emits consecutive pushes followed
                // immediately by enter. No caller writes can intervene.
                if dst >= self.values.len() - base {
                    return Err("invalid argument slot".into());
                }
                let source = resolve(dst);
                self.arguments.push(source);
                return Ok(0);
            }
            _ => {}
        }
        let value = match key {
            "lit" => constants()?[a].clone(),
            "copy" => self.values[resolve(a)].clone(),
            "pull" => self.result.take(),
            "take_error" => std::mem::take(&mut self.error).into(),
            _ => {
                let n = x.iter().position(|s| *s == NONE).unwrap_or(x.len());
                if n > 5 {
                    return Err("invalid service arity".into());
                }
                let mut ids = [0u32; 5];
                if n != 0 && crate::service_values::mutates_receiver(key) && a < bindings.len() {
                    let source = bindings[a];
                    if source < base {
                        self.values[base + a] = self.values[source].clone();
                        bindings[a] = base + a;
                    }
                }
                for (target, &i) in ids.iter_mut().zip(&x[..n]) {
                    let slot = i as usize;
                    if slot >= self.values.len() - base {
                        return Err(format!("{key}: invalid frame slot"));
                    }
                    *target = bindings.get(slot).copied().unwrap_or(base + slot) as u32;
                }
                crate::service_values::eval(key, &mut self.values, &ids[..n])
                    .map_err(|e| format!("{key}: {e}"))?
            }
        };
        self.values[base + dst] = value;
        if dst < bindings.len() {
            bindings[dst] = base + dst;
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
        values: args,
        ..Default::default()
    };
    // The object is validated at link time and may borrow this state only
    // synchronously. No Rust reference to a frame survives a nested call.
    let ptr = std::ptr::addr_of_mut!(state).cast::<std::ffi::c_void>();
    let code = unsafe { entry(id, ptr)? };
    if code != 0 {
        return Err(state.error);
    }
    if !state.frames.is_empty() || !state.arguments.is_empty() {
        return Err("unbalanced service frame".into());
    }
    Ok(state.result)
}
include!("service_symbols.rs");

#[cfg(test)]
mod frame_tests {
    use super::*;
    use serde_json::json;

    fn root(args: Vec<V>) -> Context {
        let n = args.len() as u32;
        let mut c = Context {
            values: args,
            ..Default::default()
        };
        c.step("enter", n + 3, &[n]).unwrap();
        c
    }

    #[test]
    fn nested_immutable_arguments_use_original_slots_across_growth() {
        let mut c = root(vec![json!("文".repeat(4096))]);
        for _ in 0..4 {
            c.step("push", 0, &[]).unwrap();
            c.step("enter", 256, &[1]).unwrap();
            assert_eq!(c.arguments.last(), Some(&0));
            assert!(c.values[c.frames.last().unwrap().base].is_null());
            c.step("method.len", 1, &[0]).unwrap();
            assert_eq!(c.values[c.frames.last().unwrap().base + 1], 4096);
        }
        for _ in 0..4 {
            c.step("leave", 0, &[]).unwrap();
            c.step("pull", 1, &[]).unwrap();
        }
        assert_eq!(c.values[0], json!("文".repeat(4096)));
        assert_eq!(c.values[1], c.values[0]);
        assert!(c.arguments.is_empty());
    }

    #[test]
    fn duplicate_inputs_detach_only_the_mutated_receiver() {
        let mut c = root(vec![json!([2, 1]), json!(3)]);
        for i in [0, 0, 1] {
            c.step("push", i, &[]).unwrap();
        }
        c.step("enter", 5, &[3]).unwrap();
        c.step("method.sort", 3, &[0]).unwrap();
        c.step("method.push", 3, &[0, 2]).unwrap();
        c.step("method.pop", 4, &[1]).unwrap();
        c.step("copy", 2, &[1]).unwrap();
        let base = c.frames.last().unwrap().base;
        assert_eq!(c.values[base], json!([1, 2, 3]));
        assert_eq!(c.values[base + 1], json!([2]));
        assert_eq!(c.values[base + 2], json!([2]));
        assert_eq!(c.values[base + 4], json!(1));
        c.step("leave", 0, &[]).unwrap();
        assert_eq!(c.result, json!([1, 2, 3]));
        assert_eq!(c.values[0], json!([2, 1]));
        assert_eq!(c.values[1], 3);
    }

    #[test]
    fn aborted_object_edits_and_refused_enter_do_not_escape() {
        let mut c = root(vec![json!({"k":1}), json!("k"), json!(2)]);
        c.step("push", 0, &[]).unwrap();
        assert!(c.step("enter", 5, &[2]).is_err());
        assert!(c.arguments.is_empty());
        for i in 0..3 {
            c.step("push", i, &[]).unwrap();
        }
        c.step("enter", 5, &[3]).unwrap();
        c.step("op.set", 4, &[0, 1, 2]).unwrap();
        c.step("op.field", 3, &[0, 1]).unwrap();
        assert_eq!(c.values[c.frames.last().unwrap().base + 3], 2);
        assert!(c.step("op.field", 3, &[0, u32::MAX - 1]).is_err());
        assert_eq!(c.step("abort", NONE, &[]).unwrap(), 1);
        assert!(c.arguments.is_empty());
        assert_eq!(c.values[0], json!({"k":1}));
    }
}
