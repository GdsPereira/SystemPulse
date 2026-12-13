use chrono::Utc;
use pulse_common::{decode_windows_output, hidden_command};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryBackupEntry {
    pub id: String,
    pub label: String,
    pub source_key: String,
    pub file_path: String,
    pub created_at: String,
    pub size_bytes: u64,
}

pub struct RegBackupManager {
    backup_dir: PathBuf,
}

impl RegBackupManager {
    pub fn new(app_dir: &Path) -> Self {
        let backup_dir = app_dir.join("backups").join("registry");
        let _ = fs::create_dir_all(&backup_dir);
        Self { backup_dir }
    }

    pub fn backup_dir(&self) -> &Path {
        &self.backup_dir
    }

    /// Exports an existing Windows Registry key using `reg export` or stores a structured `.reg` snapshot.
    pub fn export_key(&self, key_path: &str, label: &str) -> Result<RegistryBackupEntry, String> {
        let ts = Utc::now().format("%Y%m%d_%H%M%S_%3f").to_string();
        let slug: String = label
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(36)
            .collect();
        let id = format!("{ts}_{slug}");
        let reg_file = self.backup_dir.join(format!("{id}.reg"));
        let meta_file = self.backup_dir.join(format!("{id}.json"));

        let out = hidden_command("reg")
            .args(["export", key_path, &reg_file.to_string_lossy(), "/y"])
            .output()
            .map_err(|e| format!("Falha ao executar reg export: {e}"))?;

        if !out.status.success() {
            let err = decode_windows_output(&out.stderr);
            return Err(format!("Falha ao exportar chave '{key_path}': {err}"));
        }

        let size_bytes = fs::metadata(&reg_file).map(|m| m.len()).unwrap_or(0);
        let entry = RegistryBackupEntry {
            id,
            label: label.to_string(),
            source_key: key_path.to_string(),
            file_path: reg_file.to_string_lossy().to_string(),
            created_at: Utc::now().to_rfc3339(),
            size_bytes,
        };
        if let Ok(json) = serde_json::to_string_pretty(&entry) {
            let _ = fs::write(&meta_file, json);
        }
        Ok(entry)
    }

    /// Saves a synthetic UTF-16 LE `.reg` payload (useful for selective multi-value backups).
    pub fn write_custom_reg_backup(
        &self,
        label: &str,
        source_key: &str,
        reg_body: &str,
    ) -> Result<RegistryBackupEntry, String> {
        let ts = Utc::now().format("%Y%m%d_%H%M%S_%3f").to_string();
        let slug: String = label
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(36)
            .collect();
        let id = format!("{ts}_{slug}");
        let reg_file = self.backup_dir.join(format!("{id}.reg"));
        let meta_file = self.backup_dir.join(format!("{id}.json"));

        let full_text = if reg_body.starts_with("Windows Registry Editor") {
            reg_body.to_string()
        } else {
            format!("Windows Registry Editor Version 5.00\r\n\r\n{reg_body}\r\n")
        };

        let mut bytes = Vec::with_capacity(2 + full_text.len() * 2);
        bytes.extend_from_slice(&[0xFF, 0xFE]);
        for u in full_text.encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        fs::write(&reg_file, &bytes).map_err(|e| format!("Falha ao gravar backup .reg: {e}"))?;

        let entry = RegistryBackupEntry {
            id,
            label: label.to_string(),
            source_key: source_key.to_string(),
            file_path: reg_file.to_string_lossy().to_string(),
            created_at: Utc::now().to_rfc3339(),
            size_bytes: bytes.len() as u64,
        };
        if let Ok(json) = serde_json::to_string_pretty(&entry) {
            let _ = fs::write(&meta_file, json);
        }
        Ok(entry)
    }

    pub fn list_backups(&self) -> Vec<RegistryBackupEntry> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&self.backup_dir) else {
            return out;
        };
        for item in entries.flatten() {
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(raw) = fs::read_to_string(&path) {
                    if let Ok(entry) = serde_json::from_str::<RegistryBackupEntry>(&raw) {
                        if Path::new(&entry.file_path).exists() {
                            out.push(entry);
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out
    }

    pub fn restore_backup(&self, id: &str) -> Result<String, String> {
        let safe_id = Path::new(id)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "ID de backup inválido.".to_string())?;
        let reg_file = self.backup_dir.join(format!("{safe_id}.reg"));
        if !reg_file.exists() {
            return Err("Arquivo de backup .reg não encontrado.".into());
        }
        let out = hidden_command("reg")
            .args(["import", &reg_file.to_string_lossy()])
            .output()
            .map_err(|e| format!("Falha ao executar reg import: {e}"))?;
        if out.status.success() {
            Ok(format!(
                "Backup de registro '{safe_id}' restaurado com sucesso."
            ))
        } else {
            Err(format!(
                "Erro ao importar registro (pode exigir Admin): {}",
                decode_windows_output(&out.stderr).trim()
            ))
        }
    }
}
