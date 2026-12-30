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
    List,
    Nested(Members),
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
    Record(usize, Members),
}
enum Kind {
    Integer,
    Wide,
    Float,
    Boolean,
    Text,
    Optional(Elem, Element),
    List(Elem, Element),
    Rows(Elem, usize, Members),
    Record(usize, Members),
}
static CELLS: &[(&str, Field, Kind)] = &[
    // @cells@
];
const DIRTY_BYTES: usize = EXPECTED_DIRTY_BYTES;
const FOCUS: Option<usize> = FOCUS_ORDINAL;
const NAVIGATION: Option<usize> = NAVIGATION_ORDINAL;

pub struct Changes {
    pub fields: Vec<(usize, Value)>,
    pub focus: Option<String>,
    pub navigation: Vec<String>,
    pub version: u64,
}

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
    version: u64,
    projected: Option<u64>,
    pending: [u8; DIRTY_BYTES],
    focus: Option<String>,
    navigation: Vec<String>,
    lists: ListImages,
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
            version: 0,
            projected: None,
            pending: [0; DIRTY_BYTES],
            focus: None,
            navigation: Vec::new(),
            lists: ListImages::default(),
        };
        {
            let context = root.enter()?;
            root.registered = true;
            // acmod.call.0 opens the root and writes declaration defaults.
            // Bind *after* that reset and before the first application event.
            check("open", unsafe { state_init(context.0) })?;
            // @bind@
        }
        root.on("Init", &[])?;
        Ok(root)
    }

    pub fn on(&mut self, name: &str, args: &[Value]) -> Result<()> {
        if self.try_on(name, args)? {
            Ok(())
        } else {
            Err(format!("AC {name} suspended without an event driver"))
        }
    }

    /// False means the ABI rolled this attempt back at a pending host call.
    /// Do not publish state or advance the revision until it commits.
    pub(crate) fn try_on(&mut self, name: &str, args: &[Value]) -> Result<bool> {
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
        if status == 1 {
            return Ok(false);
        }
        check(name, status)?;
        self.version = self.version.checked_add(1).ok_or("AC revision overflow")?;
        // The ABI resets outbound queues at the start of each event. Capture
        // requests even when several child events run before the owning App
        // can take them. A snapshot or a clone must not replay a request.
        let queue = |index: usize| -> Result<Vec<String>> {
            let (_, field, ref kind) = CELLS[index];
            serde_json::from_value(read(ptr, field, kind)?).map_err(|e| e.to_string())
        };
        if let Some(i) = FOCUS {
            if let Some(target) = queue(i)?.pop() {
                self.focus = Some(target);
            }
        }
        if let Some(i) = NAVIGATION {
            self.navigation.extend(queue(i)?);
        }
        Ok(true)
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    // Only the owning App acknowledges a projection. A child may need the
    // new Store immediately, but draining its bits must not starve the App.
    // App clones that share this root track their own projection versions.
    pub fn changes(&mut self, seen: Option<u64>, child: bool) -> Result<Changes> {
        let session = self.enter()?;
        let mut bits = [0u8; DIRTY_BYTES];
        // SAFETY: the ABI requires the exact number of receipt-order bytes.
        let n = unsafe { state_dirty(session.0, bits.as_mut_ptr() as i64, DIRTY_BYTES as i32) };
        if n != DIRTY_BYTES as i32 {
            self.projected = None;
            return Err(format!("expected {DIRTY_BYTES} AC dirty bytes, got {n}"));
        }
        for (dest, src) in self.pending.iter_mut().zip(bits) {
            *dest |= src;
        }
        let full = seen.is_none() || seen != self.projected;
        if !child {
            // Leave the baseline invalid if a frame cannot be read. The
            // next attempt must ignore even successfully refreshed images.
            self.projected = None;
        }
        let mut fields = Vec::new();
        for (i, &(name, field, ref kind)) in CELLS.iter().enumerate() {
            if Some(i) == FOCUS
                || Some(i) == NAVIGATION
                || (!full && self.pending[i / 8] & (1 << (i % 8)) == 0)
            {
                continue;
            }
            let result = if !child && matches!(kind, Kind::List(..) | Kind::Rows(..)) {
                self.lists.changed(i, session.0, field, kind, full)
            } else {
                read(session.0, field, kind).map(Some)
            };
            if let Some(value) = result.map_err(|e| format!("AC {name}: {e}"))? {
                fields.push((i, value));
            }
        }
        let (focus, navigation) = if child {
            (None, Vec::new())
        } else {
            self.pending.fill(0);
            self.projected = Some(self.version);
            (self.focus.take(), std::mem::take(&mut self.navigation))
        };
        Ok(Changes {
            fields,
            focus,
            navigation,
            version: self.version,
        })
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

fn copy(accessor: impl FnMut(i64, i32, i64) -> i32) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    append(&mut bytes, 32, accessor)?;
    Ok(bytes)
}

fn append(bytes: &mut Vec<u8>, capacity: i32, mut accessor: impl FnMut(i64, i32, i64) -> i32) -> Result<usize> {
    let mut status = 0_i32;
    let start = bytes.len();
    bytes.resize(start + capacity as usize, 0);
    let mut n = accessor(
        bytes[start..].as_mut_ptr() as i64,
        capacity,
        (&mut status as *mut i32) as i64,
    );
    check("accessor", status)?;
    if n < 0 {
        let need = n
            .checked_neg()
            .filter(|s| *s > capacity && *s <= 64 * 1024 * 1024)
            .ok_or_else(|| format!("invalid frame length {n}"))?;
        bytes.resize(start + need as usize, 0);
        n = accessor(
            bytes[start..].as_mut_ptr() as i64,
            need,
            (&mut status as *mut i32) as i64,
        );
        check("accessor", status)?;
        if n != need {
            return Err(format!("expected {need} bytes, received {n}"));
        }
    }
    if n as usize > bytes.len() - start {
        return Err("oversized field image".into());
    }
    bytes.truncate(start + n as usize);
    Ok(n as usize)
}

// Lists may change in place, so the current AC ABI marks them on every
// commit. Compare length-prefixed wire images, never pointers or just lengths.
// Bound retained copies independently of application document sizes.
#[derive(Debug, Default)]
struct ListImages {
    values: std::collections::BTreeMap<usize, Box<[u8]>>,
    retained: usize,
    scratch: Vec<u8>,
}

impl ListImages {
    fn changed(
        &mut self,
        i: usize,
        ptr: i64,
        field: Field,
        kind: &Kind,
        full: bool,
    ) -> Result<Option<Value>> {
        const BUDGET: usize = 4 << 20;
        let element = match *kind {
            Kind::List(f, _) | Kind::Rows(f, ..) => f,
            _ => return Err("non-list projection".into()),
        };
        let image = &mut self.scratch;
        image.clear();
        if append(image, 4, |out, cap, status| unsafe {
            field(ptr, out, cap, status)
        })? != 4
        {
            return Err("invalid AC list header".into());
        }
        let count = word(image)?;
        if !(0..=1_000_000).contains(&count) {
            return Err("invalid list length".into());
        }
        let old = self.values.get(&i);
        let other = self.retained - old.map_or(0, |b| b.len());
        // Even a short-buffer probe serializes each dynamic row. Predict
        // capacity from the prior image. Hints can be stale after reordering;
        // still read every row, compare the bytes and retry larger frames.
        let mut prior = old.and_then(|bytes| bytes.get(4..)).unwrap_or_default();
        for index in 0..count {
            let capacity = if prior.len() >= 4 {
                let size = word(prior)? as usize;
                prior = prior.get(4 + size..).ok_or("corrupt cached list frame")?;
                size.clamp(32, 64 * 1024) as i32
            } else {
                32
            };
            let at = image.len();
            image.extend_from_slice(&[0; 4]);
            let n = append(image, capacity, |out, cap, status| unsafe {
                element(ptr, index, out, cap, status)
            })?;
            image[at..at + 4].copy_from_slice(&(n as u32).to_le_bytes());
            if other + image.len() > BUDGET {
                self.values.remove(&i);
                self.retained = other;
                self.scratch = Vec::new();
                return read(ptr, field, kind).map(Some);
            }
        }
        if !full && old.is_some_and(|b| b.as_ref() == image.as_slice()) {
            return Ok(None);
        }
        let mut data = &image[4..];
        let mut result = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let n = word(data)? as usize;
            let (row, rest) = data[4..].split_at(n);
            data = rest;
            result.push(match *kind {
                Kind::Rows(_, width, members) => record(row, width, members)?,
                Kind::List(_, item) => list_item(row.to_vec(), item)?,
                _ => unreachable!(),
            });
        }
        self.retained = other + image.len();
        self.values.insert(i, image.as_slice().into());
        Ok(Some(Value::Array(result)))
    }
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
    if !matches!(kind, Kind::Text | Kind::Wide | Kind::Record(..)) && bytes.len() != 4 {
        return Err("bad scalar width".into());
    }
    Ok(match *kind {
        Kind::Record(extent, members) => record(&bytes, extent, members)?,
        Kind::Integer => word(&bytes)?.into(),
        Kind::Wide => wide_word(&bytes)?,
        Kind::Float => float_word(&bytes)?,
        Kind::Boolean => (word(&bytes)? != 0).into(),
        Kind::Text => String::from_utf8(bytes).map_err(|e| e.to_string())?.into(),
        Kind::Optional(element, item) => match word(&bytes)? {
            0 => Value::Null,
            1 => {
                let image = copy(|out, cap, status| unsafe { element(ptr, 0, out, cap, status) })?;
                list_item(image, item)?
            }
            _ => return Err("invalid AC optional count".into()),
        },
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
        Element::Record(extent, members) => record(&image, extent, members),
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
    let value = record_object(fixed, &mut tail, members)?;
    if !tail.is_empty() {
        return Err("unexpected trailing record bytes".into());
    }
    Ok(value)
}

// All offsets are relative to the root record. Nested fields share the
// serialized text cursor. A group never interprets a raw text pointer.
fn record_object(fixed: &[u8], tail: &mut &[u8], members: Members) -> Result<Value> {
    let mut row = Map::new();
    for &(name, ref member) in members {
        let value = match *member {
            Member::Integer(at) => word(fixed.get(at..).ok_or("invalid integer offset")?)?.into(),
            Member::Wide(at) => wide_word(fixed.get(at..at + 8).ok_or("invalid i64 offset")?)?,
            Member::Float(at) => float_word(fixed.get(at..).ok_or("invalid float offset")?)?,
            Member::Boolean(at) => {
                (word(fixed.get(at..).ok_or("invalid boolean offset")?)? != 0).into()
            }
            Member::Nested(fields) => record_object(fixed, tail, fields)?,
            Member::Text | Member::List => {
                let n = usize::try_from(word(tail)?).map_err(|_| "negative field length")?;
                let field = tail.get(4..4 + n).ok_or("truncated record field")?;
                *tail = &tail[4 + n..];
                if matches!(member, Member::List) {
                    let items: Vec<Value> = serde_json::from_slice(field)
                        .map_err(|e| format!("invalid nested list {name}: {e}"))?;
                    if items.len() > 1_000_000 {
                        return Err("invalid nested list length".into());
                    }
                    Value::Array(items)
                } else {
                    Value::String(std::str::from_utf8(field).map_err(|e| e.to_string())?.to_owned())
                }
            }
        };
        row.insert(name.to_owned(), value);
    }
    Ok(Value::Object(row))
}
