//! Admission to presentation for the single-output Linux desktop.
//! iced's create/configure methods cannot return a Result. A terminal error
//! therefore also has to reach the host, which owns shutdown and child reaping.
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

thread_local! {
    // The device-lost callback may run on another thread. A late callback
    // must only affect its own session, never a newly opened desktop.
    static FAILED: RefCell<Arc<AtomicBool>> = RefCell::default();
}

pub(crate) fn failure_flag() -> Arc<AtomicBool> {
    FAILED.with_borrow(Arc::clone)
}

pub(crate) fn failed() -> bool {
    FAILED.with_borrow(|flag| flag.load(Ordering::Acquire))
}

pub(crate) fn end_session() {
    FAILED.with_borrow_mut(|flag| *flag = Arc::default());
}

pub(crate) enum Failure {
    InvalidSurface(String),
    Fatal(String),
}

/// Only Ready may reach get_current_texture. Waiting retains a zero-size
/// window's surface for its first nonzero resize. Failed holds no GPU handles.
pub enum Output<S> {
    Waiting(S),
    Ready(S),
    Failed,
}

impl<S> Output<S> {
    pub(crate) fn create(
        size: (u32, u32),
        mut open: impl FnMut() -> Result<S, String>,
        mut configure: impl FnMut(&S) -> Result<(), Failure>,
    ) -> Self {
        if failed() {
            return Self::Failed;
        }

        let mut attempt = || Self::prepare(open().map_err(Failure::Fatal)?, size, &mut configure);
        let result = match attempt() {
            Err(Failure::InvalidSurface(error)) if !failed() => {
                // prepare has already dropped the unusable surface.
                eprintln!("[desktop-rq] output {size:?} failed, recreating once: {error}");
                attempt()
            }
            result => result,
        };
        Self::finish(size, result)
    }

    pub(crate) fn resize(
        &mut self,
        size: (u32, u32),
        configure: impl FnOnce(&S) -> Result<(), Failure>,
    ) {
        let (Self::Waiting(raw) | Self::Ready(raw)) = std::mem::replace(self, Self::Failed) else {
            return;
        };
        if !failed() {
            *self = Self::finish(size, Self::prepare(raw, size, configure));
        }
    }

    fn prepare(
        raw: S,
        size: (u32, u32),
        configure: impl FnOnce(&S) -> Result<(), Failure>,
    ) -> Result<Self, Failure> {
        if size.0 == 0 || size.1 == 0 {
            return Ok(Self::Waiting(raw));
        }
        configure(&raw)?;
        Ok(Self::Ready(raw))
    }

    fn finish(size: (u32, u32), result: Result<Self, Failure>) -> Self {
        match result {
            Ok(output) => output,
            Err(Failure::InvalidSurface(error) | Failure::Fatal(error)) => {
                eprintln!("[desktop-rq] output {size:?} unavailable, closing desktop: {error}");
                FAILED.with_borrow(|flag| flag.store(true, Ordering::Release));
                Self::Failed
            }
        }
    }

    pub(crate) fn ready(&mut self) -> Option<&mut S> {
        match self {
            Self::Ready(raw) if !failed() => Some(raw),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn invalid_surface_released_before_single_retry_and_only_replacement_presents() {
        struct Surface<'a>(usize, &'a Cell<usize>);
        impl Drop for Surface<'_> {
            fn drop(&mut self) {
                self.1.set(self.0);
            }
        }

        let dropped = Cell::new(0);
        let mut attempts = 0;
        let mut output = Output::create(
            (1600, 1000),
            || {
                assert_eq!(dropped.get(), attempts);
                attempts += 1;
                Ok(Surface(attempts, &dropped))
            },
            |s| match s.0 {
                1 => Err(Failure::InvalidSurface("Invalid surface".into())),
                2 => Ok(()),
                _ => panic!("unexpected retry"),
            },
        );
        assert_eq!(attempts, 2);
        assert_eq!(output.ready().unwrap().0, 2);
        assert!(!failed());
        drop(output);
        assert_eq!(dropped.get(), 2);
    }

    #[test]
    fn persistent_failure_rejects_frames_and_redraws_until_session_end() {
        let mut attempts = 0;
        let mut output = Output::create(
            (1600, 1000),
            || Ok(()),
            |_| {
                attempts += 1;
                Err(Failure::InvalidSurface("Invalid surface".into()))
            },
        );
        assert_eq!(attempts, 2);
        assert!(failed());
        assert!(output.ready().is_none());
        output.resize((1280, 800), |_| panic!("reconfigured a failed output"));
        assert!(output.ready().is_none());
        let mut redraw = Output::<()>::create((1280, 800), || panic!(), |_| panic!());
        assert!(redraw.ready().is_none());

        let previous = failure_flag();
        end_session();
        previous.store(true, Ordering::Release);
        assert!(!failed());
        let mut reopened = Output::create((1600, 1000), || Ok(1), |_| Ok(()));
        assert_eq!(reopened.ready(), Some(&mut 1));
    }

    #[test]
    fn resize_requires_new_configuration_and_zero_extent_waits() {
        let mut output = Output::create((0, 1000), || Ok(()), |_| panic!());
        assert!(output.ready().is_none());
        output.resize((1600, 1000), |_| Ok(()));
        assert!(output.ready().is_some());
        output.resize((1280, 0), |_| panic!());
        assert!(output.ready().is_none());
        output.resize((1280, 800), |_| Ok(()));
        assert!(output.ready().is_some());
        assert!(!failed());
        output.resize((8200, 200), |_| Err(Failure::Fatal("TooLarge".into())));
        assert!(failed());
        assert!(output.ready().is_none());
        end_session();
    }

    #[test]
    fn creation_and_non_surface_failures_are_terminal_without_retry() {
        let mut missing = Output::<()>::create(
            (1280, 800),
            || Err("no surface".into()),
            |_| panic!(),
        );
        assert!(missing.ready().is_none());
        assert!(failed());
        end_session();

        let mut opens = 0;
        let mut rejected = Output::create(
            (8200, 200),
            || {
                opens += 1;
                Ok(())
            },
            |_| Err(Failure::Fatal("TooLarge".into())),
        );
        assert_eq!(opens, 1);
        assert!(failed());
        assert!(rejected.ready().is_none());
        end_session();
    }
}
