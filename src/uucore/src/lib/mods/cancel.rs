// This file is part of the uutils coreutils package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

//! Lets a program that calls a utility as a library stop it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The caller's flag that asks a running utility to stop, for example set by
/// its Ctrl+C handler. Without a flag, the default, it is never set.
///
/// This has nothing to do with signals or `EINTR`: the utility only reads the
/// flag. The caller handles its signals itself.
#[derive(Clone, Debug, Default)]
pub struct CancelFlag(Option<Arc<AtomicBool>>);

impl CancelFlag {
    pub fn new(flag: Arc<AtomicBool>) -> Self {
        Self(Some(flag))
    }

    pub fn is_set(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }
}

/// Two are equal when they share the flag, or when neither has one.
impl PartialEq for CancelFlag {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_ref().map(Arc::as_ptr) == other.0.as_ref().map(Arc::as_ptr)
    }
}

impl Eq for CancelFlag {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_follows_the_flag() {
        let flag = Arc::new(AtomicBool::new(false));
        let cancel = CancelFlag::new(Arc::clone(&flag));
        assert!(!cancel.is_set());
        flag.store(true, Ordering::Relaxed);
        assert!(cancel.is_set());
        assert!(!CancelFlag::default().is_set());
    }

    #[test]
    fn test_equal_only_when_sharing_the_flag() {
        let cancel = CancelFlag::new(Arc::default());
        assert_eq!(cancel, cancel.clone());
        assert_ne!(cancel, CancelFlag::new(Arc::default()));
        assert_ne!(cancel, CancelFlag::default());
        assert_eq!(CancelFlag::default(), CancelFlag::default());
    }
}
