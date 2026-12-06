use pulse_common::{is_elevated, to_wide_null};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_NO_MORE_ITEMS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_BINARY,
    REG_OPTION_NON_VOLATILE,
};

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StartupScope {
    HkcuRun,
    HklmRun,
    HklmRunWow64,
    UserStartupFolder,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BootImpact {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub command: String,
    pub scope: StartupScope,
    pub enabled: bool,
    pub impact: BootImpact,
    pub requires_admin: bool,
    pub is_microsoft: bool,
}

/// Decodes Windows `StartupApproved` binary byte[0]:
/// Even values (`0x02`, `0x04`, `0x06`) = Enabled; Odd values (`0x03`, `0x07`, `0x01`) = Disabled.
pub fn decode_startup_approved_bytes(bytes: &[u8]) -> bool {
    match bytes.first().copied() {
        Some(b) => b % 2 == 0,
        None => true,
    }
}

/// Encodes an official 12-byte `StartupApproved` REG_BINARY payload.
pub fn encode_startup_approved_bytes(enabled: bool) -> [u8; 12] {
    let mut buf = [0u8; 12];
    buf[0] = if enabled { 0x02 } else { 0x03 };
    if !enabled {
        // Non-zero FILETIME timestamp placeholder matching Task Manager convention
        buf[4] = 0x01;
        buf[8] = 0xD9;
        buf[9] = 0x01;
    }
    buf
}

fn read_startup_approved_map(root: HKEY, approved_subkey: &str) -> HashMap<String, bool> {
    let mut map = HashMap::new();
    let wsub = to_wide_null(approved_subkey);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, PCWSTR(wsub.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return map;
        }
        let _guard = SafeHKey(hkey);
        let mut idx = 0u32;
        loop {
            let mut name_buf = [0u16; 512];
            let mut name_len = name_buf.len() as u32;
            let mut val_type = 0u32;
            let mut data_buf = [0u8; 64];
            let mut data_len = data_buf.len() as u32;
            let st = RegEnumValueW(
                hkey,
                idx,
                PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            );
            if st == ERROR_NO_MORE_ITEMS {
                break;
            }
            if st.is_ok() && val_type == REG_BINARY.0 {
                let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let enabled = decode_startup_approved_bytes(&data_buf[..data_len as usize]);
                map.insert(name.to_ascii_lowercase(), enabled);
            }
            idx += 1;
        }
    }
    map
}

fn enum_run_values(root: HKEY, subkey: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let wsub = to_wide_null(subkey);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, PCWSTR(wsub.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return out;
        }
        let _guard = SafeHKey(hkey);
        let mut idx = 0u32;
        loop {
            let mut name_buf = [0u16; 512];
            let mut name_len = name_buf.len() as u32;
            let mut val_type = 0u32;
            let mut data_buf = [0u8; 2048];
            let mut data_len = data_buf.len() as u32;
            let st = RegEnumValueW(
                hkey,
                idx,
                PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            );
            if st == ERROR_NO_MORE_ITEMS {
                break;
            }
            if st.is_ok() && (val_type == 1 || val_type == 2) {
                let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let u16s: Vec<u16> = data_buf[..(data_len as usize).min(data_buf.len())]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let end = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
                let cmd = String::from_utf16_lossy(&u16s[..end]);
                out.push((name, cmd));
            }
            idx += 1;
        }
    }
    out
}

fn estimate_impact(name: &str, cmd: &str) -> (BootImpact, bool) {
    let lower = format!("{name} {cmd}").to_ascii_lowercase();
    let is_ms = lower.contains("microsoft")
        || lower.contains("windows defender")
        || lower.contains("securityhealth")
        || lower.contains("onedrive");
    let high_keywords = [
        "steam", "epic", "discord", "adobe", "teams", "spotify", "chrome", "edge", "onedrive",
        "docker", "riot", "battle.net", "wallpaper", "lghub", "razer", "icue",
    ];
    let med_keywords = ["nvidia", "realtek", "audio", "tray", "update", "helper"];

    let impact = if high_keywords.iter().any(|k| lower.contains(k)) {
        BootImpact::High
    } else if med_keywords.iter().any(|k| lower.contains(k)) {
        BootImpact::Medium
    } else {
        BootImpact::Low
    };
    (impact, is_ms)
}

pub fn list_startup_items() -> Vec<StartupItem> {
    let mut items = Vec::new();

    let defs = [
        (
            StartupScope::HkcuRun,
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            false,
        ),
        (
            StartupScope::HklmRun,
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            true,
        ),
        (
            StartupScope::HklmRunWow64,
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
            true,
        ),
    ];

    for (scope, root, run_key, approved_key, req_admin) in defs {
        let approved = read_startup_approved_map(root, approved_key);
        for (name, cmd) in enum_run_values(root, run_key) {
            let enabled = approved
                .get(&name.to_ascii_lowercase())
                .copied()
                .unwrap_or(true);
            let (impact, is_microsoft) = estimate_impact(&name, &cmd);
            items.push(StartupItem {
                id: format!("{:?}::{}", scope, name),
                name,
                command: cmd,
                scope: scope.clone(),
                enabled,
                impact,
                requires_admin: req_admin,
                is_microsoft,
            });
        }
    }

    // User Startup Folder
    if let Ok(appdata) = std::env::var("APPDATA") {
        let folder = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        let approved = read_startup_approved_map(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
        );
        if let Ok(entries) = std::fs::read_dir(&folder) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let fname = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_string();
                    if fname.eq_ignore_ascii_case("desktop.ini") {
                        continue;
                    }
                    let enabled = approved
                        .get(&fname.to_ascii_lowercase())
                        .copied()
                        .unwrap_or(true);
                    let cmd = path.to_string_lossy().to_string();
                    let (impact, is_microsoft) = estimate_impact(&fname, &cmd);
                    items.push(StartupItem {
                        id: format!("UserStartupFolder::{fname}"),
                        name: fname,
                        command: cmd,
                        scope: StartupScope::UserStartupFolder,
                        enabled,
                        impact,
                        requires_admin: false,
                        is_microsoft,
                    });
                }
            }
        }
    }

    items.sort_by(|a, b| {
        let imp = |i: &BootImpact| match i {
            BootImpact::High => 0,
            BootImpact::Medium => 1,
            BootImpact::Low => 2,
        };
        (b.enabled, imp(&a.impact), a.name.to_ascii_lowercase())
            .cmp(&(a.enabled, imp(&b.impact), b.name.to_ascii_lowercase()))
    });

    items
}

pub fn set_startup_item_enabled(
    scope: StartupScope,
    name: &str,
    enabled: bool,
) -> Result<(), String> {
    let (root, approved_key, req_admin) = match scope {
        StartupScope::HkcuRun => (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            false,
        ),
        StartupScope::HklmRun => (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            true,
        ),
        StartupScope::HklmRunWow64 => (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
            true,
        ),
        StartupScope::UserStartupFolder => (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
            false,
        ),
    };

    if req_admin && !is_elevated() {
        return Err(format!(
            "Alterar '{name}' (escopo do sistema HKLM) requer privilégios de Administrador."
        ));
    }

    let wsub = to_wide_null(approved_key);
    let wname = to_wide_null(name);
    let payload = encode_startup_approved_bytes(enabled);

    unsafe {
        let mut hkey = HKEY::default();
        // Read existing value if present so we only flip byte[0] and keep structure clean
        RegCreateKeyExW(
            root,
            PCWSTR(wsub.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_READ | KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .map_err(|e| format!("Falha ao abrir StartupApproved: {e}"))?;
        let _guard = SafeHKey(hkey);

        let mut existing = [0u8; 12];
        let mut size = existing.len() as u32;
        let final_bytes = if RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            None,
            Some(existing.as_mut_ptr()),
            Some(&mut size),
        )
        .is_ok()
            && size >= 12
        {
            existing[0] = if enabled { 0x02 } else { 0x03 };
            existing
        } else {
            payload
        };

        RegSetValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            0,
            REG_BINARY,
            Some(&final_bytes),
        )
        .ok()
        .map_err(|e| format!("Falha ao atualizar StartupApproved para '{name}': {e}"))?;
    }

    Ok(())
}
