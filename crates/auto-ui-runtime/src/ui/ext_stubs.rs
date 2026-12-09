//! Plan 442 A3: retained ext-stubs env toggle for ACE source prep.

pub(crate) fn ext_stubs_enabled() -> bool {
    std::env::var("AUTO_VM_EXT_STUBS").map_or(true, |v| v != "0")
}
