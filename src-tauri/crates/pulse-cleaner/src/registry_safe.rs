use pulse_common::{expand_env_vars, to_wide_null};
use pulse_safety::reg_backup::RegBackupManager;
use serde::{Deserialize, Serialize};
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_NO_MORE_ITEMS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteKeyW, RegDeleteValueW, RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW,
    RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE,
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
pub enum RegistryRule {
    OrphanRunEntry,
    OrphanAppPath,
    BrokenUninstallEntry,
    StaleMuiCache,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafeRegistryFinding {
    pub id: String,
    pub rule: RegistryRule,
    pub hive: String,
    pub subkey: String,
    pub value_name: Option<String>,
    pub target_path: String,
    pub display_label: String,
    pub requires_admin: bool,
}

/// Extracts a clean Windows filesystem path from a command-line or icon string.
pub fn extract_executable_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if let Some(stripped) = trimmed.strip_prefix('"') {
        stripped.split('"').next().unwrap_or("").trim().to_string()
    } else {
        let lower = trimmed.to_ascii_lowercase();
        if let Some(idx) = lower.find(".exe") {
            trimmed[..idx + 4].trim().to_string()
        } else {
            trimmed
                .split(',')
                .next()
                .unwrap_or(trimmed)
                .trim()
                .to_string()
        }
    };
    let expanded = expand_env_vars(&candidate);
    if expanded.len() >= 4 && expanded.as_bytes()[1] == b':' {
        Some(expanded)
    } else {
        None
    }
}

fn read_reg_sz_value(hkey: HKEY, name: &str) -> Option<String> {
    let wname = to_wide_null(name);
    unsafe {
        let mut size: u32 = 0;
        if RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
        .is_err()
            || size == 0
        {
            return None;
        }
        let mut buf = vec![0u16; (size as usize + 1) / 2];
        if RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..end]))
        } else {
            None
        }
    }
}

fn enum_string_values(root: HKEY, subkey: &str) -> Vec<(String, String)> {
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
            let status = RegEnumValueW(
                hkey,
                idx,
                windows::core::PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            );
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status.is_ok() && (val_type == 1 || val_type == 2) {
                let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let u16s: Vec<u16> = data_buf[..(data_len as usize).min(data_buf.len())]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let end = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
                let val = String::from_utf16_lossy(&u16s[..end]);
                out.push((name, val));
            }
            idx += 1;
        }
    }
    out
}

fn enum_subkeys(root: HKEY, subkey: &str) -> Vec<String> {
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
            let status = RegEnumKeyExW(
                hkey,
                idx,
                windows::core::PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                windows::core::PWSTR::null(),
                None,
                None,
            );
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status.is_ok() {
                out.push(String::from_utf16_lossy(&name_buf[..name_len as usize]));
            }
            idx += 1;
        }
    }
    out
}

pub fn scan_safe_registry() -> Vec<SafeRegistryFinding> {
    let mut findings = Vec::new();

    // 1. Orphan Run entries (HKCU + HKLM)
    let run_targets = [
        (
            "HKCU",
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            false,
        ),
        (
            "HKLM",
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
            true,
        ),
    ];
    for (hive, root, subkey, req_admin) in run_targets {
        for (val_name, val_data) in enum_string_values(root, subkey) {
            if let Some(exe) = extract_executable_path(&val_data) {
                if !Path::new(&exe).exists() {
                    findings.push(SafeRegistryFinding {
                        id: format!("reg_run_{hive}_{val_name}"),
                        rule: RegistryRule::OrphanRunEntry,
                        hive: hive.to_string(),
                        subkey: subkey.to_string(),
                        value_name: Some(val_name.clone()),
                        target_path: exe.clone(),
                        display_label: format!("Run órfão '{val_name}' -> {exe}"),
                        requires_admin: req_admin,
                    });
                }
            }
        }
    }

    // 2. Orphan App Paths (HKLM)
    let app_paths_key = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
    for child in enum_subkeys(HKEY_LOCAL_MACHINE, app_paths_key) {
        let full_sub = format!(r"{app_paths_key}\{child}");
        let wsub = to_wide_null(&full_sub);
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(wsub.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_ok()
            {
                let _guard = SafeHKey(hkey);
                if let Some(default_val) = read_reg_sz_value(hkey, "") {
                    if let Some(exe) = extract_executable_path(&default_val) {
                        if !Path::new(&exe).exists() {
                            findings.push(SafeRegistryFinding {
                                id: format!("reg_apppath_{child}"),
                                rule: RegistryRule::OrphanAppPath,
                                hive: "HKLM".into(),
                                subkey: full_sub,
                                value_name: None,
                                target_path: exe.clone(),
                                display_label: format!("App Path órfão '{child}' -> {exe}"),
                                requires_admin: true,
                            });
                        }
                    }
                }
            }
        }
    }

    // 3. Stale MuiCache entries in HKCU (safe, zero admin needed)
    let mui_sub = r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache";
    for (val_name, _) in enum_string_values(HKEY_CURRENT_USER, mui_sub) {
        let clean = val_name
            .trim_end_matches(".FriendlyAppName")
            .trim_end_matches(".ApplicationCompany");
        if clean.len() >= 6
            && clean.as_bytes()[1] == b':'
            && clean.to_ascii_lowercase().ends_with(".exe")
        {
            if !Path::new(clean).exists() {
                findings.push(SafeRegistryFinding {
                    id: format!("reg_mui_{}", findings.len()),
                    rule: RegistryRule::StaleMuiCache,
                    hive: "HKCU".into(),
                    subkey: mui_sub.to_string(),
                    value_name: Some(val_name.clone()),
                    target_path: clean.to_string(),
                    display_label: format!("Cache de nome de app removido: {clean}"),
                    requires_admin: false,
                });
            }
        }
    }

    // 4. Broken non-MSI Uninstall entries in HKCU
    let uninst_sub = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    for child in enum_subkeys(HKEY_CURRENT_USER, uninst_sub) {
        if child.starts_with('{') && child.ends_with('}') {
            continue; // Never touch MSI GUID entries
        }
        let full_sub = format!(r"{uninst_sub}\{child}");
        let wsub = to_wide_null(&full_sub);
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wsub.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_ok()
            {
                let _guard = SafeHKey(hkey);
                let uninst_str = read_reg_sz_value(hkey, "UninstallString");
                let display =
                    read_reg_sz_value(hkey, "DisplayName").unwrap_or_else(|| child.clone());
                if let Some(raw_uninst) = uninst_str {
                    if let Some(exe) = extract_executable_path(&raw_uninst) {
                        if !Path::new(&exe).exists() {
                            findings.push(SafeRegistryFinding {
                                id: format!("reg_uninst_{child}"),
                                rule: RegistryRule::BrokenUninstallEntry,
                                hive: "HKCU".into(),
                                subkey: full_sub,
                                value_name: None,
                                target_path: exe.clone(),
                                display_label: format!("Desinstalador órfão '{display}' -> {exe}"),
                                requires_admin: false,
                            });
                        }
                    }
                }
            }
        }
    }

    findings
}

#[derive(Debug, Clone, Default)]
pub struct RegistryDeleteOutcome {
    pub removed: usize,
    pub skipped: usize,
    pub last_backup_id: Option<String>,
    pub errors: Vec<String>,
}

fn delete_single_finding(f: &SafeRegistryFinding) -> bool {
    let root = if f.hive == "HKLM" {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    };
    unsafe {
        if let Some(ref val_name) = f.value_name {
            let wsub = to_wide_null(&f.subkey);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(wsub.as_ptr()), 0, KEY_WRITE, &mut hkey).is_ok() {
                let _guard = SafeHKey(hkey);
                let wval = to_wide_null(val_name);
                RegDeleteValueW(hkey, PCWSTR(wval.as_ptr())).is_ok()
            } else {
                false
            }
        } else if let Some((parent, child)) = f.subkey.rsplit_once('\\') {
            let wparent = to_wide_null(parent);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(wparent.as_ptr()), 0, KEY_WRITE, &mut hkey).is_ok() {
                let _guard = SafeHKey(hkey);
                let wchild = to_wide_null(child);
                RegDeleteKeyW(hkey, PCWSTR(wchild.as_ptr())).is_ok()
            } else {
                false
            }
        } else {
            false
        }
    }
}

fn delete_findings_with_ops<E, D>(
    findings: &[SafeRegistryFinding],
    mut export_key: E,
    mut delete_finding: D,
) -> RegistryDeleteOutcome
where
    E: FnMut(&str, &str) -> Result<String, String>,
    D: FnMut(&SafeRegistryFinding) -> bool,
{
    let mut outcome = RegistryDeleteOutcome::default();
    if findings.is_empty() {
        return outcome;
    }

    // Mandatory backup of every unique subkey before any deletion is attempted.
    let mut backup_results: std::collections::HashMap<String, Result<String, String>> =
        std::collections::HashMap::new();
    for f in findings {
        let full_key = format!("{}\\{}", f.hive, f.subkey);
        if !backup_results.contains_key(&full_key) {
            match export_key(&full_key, "SafeCleaner") {
                Ok(backup_id) => {
                    outcome.last_backup_id = Some(backup_id.clone());
                    backup_results.insert(full_key, Ok(backup_id));
                }
                Err(err) => {
                    outcome.errors.push(format!(
                        "Backup obrigatório do registro falhou para '{full_key}' — exclusão abortada: {err}"
                    ));
                    backup_results.insert(full_key, Err(err));
                }
            }
        }
    }

    for f in findings {
        let full_key = format!("{}\\{}", f.hive, f.subkey);
        if !matches!(backup_results.get(&full_key), Some(Ok(_))) {
            outcome.skipped += 1;
            continue;
        }
        if delete_finding(f) {
            outcome.removed += 1;
        } else {
            outcome.skipped += 1;
        }
    }

    outcome
}

pub fn delete_findings_with_backup(
    findings: &[SafeRegistryFinding],
    reg_mgr: &RegBackupManager,
) -> RegistryDeleteOutcome {
    delete_findings_with_ops(
        findings,
        |key, label| reg_mgr.export_key(key, label).map(|entry| entry.id),
        delete_single_finding,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_finding(id: &str, subkey: &str) -> SafeRegistryFinding {
        SafeRegistryFinding {
            id: id.into(),
            rule: RegistryRule::OrphanRunEntry,
            hive: "HKCU".into(),
            subkey: subkey.into(),
            value_name: Some("OrphanApp".into()),
            target_path: r"C:\Missing\app.exe".into(),
            display_label: "OrphanApp".into(),
            requires_admin: false,
        }
    }

    #[test]
    fn failed_backup_prevents_registry_deletion() {
        let findings = vec![
            sample_finding("1", r"Software\Microsoft\Windows\CurrentVersion\Run"),
            sample_finding("2", r"Software\Microsoft\Windows\CurrentVersion\Run"),
        ];
        let mut delete_attempts = 0usize;

        let outcome = delete_findings_with_ops(
            &findings,
            |key, _| Err(format!("disk full exporting {key}")),
            |_| {
                delete_attempts += 1;
                true
            },
        );

        assert_eq!(delete_attempts, 0, "must never delete when backup fails");
        assert_eq!(outcome.removed, 0);
        assert_eq!(outcome.skipped, 2);
        assert!(outcome.last_backup_id.is_none());
        assert_eq!(outcome.errors.len(), 1);
        assert!(outcome.errors[0].contains("disk full"));
    }

    #[test]
    fn only_keys_with_successful_backup_are_deleted() {
        let findings = vec![
            sample_finding("ok", r"Software\Test\SafeKey"),
            sample_finding("fail", r"Software\Test\BlockedKey"),
        ];
        let mut deleted_ids = Vec::new();

        let outcome = delete_findings_with_ops(
            &findings,
            |key, _| {
                if key.ends_with("SafeKey") {
                    Ok("backup_001".into())
                } else {
                    Err("access denied".into())
                }
            },
            |f| {
                deleted_ids.push(f.id.clone());
                true
            },
        );

        assert_eq!(deleted_ids, vec!["ok".to_string()]);
        assert_eq!(outcome.removed, 1);
        assert_eq!(outcome.skipped, 1);
        assert_eq!(outcome.last_backup_id.as_deref(), Some("backup_001"));
        assert_eq!(outcome.errors.len(), 1);
        assert!(outcome.errors[0].contains("BlockedKey"));
    }
}
