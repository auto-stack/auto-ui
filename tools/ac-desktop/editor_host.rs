// Windows AC editor host service dispatcher. Include this module beside
// __native_editor_ops. The application owns admission of service IDs, the
// active editor registry and the UI thread. No calls suspend.
use super::__native_editor_ops as ops;
use auto_ui_runtime::ui::{autodown_editor::core as read, code_editor as ce};
use std::cell::RefCell;

const UNSUPPORTED: i32 = -1102;
const FAILURE: i32 = -1107;
const FRAME: i32 = -1108;
const BUDGET: i32 = -1109;

#[derive(Default, Copy, Clone)]
#[repr(C)]
pub struct Arg {
    pub kind: u32,
    pub a: u64,
    pub b: u64,
}

#[derive(Default)]
#[repr(C)]
pub struct Frame {
    pub argc: u32,
    pub status: i32,
    pub args: [Arg; 4],
    pub out: Arg,
}

#[derive(Default)]
#[repr(C)]
pub struct EditorFrame {
    pub base: Frame,
    pub extra: [Arg; 7],
}
const _: () = {
    assert!(std::mem::size_of::<Arg>() == 24);
    assert!(std::mem::size_of::<Frame>() == 128);
    assert!(std::mem::offset_of!(Frame, out) == 104);
    assert!(std::mem::offset_of!(EditorFrame, extra) == 128);
    assert!(std::mem::size_of::<EditorFrame>() == 296);
};

thread_local! {
    static REPLY: RefCell<String> = const { RefCell::new(String::new()) };
}

// Every input is read before replacing REPLY. AC copies returned bytes
// synchronously before another service call can reuse this thread's buffer.
fn text_reply(s: String) -> Result<Arg, i32> {
    if s.len() > i32::MAX as usize {
        return Err(BUDGET);
    }
    Ok(REPLY.with(|slot| {
        let mut reply = slot.borrow_mut();
        *reply = s;
        Arg {
            kind: 1,
            a: reply.as_ptr() as u64,
            b: reply.len() as u64,
        }
    }))
}

fn number(n: usize) -> Result<Arg, i32> {
    Ok(Arg {
        kind: 2,
        a: i32::try_from(n).map_err(|_| BUDGET)? as u64,
        b: 0,
    })
}

fn boolean(v: bool) -> Result<Arg, i32> {
    Ok(Arg {
        kind: 4,
        a: v as u64,
        b: 0,
    })
}

unsafe fn string(x: &Arg) -> Result<&str, i32> {
    if x.kind != 1 || x.b > i32::MAX as u64 || (x.b != 0 && x.a == 0) {
        return Err(FRAME);
    }
    if x.b == 0 {
        return Ok("");
    }
    let bytes = unsafe { std::slice::from_raw_parts(x.a as *const u8, x.b as usize) };
    std::str::from_utf8(bytes).map_err(|_| FRAME)
}

fn integer(x: &Arg) -> Result<i64, i32> {
    if x.kind != 2 || x.a > u32::MAX as u64 || x.b != 0 {
        return Err(FRAME);
    }
    Ok(x.a as u32 as i32 as i64)
}

fn flag(x: &Arg) -> Result<bool, i32> {
    if x.kind != 4 || x.a > 1 || x.b != 0 {
        return Err(FRAME);
    }
    Ok(x.a == 1)
}

fn coordinate(x: &Arg) -> Result<f32, i32> {
    let value = f32::from_bits(x.a as u32);
    if x.kind != 6 || x.a > u32::MAX as u64 || x.b != 0 || !value.is_finite() {
        return Err(FRAME);
    }
    Ok(value)
}

unsafe fn dispatch(id: u32, ptr: *const Frame) -> Result<Arg, i32> {
    let arity = match id {
        // @desktop_arities@
        52 | 53 | 61 => 0,
        9..=11 | 13..=19 | 21 | 49 | 51 | 54 | 63..=65 => 1,
        12 | 20 | 57 => 2,
        50 | 55 | 58 => 3,
        56 | 59 | 62 => 4,
        60 => 11,
        _ => return Err(UNSUPPORTED),
    };
    let frame = unsafe { &*ptr };
    if frame.argc != arity {
        return Err(FRAME);
    }
    let a = &frame.args;
    let s = |i: usize| unsafe { string(&a[i]) };
    let n = |i: usize| integer(&a[i]);
    match id {
        // @desktop_calls@
        9..=10 | 13 => {
            let (line, col, len) = ce::code_editor_cursor(s(0)?).unwrap_or_default();
            number(match id {
                9 => line,
                10 => col,
                _ => len,
            })
        }
        11 => text_reply(ce::code_editor_text(s(0)?).unwrap_or_default()),
        12 => boolean(ce::code_editor_set_text(s(0)?, s(1)?)),
        14 => boolean(ce::code_editor_undo(s(0)?)),
        15 => boolean(ce::code_editor_redo(s(0)?)),
        16 => boolean(ce::code_editor_select_all(s(0)?)),
        17..=19 => boolean(ce::code_editor_clipboard_op(
            s(0)?,
            match id {
                17 => ce::ClipboardOp::Cut,
                18 => ce::ClipboardOp::Copy,
                _ => ce::ClipboardOp::Paste,
            },
        )),
        20 => {
            let line = n(1)?.max(1) as usize - 1;
            boolean(ce::code_editor_with(s(0)?, |e| e.fold_toggle(line)).unwrap_or(false))
        }
        21 => number(ce::code_editor_with(s(0)?, |e| e.fold_hidden_count()).unwrap_or_default()),
        49 => text_reply(ops::view_snapshot(s(0)?)),
        50 => text_reply(ops::view_restore(s(0)?, s(1)?, n(2)?)),
        51 => boolean(ops::focus(s(0)?)),
        52 => boolean(read::read_mode_copy()),
        53 => boolean(read::read_mode_select_all()),
        54 => text_reply(ops::get_selection(s(0)?)),
        55 => boolean(ops::set_find_highlights(s(0)?, s(1)?, n(2)?)),
        56 => boolean(ops::replace_range(s(0)?, n(1)?, n(2)?, s(3)?)),
        57 => boolean(ops::replace_batch(s(0)?, s(1)?)),
        58 => text_reply(ops::extract_outline(s(0)?, s(1)?, n(2)?)),
        59 => text_reply(ops::resolve_anchor(s(0)?, s(1)?, n(2)?, s(3)?)),
        60 => {
            let extra = unsafe { &(*ptr.cast::<EditorFrame>()).extra };
            boolean(ops::schedule_anchor_reveal(
                n(0)?,
                s(1)?,
                s(2)?,
                n(3)?,
                unsafe { string(&extra[0])? },
                unsafe { string(&extra[1])? },
                integer(&extra[2])?,
                integer(&extra[3])?,
                integer(&extra[4])?,
                integer(&extra[5])?,
                unsafe { string(&extra[6])? },
            ))
        }
        61 => boolean(ops::cancel_anchor_reveal()),
        62 => boolean(ops::reveal_range(s(0)?, n(1)?, n(2)?, flag(&a[3])?)),
        63 => text_reply(ops::parse_json(s(0)?).to_string()),
        64 => text_reply(auto_ui_runtime::ui::dialog::open(s(0)?)),
        65 => text_reply(auto_ui_runtime::ui::dialog::save(s(0)?)),
        _ => Err(UNSUPPORTED),
    }
}

/// # Safety
/// The caller supplies a live writable AC frame (EditorFrame for service
/// 60, 75 or 88), with valid readable text slices, for a registered UI thread. The
/// reply pointer is borrowed until this thread's next host call.
pub unsafe extern "system" fn call(_: i64, id: u32, _: u32, ptr: *mut Frame) -> i32 {
    if ptr.is_null() {
        return FRAME;
    }
    let result = std::panic::catch_unwind(|| unsafe { dispatch(id, ptr) }).unwrap_or(Err(FAILURE));
    let frame = unsafe { &mut *ptr };
    frame.status = result.err().unwrap_or(0);
    frame.out = result.unwrap_or_default();
    frame.status
}
