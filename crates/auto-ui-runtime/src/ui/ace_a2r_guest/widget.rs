use std::ffi::c_void;

use ace_a2x_rust::widget_abi::{self, Arg, TextSink};
use ace_av_core::contract::{StrHandle, Value};
use ace_core::source::{resolve::VT, widget_host_ops};

fn text(bytes: &[u8]) -> Result<&str, i32> {
    std::str::from_utf8(bytes).map_err(|_| -1108)
}

unsafe fn input<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8], i32> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() || len > isize::MAX as usize {
        return Err(-1108);
    }
    // The generated caller keeps the input alive for this import.
    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

unsafe fn decode(arg: &Arg, param: VT) -> Result<Value, i32> {
    match (param, arg.kind) {
        (VT::Str, widget_abi::TEXT) => {
            let bytes = unsafe { input(arg.word as *const u8, arg.len) }?;
            text(bytes)?;
            Ok(Value::Str(StrHandle::detached(
                bytes.to_vec().into_boxed_slice(),
            )))
        }
        (VT::I32, widget_abi::INT) => Ok(Value::I32(arg.word as i32)),
        (VT::Bool, widget_abi::BOOL) if arg.word <= 1 => Ok(Value::Bool(arg.word != 0)),
        (VT::F32, widget_abi::FLOAT) => Ok(Value::F32(f32::from_bits(arg.word as u32))),
        _ => Err(-1108),
    }
}

/// The compiled import and the host share the AV catalog and dispatcher.
pub(super) unsafe extern "C" fn call(
    symbol: *const u8,
    symbol_len: usize,
    args: *const Arg,
    argc: usize,
    result: *mut i64,
    output: TextSink,
    output_context: *mut c_void,
) -> i32 {
    let outcome: Result<(), i32> = std::panic::catch_unwind(|| {
        let symbol = text(unsafe { input(symbol, symbol_len) }?)?;
        let op = widget_host_ops::by_symbol(symbol).ok_or(-1102)?;
        if argc != op.params.len() || result.is_null() || (argc != 0 && args.is_null()) {
            return Err(-1108);
        }
        let args = if argc == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(args, argc) }
        };
        let args = args
            .iter()
            .zip(op.params)
            .map(|(arg, ty)| unsafe { decode(arg, *ty) })
            .collect::<Result<Vec<_>, _>>()?;
        let provider = super::super::ace_widget_host::UiWidgetHostProvider::shared();
        let value = ace_av_core::widget_host::dispatch(symbol, &args, Some(&provider)).map_err(
            |error| {
                log::debug!("a2r.widget {symbol}: {error:?}");
                -1107
            },
        )?;
        let word = match (op.result, value) {
            (VT::Unit, Value::I32(0)) => 0,
            (VT::I32, Value::I32(value)) => i64::from(value),
            (VT::I64, Value::I64(value)) => value,
            (VT::Bool, Value::Bool(value)) => i64::from(value),
            (VT::StrOwned, Value::Str(text)) => {
                let bytes = text.bytes();
                unsafe { output(output_context, bytes.as_ptr(), bytes.len()) };
                0
            }
            _ => return Err(-1108),
        };
        unsafe { result.write(word) };
        Ok(())
    })
    .unwrap_or(Err(-1107));
    outcome.err().unwrap_or(0)
}
