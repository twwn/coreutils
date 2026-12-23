// This file is part of the uutils coreutils package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

//! This module provides replacement for `std::{io,fs}::copy` without specialization for Linux
//! related with reflink, but with splice syscall for better throughput.
//! This module is also used as work around for the limitations of Rust's `fs::copy` which
//! does not handle copying special files (e.g pipes, character/block devices).

#[cfg(any(target_os = "linux", target_os = "android"))]
use std::os::fd::AsFd;
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn copy_fast(
    src: &mut (impl std::io::Read + AsFd),
    dest: &mut impl AsFd,
) -> std::io::Result<()> {
    if crate::pipes::splice_unbounded_auto(src, dest)?.is_err() {
        // fall back on writing "without buffering", or order of output would be wrong
        // unrelated for cp /dev/stdin since cp does not have multiple input? <https://github.com/uutils/coreutils/issues/5186>
        // RawWriter also removes io::copy's specialization e.g. copy_file_range which might use reflink
        std::io::copy(src, &mut crate::io::RawWriter(dest))?;
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub use std::io::copy as copy_fast;

/// Like [`copy_fast`], but fails once `interrupt` is set. What was copied by
/// then stays.
#[cfg(unix)]
pub fn copy_interruptible(
    src: &mut std::fs::File,
    dest: &mut std::fs::File,
    interrupt: &crate::interrupt::Interrupt,
) -> std::io::Result<()> {
    /// How much to copy between two looks at the flag
    const STEP: u64 = 4 * 1024 * 1024;

    if !interrupt.has_flag() {
        copy_fast(src, dest)?;
        return Ok(());
    }
    loop {
        interrupt.check()?;
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let copied = crate::pipes::send_n_bytes(&*src, &*dest, STEP)?;
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let copied = std::io::copy(&mut std::io::Read::take(&mut *src, STEP), dest)?;
        if copied < STEP {
            return Ok(());
        }
    }
}

#[cfg(test)]
#[cfg(any(target_os = "linux", target_os = "android"))] // copy_fast is io::copy on other platforms. nothing to test.
mod tests {
    use super::*;
    use std::fs::File;
    use tempfile::tempdir;

    use std::fs::OpenOptions;
    use std::io::{Seek, SeekFrom};
    use std::thread;

    use std::io::{Read, Write};

    fn new_temp_file() -> File {
        let temp_dir = tempdir().unwrap();
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(temp_dir.path().join("file.txt"))
            .unwrap()
    }

    #[test]
    fn test_copy_fast() {
        let mut dest_file = new_temp_file();

        let (mut pipe_read, mut pipe_write) = std::io::pipe().unwrap();
        let data = b"Hello, world!";
        let thread = thread::spawn(move || {
            pipe_write.write_all(data).unwrap();
        });
        copy_fast(&mut pipe_read, &mut dest_file).unwrap();
        thread.join().unwrap();

        // We would have been at the end already, so seek again to the start.
        dest_file.seek(SeekFrom::Start(0)).unwrap();

        let mut buf = Vec::new();
        dest_file.read_to_end(&mut buf).unwrap();

        assert_eq!(buf, data);
    }
}

#[cfg(all(test, unix))]
mod interrupt_tests {
    use super::copy_interruptible;
    use crate::interrupt::Interrupt;
    use std::fs::{File, read, write};
    use std::io::Write;
    use std::os::fd::OwnedFd;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    #[test]
    fn test_copy_interruptible() {
        let dir = tempfile::tempdir().unwrap();
        let (source, target) = (dir.path().join("source"), dir.path().join("target"));
        // More than two steps, and not a multiple of one
        let data: Vec<u8> = (0..9_000_000_u32).map(|i| (i % 251) as u8).collect();
        write(&source, &data).unwrap();
        let copy = |interrupt| {
            let mut dest = File::create(&target).unwrap();
            copy_interruptible(&mut File::open(&source).unwrap(), &mut dest, &interrupt)
        };
        for interrupt in [Interrupt::default(), Interrupt::new(Arc::default())] {
            copy(interrupt).unwrap();
            assert!(read(&target).unwrap() == data);
        }
        assert!(copy(Interrupt::new(Arc::new(true.into()))).is_err());
        assert!(read(&target).unwrap().is_empty());
    }

    #[test]
    fn test_copy_interruptible_stops_midway() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        let (reader, mut writer) = std::io::pipe().unwrap();
        let flag = Arc::new(AtomicBool::new(false));
        let interrupt = Interrupt::new(Arc::clone(&flag));
        let writing = thread::spawn(move || {
            let step = vec![1; 4 * 1024 * 1024];
            writer.write_all(&step).unwrap();
            flag.store(true, Ordering::Relaxed);
            // The copy may have looked at the flag just before it was set, and
            // then takes one more step.
            let _ = writer.write_all(&step);
        });
        let mut source = File::from(OwnedFd::from(reader));
        let mut dest = File::create(&target).unwrap();
        assert!(copy_interruptible(&mut source, &mut dest, &interrupt).is_err());
        drop(source);
        writing.join().unwrap();
        assert!(!read(&target).unwrap().is_empty());
    }
}
