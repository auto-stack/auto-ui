// This file is inserted by static_bindings.py as a private module. Its extern
// declarations, exact call frames and field order come from the AC receipt.
// No application code or receipt is parsed at startup.
#[cfg(not(all(windows, target_arch = "x86_64", target_env = "msvc")))]
compile_error!("ac.static/1 desktop host requires Windows x64 MSVC");

use std::cell::UnsafeCell;
type Result<T> = std::result::Result<T, String>;
type Field = unsafe extern "system" fn(i64, i64, i32, i64) -> i32;

// @static_abi@

#[derive(Clone, Copy, Debug)]
pub(super) struct Dirty(pub [u8; DIRTY_BYTES]);

impl Dirty {
    pub(super) const ALL: Self = Self([u8::MAX; DIRTY_BYTES]);

    #[inline]
    pub(super) fn contains(self, index: usize) -> bool {
        self.0[index / 8] & (1 << (index % 8)) != 0
    }

    #[inline]
    pub(super) fn intersects(self, mask: &[u8; DIRTY_BYTES]) -> bool {
        self.0.iter().zip(mask).any(|(a, b)| a & b != 0)
    }
}

// The allocation address is the runtime's context identity. The box never
// moves its contents, including when a window moves to a different worker.
// UnsafeCell permits the runtime to write the state and makes Guest !Sync.
pub(super) struct Guest {
    root: Box<[UnsafeCell<u64>]>,
    registered: bool,
    #[cfg(ac_sync_metrics)]
    pub(super) reads: std::cell::Cell<usize>,
    #[cfg(ac_sync_metrics)]
    pub(super) storage_reads: std::cell::Cell<usize>,
}

// Context switching is done by the runtime. Hold a single context across a
// handler and all dependent reads. The guard cannot cross a thread boundary.
pub(super) struct Session<'a> {
    guest: &'a Guest,
    entered: bool,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        if self.entered {
            // SAFETY: this thread owns the context and guest is still borrowed.
            let status = unsafe { context_leave(self.root()) };
            if status != 0 {
                // A failed leave retains the ABI lock. Continuing would hang
                // other threads and could free the runtime's current root.
                eprintln!("AC context leave violated its contract: {status}");
                std::process::abort();
            }
        }
    }
}

impl std::fmt::Debug for Guest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StaticGuest").finish_non_exhaustive()
    }
}

fn check(op: &str, status: i32) -> Result<()> {
    if status != 0 {
        return Err(format!("AC {op} returned status {status}"));
    }
    Ok(())
}

fn len(s: &str) -> Result<i32> {
    i32::try_from(s.len()).map_err(|_| "AC string exceeds the i32 byte limit".to_string())
}

fn text(copy: impl Fn(*mut u8, i32) -> Result<i32>) -> Result<String> {
    let probe = copy(std::ptr::null_mut(), 0)?;
    if probe == 0 {
        return Ok(String::new());
    }
    let n = probe.checked_neg().filter(|n| (1..=64 * 1024 * 1024).contains(n))
        .ok_or_else(|| format!("AC invalid text length/status {probe}"))?;
    let mut bytes = vec![0; n as usize];
    let written = copy(bytes.as_mut_ptr(), n)?;
    if written != n {
        return Err(format!("AC expected {n} bytes, got {written}"));
    }
    String::from_utf8(bytes).map_err(|e| format!("AC text is not UTF-8: {e}"))
}

impl Guest {
    pub(super) fn open() -> Result<Self> {
        // SAFETY: ac.state/1 fixes the size export's signature.
        if unsafe { state_size() } != ROOT_BYTES {
            return Err("AC static state layout does not match the receipt".into());
        }
        let mut guest = Self {
            root: (0..(ROOT_BYTES as usize).div_ceil(8)).map(|_| UnsafeCell::new(0)).collect(),
            registered: false,
            #[cfg(ac_sync_metrics)]
            reads: std::cell::Cell::new(0),
            #[cfg(ac_sync_metrics)]
            storage_reads: std::cell::Cell::new(0),
        };
        {
            let session = guest.enter()?;
            // SAFETY: init opens the zeroed, 8-byte aligned root before use.
            check("init", unsafe { state_init(session.root()) })?;
        }
        Ok(guest)
    }

    pub(super) fn enter(&mut self) -> Result<Session<'_>> {
        // SAFETY: distinct live roots have distinct addresses. The mutable
        // borrow prevents simultaneous sessions over this particular root.
        check("context_enter", unsafe { context_enter(self.root.as_ptr() as i64) })?;
        self.registered = true;
        Ok(Session { guest: self, entered: true, _thread: std::marker::PhantomData })
    }

    fn close(&mut self) -> Result<()> {
        let mut session = self.enter()?;
        // SAFETY: release accepts a live root even when state_init failed.
        let status = unsafe { state_release(session.root()) };
        // SAFETY: successful context_drop also leaves the current context.
        check("context_drop", unsafe { context_drop(session.root()) })?;
        session.entered = false;
        check("state_release", status)
    }
}

impl Session<'_> {
    fn root(&self) -> i64 {
        self.guest.root.as_ptr() as i64
    }

    #[cfg(ac_sync_metrics)]
    pub(super) fn reads(&self) -> usize {
        self.guest.reads.get()
    }

    pub(super) fn take_dirty(&mut self) -> Result<Dirty> {
        let mut bits = [0_u8; DIRTY_BYTES];
        // SAFETY: capacity is the exact receipt size. Consuming dirty bits is
        // mutually exclusive with handlers and only succeeds for a full copy.
        let n = unsafe {
            state_dirty(self.root(), bits.as_mut_ptr() as i64, DIRTY_BYTES as i32)
        };
        if n != DIRTY_BYTES as i32 {
            return Err(format!("AC expected {DIRTY_BYTES} dirty bytes, got {n}"));
        }
        Ok(Dirty(bits))
    }

    pub(super) fn read_string(&self, field: usize) -> Result<String> {
        #[cfg(ac_sync_metrics)]
        self.guest.reads.set(self.reads() + 1);
        text(|out, cap| self.copy(field, out, cap))
    }

    pub(super) fn read_int(&self, field: usize) -> Result<i32> {
        #[cfg(ac_sync_metrics)]
        self.guest.reads.set(self.reads() + 1);
        let mut value = 0i32;
        let n = self.copy(field, (&mut value as *mut i32).cast(), 4)?;
        if n != 4 {
            return Err(format!("AC field {field} returned {n} bytes, expected 4"));
        }
        Ok(value)
    }

    pub(super) fn read_bool(&self, field: usize) -> Result<bool> {
        self.read_int(field).map(|v| v != 0)
    }

    fn copy(&self, index: usize, out: *mut u8, cap: i32) -> Result<i32> {
        let mut status = 0i32;
        // SAFETY: all typed accessors supply a live buffer for cap bytes, or
        // a null pointer only for a length probe. The field never retains it.
        let n = unsafe {
            FIELDS[index](self.root(), out as i64, cap, (&mut status as *mut i32) as i64)
        };
        check("read field", status)?;
        Ok(n)
    }

    pub(super) fn version(&self) -> i64 {
        // SAFETY: a live Session selects this guest's own storage.
        unsafe { ac_rt_storage_version() }
    }

    pub(super) fn storage_get(&self, key: &str) -> Result<String> {
        #[cfg(ac_sync_metrics)]
        self.guest.storage_reads.set(self.guest.storage_reads.get() + 1);
        let key_len = len(key)?;
        // SAFETY: text supplies an output buffer valid for cap bytes.
        text(|out, cap| Ok(unsafe { ac_rt_storage_get(key.as_ptr(), key_len, out, cap) }))
    }

    pub(super) fn storage_set(&mut self, key: &str, value: &str) -> Result<()> {
        let (k,v) = (len(key)?,len(value)?);
        // SAFETY: the input slices live until the runtime copies them.
        check("storage_set", unsafe { ac_rt_storage_set(key.as_ptr(), k, value.as_ptr(), v) })
    }

    // @static_handlers@
}

impl Drop for Guest {
    fn drop(&mut self) {
        if self.registered {
            if let Err(e) = self.close() {
                // Never recycle an identity the runtime may still own, even
                // on a malformed runtime or an unrecoverable release error.
                let _ = Box::leak(std::mem::take(&mut self.root));
                eprintln!("AC static root release failed: {e}");
            }
        }
    }
}
