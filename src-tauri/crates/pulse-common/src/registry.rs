use std::ops::Deref;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Registry::{RegCloseKey, HKEY};

/// RAII guard for a Win32 registry key handle (`HKEY`).
///
/// Automatically invokes `RegCloseKey` on drop when the handle is valid.
/// The inner `HKEY` is public so existing `SafeHKey(hkey)` guard patterns
/// across workspace crates work as a direct drop-in replacement.
#[derive(Debug)]
pub struct SafeHKey(pub HKEY);

impl SafeHKey {
    /// Wraps a raw `HKEY` in an RAII guard.
    #[inline]
    pub const fn new(hkey: HKEY) -> Self {
        Self(hkey)
    }

    /// Returns the underlying raw `HKEY`.
    #[inline]
    pub const fn raw(&self) -> HKEY {
        self.0
    }

    /// Returns `true` if the wrapped handle is null or `INVALID_HANDLE_VALUE`.
    #[inline]
    pub fn is_invalid(&self) -> bool {
        self.0.is_invalid()
    }

    /// Consumes the guard and returns the raw `HKEY` without closing it.
    #[inline]
    pub fn into_raw(mut self) -> HKEY {
        let raw = self.0;
        self.0 = HKEY::default();
        raw
    }
}

impl From<HKEY> for SafeHKey {
    #[inline]
    fn from(hkey: HKEY) -> Self {
        Self(hkey)
    }
}

impl Deref for SafeHKey {
    type Target = HKEY;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Drop for SafeHKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// RAII guard for a Win32 kernel object handle (`HANDLE`).
///
/// Automatically invokes `CloseHandle` on drop when the handle is valid.
/// The inner `HANDLE` is public so existing `SafeHandle(handle)` guard patterns
/// across workspace crates work as a direct drop-in replacement.
#[derive(Debug)]
pub struct SafeHandle(pub HANDLE);

impl SafeHandle {
    /// Wraps a raw `HANDLE` in an RAII guard.
    #[inline]
    pub const fn new(handle: HANDLE) -> Self {
        Self(handle)
    }

    /// Returns the underlying raw `HANDLE`.
    #[inline]
    pub const fn raw(&self) -> HANDLE {
        self.0
    }

    /// Returns `true` if the wrapped handle is null or `INVALID_HANDLE_VALUE`.
    #[inline]
    pub fn is_invalid(&self) -> bool {
        self.0.is_invalid()
    }

    /// Consumes the guard and returns the raw `HANDLE` without closing it.
    #[inline]
    pub fn into_raw(mut self) -> HANDLE {
        let raw = self.0;
        self.0 = HANDLE::default();
        raw
    }
}

impl From<HANDLE> for SafeHandle {
    #[inline]
    fn from(handle: HANDLE) -> Self {
        Self(handle)
    }
}

impl Deref for SafeHandle {
    type Target = HANDLE;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Drop for SafeHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SafeHKey, SafeHandle};
    use windows::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Registry::HKEY;

    #[test]
    fn default_and_invalid_handles_drop_safely() {
        let default_hkey = SafeHKey(HKEY::default());
        assert!(default_hkey.is_invalid());
        drop(default_hkey);

        let default_handle = SafeHandle(HANDLE::default());
        assert!(default_handle.is_invalid());
        drop(default_handle);

        let invalid_handle = SafeHandle::new(INVALID_HANDLE_VALUE);
        assert!(invalid_handle.is_invalid());
        drop(invalid_handle);
    }

    #[test]
    fn into_raw_transfers_ownership_without_closing() {
        let hkey = SafeHKey::from(HKEY::default());
        let raw_hkey = hkey.into_raw();
        assert!(raw_hkey.is_invalid());

        let handle = SafeHandle::from(INVALID_HANDLE_VALUE);
        let raw_handle = handle.into_raw();
        assert_eq!(raw_handle, INVALID_HANDLE_VALUE);
    }
}
