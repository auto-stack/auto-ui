// Transient, checked handles shared by all AACE units of one Store dispatch.
// Only JSON values, never arena handles or callbacks, can leave a transaction.
use serde_json::{json, Value as V};
use std::cell::RefCell;

#[derive(Default)]
struct Arena {
    items: Vec<V>,
    slots: Vec<i32>,
    more: [i32; 8],
    steps: usize,
    failed: bool,
    focus: Option<String>,
    route: String,
    navigate: Option<String>,
    writes: Vec<(String, String)>,
    checkpoints: Vec<(Vec<V>, Vec<i32>, Option<String>, Option<String>, usize)>,
}

thread_local! {
    static ARENA: RefCell<Arena> = RefCell::new(Arena::default());
}

fn heap<R>(f: impl FnOnce(&mut Arena) -> R) -> R {
    ARENA.with(|a| f(&mut a.borrow_mut()))
}

fn text(v: &V) -> String {
    match v {
        V::String(s) => s.to_owned(),
        V::Null => String::new(),
        _ => v.to_string(),
    }
}

fn integer(v: &V) -> Option<i32> {
    v.as_i64()?.try_into().ok()
}

fn lookup<'a>(obj: &'a V, key: &V) -> Option<&'a V> {
    match key {
        V::String(k) => obj.get(k),
        V::Number(n) => obj.get(n.as_u64()? as usize),
        _ => None,
    }
}

fn size(v: &V) -> Option<i32> {
    match v {
        V::Array(a) => a.len().try_into().ok(),
        V::String(s) => s.chars().count().try_into().ok(),
        _ => None,
    }
}

fn binary(op: i32, a: &V, b: &V) -> Option<V> {
    match op {
        20 => return Some(V::Bool(a.as_bool()? || b.as_bool()?)),
        21 => return Some(V::Bool(a.as_bool()? && b.as_bool()?)),
        22 => return Some(V::Bool(a == b)),
        23 => return Some(V::Bool(a != b)),
        28 if a.is_string() || b.is_string() => return Some(V::String(text(a) + &text(b))),
        _ => {}
    }
    let (x, y) = (integer(a)?, integer(b)?);
    Some(match op {
        24 => V::Bool(x < y),
        25 => V::Bool(x > y),
        26 => V::Bool(x <= y),
        27 => V::Bool(x >= y),
        28 => V::from(x.checked_add(y)?),
        29 => V::from(x.checked_sub(y)?),
        30 => V::from(x.checked_mul(y)?),
        31 => V::from(x.checked_div(y)?),
        32 => V::from(x.checked_rem(y)?),
        _ => return None,
    })
}

impl Arena {
    fn put(&mut self, v: V) -> i32 {
        self.items.push(v);
        (self.items.len() - 1) as i32
    }

    fn get(&self, h: i32) -> Option<&V> {
        self.items.get(h as usize)
    }

    fn apply(&mut self, op: i32, x: i32, y: i32, z: i32) -> Option<i32> {
        let value = match op {
            1 => serde_json::from_str(LITERALS.get(x as usize)?).ok()?,
            2 => return self.slots.get(x as usize).copied(),
            3 => {
                self.get(y)?;
                *self.slots.get_mut(x as usize)? = y;
                return Some(y);
            }
            4 => lookup(self.get(x)?, self.get(y)?)?.clone(),
            5 => V::from(size(self.get(x)?)?),
            6 => V::Array(vec![]),
            7 => {
                let item = self.get(y)?.clone();
                self.items.get_mut(x as usize)?.as_array_mut()?.push(item);
                return Some(x);
            }
            8 => V::Object(Default::default()),
            9 => {
                let key = self.get(y)?.clone();
                let item = self.get(z)?.clone();
                let obj = self.items.get_mut(x as usize)?;
                match key {
                    V::String(k) => { obj.as_object_mut()?.insert(k, item); }
                    V::Number(n) => *obj.get_mut(n.as_u64()? as usize)? = item,
                    _ => return None,
                }
                return Some(x);
            }
            10 => return Some(self.get(x)?.as_bool()? as i32),
            11 => V::from(x),
            12 => return size(self.get(x)?),
            13 => V::Bool(!self.get(x)?.as_bool()?),
            14 => V::from(integer(self.get(x)?)?.checked_neg()?),
            15 => V::String(self.get(x)?.as_str()?.to_lowercase()),
            16 => V::Bool(self.get(x)?.as_str()?.contains(self.get(y)?.as_str()?)),
            17 => serde_json::from_str(self.get(x)?.as_str()?).ok()?,
            18 => V::String(self.get(x)?.to_string()),
            19 => V::from(TRACK),
            20..=32 => binary(op, self.get(x)?, self.get(y)?)?,
            33 => self.get(x)?.clone(),
            34 => {
                let start = usize::try_from(integer(self.get(y)?)?).ok()?;
                let len = usize::try_from(integer(self.get(z)?)?).ok()?;
                V::String(self.get(x)?.as_str()?.chars().skip(start).take(len).collect())
            }
            35 => {
                use std::hash::{BuildHasher, Hasher};
                let id = || std::collections::hash_map::RandomState::new().build_hasher().finish();
                let (a,b) = (id(),id());
                V::String(format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
                                  a>>32, (a>>16)&0xffff, a&0xfff,
                                  ((b>>48)&0x3fff)|0x8000, b&0xffffffffffff))
            }
            36 => return Some(serde_json::from_str::<V>(self.get(x)?.as_str()?).is_ok() as i32),
            37 => return Some(0),
            38 => {
                self.focus = Some(self.get(x)?.as_str()?.to_owned());
                return Some(0);
            }
            39 => V::String(text(self.get(x)?)),
            40 => {
                self.checkpoints.push((self.items.clone(), self.slots.clone(),
                                       self.navigate.clone(), self.focus.clone(), self.writes.len()));
                return Some(0);
            }
            42 => V::String(self.get(x)?.as_str()?.trim().to_owned()),
            43 => {
                let value = self.get(x)?;
                if let Some(s) = value.as_str() {
                    V::from(s.parse::<i32>().ok()?)
                } else if let Some(n) = integer(value) {
                    V::from(n)
                } else {
                    let n = value.as_f64()?.trunc();
                    if n < i32::MIN as f64 || n > i32::MAX as f64 { return None; }
                    V::from(n as i32)
                }
            }
            44 => {
                let path = self.get(x)?.as_str()?;
                if !path.starts_with('/') || path.starts_with("//") { return None; }
                self.navigate = Some(path.to_owned());
                return Some(0);
            }
            45 => V::from(self.route_param(self.get(x)?.as_str()?)?.parse::<i32>().ok()?),
            46 => {
                let key = self.get(x)?.as_str()?;
                let value = self.writes.iter().rev().find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone()).unwrap_or_else(|| storage_get(key));
                V::String(value)
            }
            47 => {
                let key = self.get(x)?.as_str()?.to_owned();
                let value = self.get(y)?.as_str()?.to_owned();
                self.writes.push((key, value));
                return Some(0);
            }
            50 => {
                *self.more.get_mut(x as usize)? = y;
                return Some(0);
            }
            51 => return Some(0),
            _ => return None,
        };
        Some(self.put(value))
    }

    fn checked(&mut self, op: i32, x: i32, y: i32, z: i32) -> i32 {
        self.steps += 1;
        if op == 41 && self.steps <= 1_000_000 {
            if let Some((items, slots, navigate, focus, mark)) = self.checkpoints.pop() {
                if self.failed {
                    self.items = items;
                    self.slots = slots;
                    self.navigate = navigate;
                    self.focus = focus;
                    self.writes.truncate(mark);
                    self.failed = false;
                    return 1;
                }
                return 0;
            }
            self.failed = true;
            return 1;
        }
        if !self.failed && self.steps <= 1_000_000 {
            if let Some(result) = self.apply(op, x, y, z) {
                return result;
            }
        }
        self.failed = true;
        (op == 51) as i32
    }

    fn load(&mut self, model: &V, db: &V) {
        *self = Self::default();
        self.put(V::Null);
        for &(key, database) in FIELDS {
            let h = self.put(if database { &db[key] } else { &model[key] }.clone());
            self.slots.push(h);
        }
    }

    fn snapshot(&mut self) -> Option<(V,V)> {
        let mut out = [json!({}), json!({})];
        if self.failed || !self.checkpoints.is_empty() { return None; }
        for (i, &(key, database)) in FIELDS.iter().enumerate() {
            let h = self.slots[i];
            out[database as usize][key] = self.get(h)?.clone();
        }
        let [model, db] = out;
        if !valid_fields(&model, &db) { return None; }
        Some((model, db))
    }
}

fn enter(f: impl FnOnce()) -> Option<(V,V)> {
    f();
    let mut arena = heap(std::mem::take);
    let state = arena.snapshot()?;
    for (key, value) in arena.writes {
        storage_set(&key, &value);
    }
    Some(state)
}

fn arg(value: V) -> i32 {
    heap(|a| a.put(value))
}

fn slot(index: usize) -> i32 {
    heap(|a| a.slots[index])
}

fn field(index: usize) -> V {
    heap(|a| a.items[a.slots[index] as usize].clone())
}
