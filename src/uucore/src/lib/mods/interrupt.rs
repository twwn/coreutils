// This file is part of the uutils coreutils package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

//! Lets a program that calls a utility as a library stop it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The caller's flag that asks a running utility to stop, for example set by
/// its Ctrl+C handler. Without a flag, the default, it is never set.
#[derive(Clone, Debug, Default)]
pub struct Interrupt(Option<Arc<AtomicBool>>);

impl Interrupt {
    pub fn new(flag: Arc<AtomicBool>) -> Self {
        Self(Some(flag))
    }

    /// Whether there is a flag at all, so that a program can use faster code.
    pub fn has_flag(&self) -> bool {
        self.0.is_some()
    }

    pub fn is_set(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    /// Returns an error once the flag is set, for code that returns
    /// [`std::io::Result`]. Not for use inside a reader or writer, as std tries
    /// those again after [`std::io::ErrorKind::Interrupted`].
    pub fn check(&self) -> std::io::Result<()> {
        if self.is_set() {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        Ok(())
    }

    /// Whether `error` comes from [`Self::check`], and not from the system.
    pub fn caused(error: &std::io::Error) -> bool {
        error.kind() == std::io::ErrorKind::Interrupted && error.raw_os_error().is_none()
    }
}

/// Two are equal when they share the flag, or when neither has one.
impl PartialEq for Interrupt {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_ref().map(Arc::as_ptr) == other.0.as_ref().map(Arc::as_ptr)
    }
}

impl Eq for Interrupt {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_follows_the_flag() {
        let flag = Arc::new(AtomicBool::new(false));
        let interrupt = Interrupt::new(Arc::clone(&flag));
        assert!(!interrupt.is_set());
        flag.store(true, Ordering::Relaxed);
        assert!(interrupt.is_set());
        assert!(!Interrupt::default().is_set());
    }

    #[test]
    fn test_equal_only_when_sharing_the_flag() {
        let interrupt = Interrupt::new(Arc::default());
        assert_eq!(interrupt, interrupt.clone());
        assert_ne!(interrupt, Interrupt::new(Arc::default()));
        assert_ne!(interrupt, Interrupt::default());
        assert_eq!(Interrupt::default(), Interrupt::default());
    }
}
