//! Whether this copy runs from an installed MSIX package (the Microsoft
//! Store, or a test package from `scripts/build-msix.ps1`). Windows or the
//! Store updates such copies, and their program folder is read-only, changes
//! with every version and is not meant to be started from directly.
use std::path::PathBuf;

#[cfg(windows)]
pub(crate) fn is_packaged() -> bool {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    static PACKAGED: OnceLock<bool> = OnceLock::new();
    *PACKAGED.get_or_init(|| {
        let mut length = 0;
        // SAFETY: a null buffer of length 0 only asks for the needed length.
        let result = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
        result != APPMODEL_ERROR_NO_PACKAGE
    })
}

#[cfg(not(windows))]
pub(crate) fn is_packaged() -> bool {
    false
}

/// The stable command Windows makes for a program in the package (an app
/// execution alias), which keeps working after updates.
pub(crate) fn alias(program: &str) -> Option<PathBuf> {
    if !is_packaged() {
        return None;
    }
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(local)
            .join("Microsoft")
            .join("WindowsApps")
            .join(program),
    )
}
