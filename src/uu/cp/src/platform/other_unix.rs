// This file is part of the uutils coreutils package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

// spell-checker:ignore reflink

use std::path::Path;

use uucore::buf_copy;
use uucore::display::Quotable;
use uucore::safe_copy::{create_dest_restrictive, open_source};
use uucore::translate;

use crate::{
    CopyDebug, CopyResult, CpError, Interrupt, OffloadReflinkDebug, ReflinkMode, SparseDebug,
    SparseMode, is_stream,
};

/// Copies `source` to `dest` for systems without copy-on-write
#[allow(clippy::too_many_arguments)]
pub(crate) fn copy_on_write(
    source: &Path,
    dest: &Path,
    reflink_mode: ReflinkMode,
    sparse_mode: SparseMode,
    context: &str,
    source_is_stream: bool,
    nofollow: bool,
    interrupt: &Interrupt,
) -> CopyResult<CopyDebug> {
    if reflink_mode != ReflinkMode::Never {
        return Err(translate!("cp-error-reflink-not-supported")
            .to_string()
            .into());
    }
    if sparse_mode != SparseMode::Auto {
        return Err(translate!("cp-error-sparse-not-supported")
            .to_string()
            .into());
    }
    let copy_debug = CopyDebug {
        offload: OffloadReflinkDebug::Unsupported,
        reflink: OffloadReflinkDebug::Unsupported,
        sparse_detection: SparseDebug::Unsupported,
    };

    if source_is_stream {
        let mut src_file = open_source(source, nofollow)
            .map_err(|e| CpError::SourceOpenError(e, context.to_owned()))?;
        let mut dst_file = create_dest_restrictive(dest, false).map_err(|e| {
            CpError::IoErrContext(
                e,
                translate!("cp-error-cannot-create-regular-file", "path" => dest.quote()),
            )
        })?;

        let dest_is_stream = is_stream(&dst_file.metadata()?);
        if !dest_is_stream {
            // `copy_stream` doesn't clear the dest file, if dest is not a stream, we should clear it manually.
            dst_file.set_len(0)?;
        }

        buf_copy::copy_interruptible(&mut src_file, &mut dst_file, interrupt)
            .map_err(|e| {
                if Interrupt::caused(&e) {
                    return e;
                }
                std::io::ErrorKind::Other.into()
            })
            .map_err(|e| CpError::IoErrContext(e, context.to_owned()))?;

        return Ok(copy_debug);
    }

    // Replacement for fs::copy: restrictive 0o600 dest mode (#10011) and
    // O_NOFOLLOW on the *source* under -P (#10017). The destination open
    // intentionally does not use O_NOFOLLOW so that an existing symlink at
    // dest is followed, matching GNU cp.
    let mut src_file = open_source(source, nofollow)
        .map_err(|e| CpError::SourceOpenError(e, context.to_owned()))?;
    let mut dst_file = create_dest_restrictive(dest, false).map_err(|e| {
        CpError::IoErrContext(
            e,
            translate!("cp-error-cannot-create-regular-file", "path" => dest.quote()),
        )
    })?;
    buf_copy::copy_interruptible(&mut src_file, &mut dst_file, interrupt)
        .map_err(|e| CpError::IoErrContext(e, context.to_owned()))?;

    Ok(copy_debug)
}
