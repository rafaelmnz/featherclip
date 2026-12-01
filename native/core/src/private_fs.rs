//! Owner-only files and folders.
//!
//! Unix: modes 0600 and 0700. Windows: the data folder lives in the user's profile
//! (`%APPDATA%`), whose access list already admits only the user, SYSTEM and administrators,
//! and new files inherit it; the mode calls are no-ops there.
use std::{fs, io, path::Path};

#[cfg(unix)]
pub use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

/// `open` fails (Unix) or opens the link itself (Windows) instead of following a symlink.
#[cfg(unix)]
pub const NO_FOLLOW: i32 = libc::O_NOFOLLOW;
#[cfg(windows)]
pub const NO_FOLLOW: i32 = 0x0020_0000; // FILE_FLAG_OPEN_REPARSE_POINT

#[cfg(windows)]
pub trait DirBuilderExt {
    fn mode(&mut self, mode: u32) -> &mut Self;
}

#[cfg(windows)]
impl DirBuilderExt for fs::DirBuilder {
    fn mode(&mut self, _mode: u32) -> &mut Self {
        self
    }
}

#[cfg(windows)]
pub trait OpenOptionsExt {
    fn mode(&mut self, mode: u32) -> &mut Self;
    fn custom_flags(&mut self, flags: i32) -> &mut Self;
}

#[cfg(windows)]
impl OpenOptionsExt for fs::OpenOptions {
    fn mode(&mut self, _mode: u32) -> &mut Self {
        self
    }

    fn custom_flags(&mut self, flags: i32) -> &mut Self {
        std::os::windows::fs::OpenOptionsExt::custom_flags(self, flags as u32)
    }
}

/// Sets the Unix mode of a path (no-op on Windows).
pub fn set_mode(path: impl AsRef<Path>, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
    }
    #[cfg(windows)]
    {
        let _ = (path, mode);
        Ok(())
    }
}

/// Sets the Unix mode of an open file (no-op on Windows).
pub fn set_file_mode(file: &fs::File, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(mode))
    }
    #[cfg(windows)]
    {
        let _ = (file, mode);
        Ok(())
    }
}
