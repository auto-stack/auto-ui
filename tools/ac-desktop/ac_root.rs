// Native static ABI adapter. emit_root.py fills the typed frames at build time.
#[cfg(not(all(windows, target_arch = "x86_64", target_env = "msvc")))]
compile_error!("ac.static/1 requires Windows x64 MSVC");

use serde_json::{Map, Value};
use std::cell::UnsafeCell;
type Result<T> = std::result::Result<T, String>;
type Field = unsafe extern "system" fn(i64, i64, i32, i64) -> i32;
type Elem = unsafe extern "system" fn(i64, i32, i64, i32, i64) -> i32;
enum Member {
    Integer(usize),
    Wide(usize),
    Float(usize),
    Boolean(usize),
    Text,
}
type Members = &'static [(&'static str, Member)];
#[derive(Copy, Clone)]
enum Element {
    Integer,
    Wide,
    Boolean,
    Float,
    Text,
    Json,
    Object,
}
enum Kind {
    Integer,
    Wide,
    Float,
    Boolean,
    Text,
    List(Elem, Element),
    Rows(Elem, usize, Members),
}
static CELLS: &[(&str, Field, Kind)] = &[
    // @cells@
];

unsafe extern "system" {
    fn ac_rt_context_enter(ptr: i64) -> i32;
    fn ac_rt_context_leave(ptr: i64) -> i32;
    fn ac_rt_context_drop(ptr: i64) -> i32;
    // @abi@
}

fn check(op: &str, status: i32) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("AC {op} failed with status {status}"))
    }
}

// One aligned address for the whole root lifetime. No runtime pointer escapes
// a context lease. In particular all returned strings and records are owned.
#[derive(Debug)]
pub struct Root {
    memory: Box<[UnsafeCell<u64>]>,
    registered: bool,
}
struct Lease(i64);
impl Drop for Lease {
    fn drop(&mut self) {
        // SAFETY: every successful enter is paired with exactly one leave.
        if unsafe { ac_rt_context_leave(self.0) } != 0 {
            std::process::abort();
        }
    }
}

impl Root {
    fn ptr(&self) -> i64 {
        self.memory.as_ptr() as i64
    }
    fn enter(&self) -> Result<Lease> {
        let addr = self.ptr();
        // SAFETY: the root owns a stable, live, aligned allocation.
        check("enter", unsafe { ac_rt_context_enter(addr) })?;
        Ok(Lease(addr))
    }

    pub fn new() -> Result<Self> {
        let size = unsafe { state_size() };
        if size != EXPECTED_ROOT_BYTES {
            return Err("AC state layout mismatch".into());
        }
        let mut root = Self {
            memory: (0..(size as usize).div_ceil(8))
                .map(|_| UnsafeCell::new(0))
                .collect(),
            registered: false,
        };
        {
            let context = root.enter()?;
            root.registered = true;
            // acmod.call.0 opens the root and writes declaration defaults.
            // Bind *after* that reset and before the first application event.
            check("open", unsafe { state_init(context.0) })?;
            unsafe {
                crate::calendar_host::bind(context.0)?;
            }
        }
        root.on("Init", &[])?;
        Ok(root)
    }

    pub fn on(&mut self, name: &str, args: &[Value]) -> Result<()> {
        let session = self.enter()?;
        let ptr = session.0;
        // SAFETY: the emitter verified each machine signature against the
        // receipt. Borrowed UTF-8 arguments outlive this synchronous call.
        let status = match (name, args.len()) {
            // @dispatch@
            _ => {
                return Err(format!(
                    "unknown AC event or invalid arity: {name}/{}",
                    args.len()
                ))
            }
        };
        check(name, status)
    }

    pub fn state(&self) -> Result<Value> {
        let session = self.enter()?;
        let mut data = Map::new();
        for &(name, field, ref kind) in CELLS {
            let value = read(session.0, field, kind).map_err(|e| format!("AC {name}: {e}"))?;
            data.insert(name.to_owned(), value);
        }
        Ok(Value::Object(data))
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        if self.registered {
            let ptr = self.ptr();
            // SAFETY: dropping a registered root consumes its context. The
            // successful drop operation performs the matching leave itself.
            unsafe {
                if ac_rt_context_enter(ptr) != 0 {
                    std::process::abort();
                }
                let status = state_release(ptr);
                if ac_rt_context_drop(ptr) != 0 {
                    std::process::abort();
                }
                if status != 0 {
                    eprintln!("AC state_release status {status}");
                }
            }
        }
    }
}

fn copy(mut accessor: impl FnMut(i64, i32, i64) -> i32) -> Result<Vec<u8>> {
    let mut status = 0_i32;
    let mut bytes = vec![0u8; 32];
    let mut n = accessor(
        bytes.as_mut_ptr() as i64,
        32,
        (&mut status as *mut i32) as i64,
    );
    check("accessor", status)?;
    if n < 0 {
        let need = n
            .checked_neg()
            .filter(|s| (33..=64 * 1024 * 1024).contains(s))
            .ok_or_else(|| format!("invalid frame length {n}"))?;
        bytes.resize(need as usize, 0);
        n = accessor(
            bytes.as_mut_ptr() as i64,
            need,
            (&mut status as *mut i32) as i64,
        );
        check("accessor", status)?;
        if n != need {
            return Err(format!("expected {need} bytes, received {n}"));
        }
    }
    if n as usize > bytes.len() {
        return Err("oversized field image".into());
    }
    bytes.truncate(n as usize);
    Ok(bytes)
}

fn word(bytes: &[u8]) -> Result<i32> {
    let raw = bytes.get(..4).ok_or("truncated scalar")?;
    Ok(i32::from_le_bytes(raw.try_into().unwrap()))
}

fn wide_word(bytes: &[u8]) -> Result<Value> {
    let raw: [u8; 8] = bytes.try_into().map_err(|_| "invalid i64 width")?;
    Ok(i64::from_le_bytes(raw).into())
}

fn float_word(bytes: &[u8]) -> Result<Value> {
    let v = f32::from_bits(word(bytes)? as u32);
    if !v.is_finite() {
        return Err("non-finite float in AC state".into());
    }
    Ok(v.into())
}

// Static f32 payloads use a bit-exact i32 register in the AC call ABI.
fn float_bits(arg: &Value) -> Result<i32> {
    let v = arg.as_f64().ok_or("expected floating-point coordinate")? as f32;
    if !v.is_finite() {
        return Err("coordinate outside the f32 range".into());
    }
    Ok(v.to_bits() as i32)
}

fn read(ptr: i64, field: Field, kind: &Kind) -> Result<Value> {
    // SAFETY: this copy provides a writable buffer and status location. The
    // root is leased and all accessor frames were checked by the generator.
    let bytes = copy(|out, cap, status| unsafe { field(ptr, out, cap, status) })?;
    if !matches!(kind, Kind::Text | Kind::Wide) && bytes.len() != 4 {
        return Err("bad scalar width".into());
    }
    Ok(match *kind {
        Kind::Integer => word(&bytes)?.into(),
        Kind::Wide => wide_word(&bytes)?,
        Kind::Float => float_word(&bytes)?,
        Kind::Boolean => (word(&bytes)? != 0).into(),
        Kind::Text => String::from_utf8(bytes).map_err(|e| e.to_string())?.into(),
        Kind::Rows(element, ..) | Kind::List(element, _) => {
            let count = word(&bytes)?;
            if !(0..=1_000_000).contains(&count) {
                return Err("invalid list length".into());
            }
            let mut rows = Vec::with_capacity(count as usize);
            for index in 0..count {
                let image =
                    copy(|out, cap, status| unsafe { element(ptr, index, out, cap, status) })?;
                rows.push(match *kind {
                    Kind::Rows(_, extent, members) => record(&image, extent, members)?,
                    Kind::List(_, item) => list_item(image, item)?,
                    _ => unreachable!(),
                });
            }
            Value::Array(rows)
        }
    })
}

fn list_item(image: Vec<u8>, item: Element) -> Result<Value> {
    if matches!(item, Element::Integer | Element::Boolean | Element::Float) && image.len() != 4 {
        return Err("invalid AC list element width".into());
    }
    match item {
        Element::Integer => Ok(word(&image)?.into()),
        Element::Wide => wide_word(&image),
        Element::Boolean => match word(&image)? {
            0 => Ok(false.into()),
            1 => Ok(true.into()),
            _ => Err("invalid boolean list item".into()),
        },
        Element::Float => float_word(&image),
        Element::Text => String::from_utf8(image)
            .map(Value::String)
            .map_err(|e| e.to_string()),
        Element::Json | Element::Object => {
            let item_value: Value = serde_json::from_slice(&image).map_err(|e| e.to_string())?;
            if matches!(item, Element::Object) && !item_value.is_object() {
                return Err("invalid object list element".into());
            }
            Ok(item_value)
        }
    }
}

fn record(image: &[u8], extent: usize, members: Members) -> Result<Value> {
    let fixed = image.get(..extent).ok_or("truncated record")?;
    let mut tail = &image[extent..];
    let mut row = Map::new();
    for &(name, ref member) in members {
        let value = match *member {
            Member::Integer(at) => word(fixed.get(at..).ok_or("invalid integer offset")?)?.into(),
            Member::Wide(at) => wide_word(fixed.get(at..at + 8).ok_or("invalid i64 offset")?)?,
            Member::Float(at) => float_word(fixed.get(at..).ok_or("invalid float offset")?)?,
            Member::Boolean(at) => {
                (word(fixed.get(at..).ok_or("invalid boolean offset")?)? != 0).into()
            }
            Member::Text => {
                let n = usize::try_from(word(tail)?).map_err(|_| "negative field length")?;
                tail = &tail[4..];
                let text = std::str::from_utf8(tail.get(..n).ok_or("truncated string")?)
                    .map_err(|e| e.to_string())?;
                tail = &tail[n..];
                Value::String(text.to_owned())
            }
        };
        row.insert(name.to_owned(), value);
    }
    if !tail.is_empty() {
        return Err("unexpected trailing record bytes".into());
    }
    Ok(Value::Object(row))
}
