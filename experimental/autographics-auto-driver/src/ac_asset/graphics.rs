//! Transport between the native graphics frame and the existing provider.

use ace_av::age_gfx::{AgeGfxFault, AgeGfxHost, AgeGfxReturn};
use ace_av_core::contract::Value;
use ace_av_core::owned_text::StrArena;
use ace_core::source::age_resources::{gfx_by_symbol, AgeGfxParam, AgeGfxResult, AGE_PORT_FIELDS};
use ace_core::source::resolve::VT;
use ace_native::acmod_host::{self, GraphicsFrame, HostArg};

/// The checked guest lends strings for this synchronous call.
pub(super) unsafe fn dispatch(
    provider: &mut dyn AgeGfxHost,
    symbol: &str,
    frame: &mut GraphicsFrame,
) -> Result<(), AgeGfxFault> {
    let invalid = || AgeGfxFault::new("ac.frame", format!("invalid frame for {symbol}"));
    let spec = gfx_by_symbol(symbol).ok_or_else(invalid)?;
    if frame.argc as usize != spec.params.len() || spec.params.len() > frame.args.len() {
        return Err(invalid());
    }
    let mut args = Vec::with_capacity(spec.params.len());
    for (arg, ty) in frame.args.iter().zip(spec.params) {
        // The frame is the checked module's own stack. Strings are copied
        // before handing them to the shared provider.
        args.push(unsafe { decode(*arg, *ty) }.ok_or_else(invalid)?);
    }
    let reply = provider.dispatch(symbol, &args)?;
    match (spec.result, reply) {
        (AgeGfxResult::Scalar(ty), AgeGfxReturn::Scalar(value)) => {
            frame.results[0] = word(value, ty).ok_or_else(invalid)?;
            frame.result_count = 1;
        }
        (AgeGfxResult::Port(port), AgeGfxReturn::Record(values)) => {
            let fields = AGE_PORT_FIELDS
                .iter()
                .find_map(|(name, fields)| (*name == port).then_some(*fields))
                .ok_or_else(invalid)?;
            if values.len() != fields.len() || fields.len() > frame.results.len() {
                return Err(invalid());
            }
            for (index, (value, (_, ty))) in values.into_iter().zip(fields).enumerate() {
                let ty = match *ty {
                    "i32" => VT::I32,
                    "f32" => VT::F32,
                    "bool" => VT::Bool,
                    _ => return Err(invalid()),
                };
                frame.results[index] = word(value, ty).ok_or_else(invalid)?;
            }
            frame.result_count = fields.len() as u32;
        }
        _ => return Err(invalid()),
    }
    Ok(())
}

unsafe fn decode(arg: HostArg, ty: AgeGfxParam) -> Option<Value> {
    match (ty, arg.kind) {
        (AgeGfxParam::Scalar(VT::I32), 2) => Some(Value::I32(u32::try_from(arg.a).ok()? as i32)),
        (AgeGfxParam::Scalar(VT::Bool), 2) if arg.a <= 1 => Some(Value::Bool(arg.a != 0)),
        (AgeGfxParam::Scalar(VT::F32), acmod_host::GRAPHICS_F32) => {
            Some(Value::F32(f32::from_bits(u32::try_from(arg.a).ok()?)))
        }
        (AgeGfxParam::Scalar(VT::Str), 1)
            if arg.a != 0 && arg.b <= ace_native::config::MAX_INPUT_BYTES as u64 =>
        {
            let bytes = unsafe { std::slice::from_raw_parts(arg.a as *const u8, arg.b as usize) };
            std::str::from_utf8(bytes).ok()?;
            Some(Value::Str(StrArena::new().alloc(bytes)))
        }
        _ => None,
    }
}

fn word(value: Value, ty: VT) -> Option<u32> {
    match (value, ty) {
        (Value::I32(value), VT::I32) => Some(value as u32),
        (Value::Bool(value), VT::Bool) => Some(u32::from(value)),
        (Value::F32(value), VT::F32) => Some(value.to_bits()),
        _ => None,
    }
}
