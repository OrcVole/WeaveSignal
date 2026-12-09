// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Free space on the disk that holds a directory, for the control plane's uploads (1.5): an
//! upload, and what the worker makes of it, may not leave less than a reserve free.

use std::path::Path;

/// The bytes an unprivileged process may still write on the file system holding `dir`, and
/// the file system's size.
pub fn space(dir: &Path) -> std::io::Result<(u64, u64)> {
    let s = rustix::fs::statvfs(dir).map_err(std::io::Error::from)?;
    let unit = s.f_frsize.max(1);
    Ok((
        s.f_bavail.saturating_mul(unit),
        s.f_blocks.saturating_mul(unit),
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_temporary_directory_has_a_size_and_some_room() {
        let (free, total) = super::space(&std::env::temp_dir()).unwrap();
        assert!(total > 0 && free <= total, "{free} {total}");
    }
}
