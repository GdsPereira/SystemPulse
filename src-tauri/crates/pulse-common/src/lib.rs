use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Creates a `std::process::Command` with `CREATE_NO_WINDOW` so helper tools
/// (`pnputil`, `powercfg`, `powershell`, `netsh`, `sfc`, `dism`, `winget`)
/// never flash a console window over the UI or active games.
pub fn hidden_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Async tokio version of `hidden_command`.
pub fn hidden_tokio_command(program: &str) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Decodes Windows CLI output bytes (handles UTF-16 LE with/without BOM and UTF-8/CP850 lossy).
pub fn decode_windows_output(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s).trim_matches('\0').to_string();
    }
    // Heuristic for UTF-16 LE without BOM (common in pnputil / dism piped output)
    if bytes.len() >= 4 && bytes.len() % 2 == 0 {
        let null_odd = bytes.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
        if null_odd * 3 >= bytes.len() / 2 {
            let u16s: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            return String::from_utf16_lossy(&u16s).trim_matches('\0').to_string();
        }
    }
    String::from_utf8_lossy(bytes).to_string()
}

pub fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Expands `%ENV_VAR%` segments in a Windows path string using current process environment.
pub fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after_start = &rest[start + 1..];
        if let Some(end) = after_start.find('%') {
            let var_name = &after_start[..end];
            if !var_name.is_empty() {
                if let Ok(val) = std::env::var(var_name) {
                    out.push_str(&val);
                } else {
                    out.push('%');
                    out.push_str(var_name);
                    out.push('%');
                }
            }
            rest = &after_start[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

/// Base app data folder for SystemPulse (`%APPDATA%\SystemPulse`).
pub fn default_app_data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("SystemPulse")
}

struct SafeHandle(HANDLE);
impl Drop for SafeHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct SafeHKey(HKEY);
impl Drop for SafeHKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let _guard = SafeHandle(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        ok && elevation.TokenIsElevated != 0
    }
}

pub fn relaunch_as_admin(active_page: Option<&str>) -> Result<(), String> {
    let exe_path =
        std::env::current_exe().map_err(|e| format!("Falha ao localizar executável: {e}"))?;
    let exe_wide = to_wide_null(&exe_path.to_string_lossy());
    let args_owned = active_page
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| format!("--page={p}"));
    let args_wide = args_owned.as_deref().map(to_wide_null);

    unsafe {
        let params_ptr = args_wide
            .as_ref()
            .map(|w| PCWSTR(w.as_ptr()))
            .unwrap_or(PCWSTR::null());
        let res = ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(exe_wide.as_ptr()),
            params_ptr,
            None,
            SW_SHOWNORMAL,
        );
        if (res.0 as isize) <= 32 {
            return Err(format!(
                "Elevação UAC cancelada ou recusada (código {}).",
                res.0 as isize
            ));
        }
    }
    Ok(())
}

pub fn is_run_at_startup_enabled() -> bool {
    let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let value_name = w!("SystemPulse");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let _guard = SafeHKey(hkey);
        let mut data_len = 0u32;
        RegQueryValueExW(hkey, value_name, None, None, None, Some(&mut data_len)).is_ok()
    }
}

pub fn set_run_at_startup(enable: bool) -> Result<(), String> {
    let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let value_name = w!("SystemPulse");
    unsafe {
        let mut hkey = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_WRITE, &mut hkey)
            .ok()
            .map_err(|e| format!("Falha ao abrir registro Run: {e}"))?;
        let _guard = SafeHKey(hkey);
        if enable {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Falha ao obter caminho do executável: {e}"))?;
            let cmd = format!("\"{}\" --minimized", exe.to_string_lossy());
            let wide = to_wide_null(&cmd);
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            RegSetValueExW(hkey, value_name, 0, REG_SZ, Some(bytes))
                .ok()
                .map_err(|e| format!("Falha ao gravar inicialização automática: {e}"))?;
        } else {
            let _ = RegDeleteValueW(hkey, value_name);
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanProgressEvent {
    pub module: String,
    pub step: String,
    pub pct: u8,
}

#[cfg(test)]
mod tests {
    use super::{decode_windows_output, expand_env_vars};

    #[test]
    fn expands_windows_env_vars() {
        std::env::set_var("SYSTEMPULSE_TEST_VAR", "C:\\TestDir");
        assert_eq!(
            expand_env_vars("%SYSTEMPULSE_TEST_VAR%\\app.exe"),
            "C:\\TestDir\\app.exe"
        );
        assert_eq!(expand_env_vars("plain\\path.exe"), "plain\\path.exe");
    }

    #[test]
    fn decodes_utf16_le_with_bom() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "Olá Driver".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_windows_output(&bytes), "Olá Driver");
    }
}
