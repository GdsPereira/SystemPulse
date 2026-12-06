use chrono::Utc;
use pulse_common::{decode_windows_output, hidden_command, is_elevated};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverBackupManifest {
    pub id: String,
    pub device_name: String,
    pub hardware_id: String,
    pub inf_name: String,
    pub driver_version: String,
    pub driver_date: String,
    pub export_dir: String,
    pub exported_inf_path: Option<String>,
    pub created_at: String,
}

pub struct DriverBackupManager {
    backup_dir: PathBuf,
}

impl DriverBackupManager {
    pub fn new(app_dir: &Path) -> Self {
        let backup_dir = app_dir.join("backups").join("drivers");
        let _ = fs::create_dir_all(&backup_dir);
        Self { backup_dir }
    }

    pub fn backup_dir(&self) -> &Path {
        &self.backup_dir
    }

    /// Exports an installed OEM INF driver package (`oemXX.inf`) via `pnputil /export-driver`.
    pub fn export_driver(
        &self,
        device_name: &str,
        hardware_id: &str,
        inf_name: &str,
        driver_version: &str,
        driver_date: &str,
    ) -> Result<DriverBackupManifest, String> {
        let trimmed_inf = inf_name.trim();
        if trimmed_inf.is_empty() {
            return Err("Dispositivo sem arquivo .inf associado para exportação.".into());
        }

        let ts = Utc::now().format("%Y%m%d_%H%M%S_%3f").to_string();
        let slug: String = device_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(32)
            .collect();
        let id = format!("{ts}_{slug}");
        let export_dir = self.backup_dir.join(&id);
        fs::create_dir_all(&export_dir)
            .map_err(|e| format!("Falha ao criar pasta de backup de driver: {e}"))?;

        let out = hidden_command("pnputil")
            .args([
                "/export-driver",
                trimmed_inf,
                &export_dir.to_string_lossy(),
            ])
            .output()
            .map_err(|e| format!("Falha ao executar pnputil /export-driver: {e}"))?;

        if !out.status.success() {
            let err_txt = format!(
                "{} {}",
                decode_windows_output(&out.stdout),
                decode_windows_output(&out.stderr)
            );
            let _ = fs::remove_dir_all(&export_dir);
            return Err(format!(
                "pnputil /export-driver falhou para '{trimmed_inf}': {}",
                err_txt.trim()
            ));
        }

        let exported_inf_path = find_first_inf(&export_dir)
            .map(|p| p.to_string_lossy().to_string());

        let manifest = DriverBackupManifest {
            id: id.clone(),
            device_name: device_name.to_string(),
            hardware_id: hardware_id.to_string(),
            inf_name: trimmed_inf.to_string(),
            driver_version: driver_version.to_string(),
            driver_date: driver_date.to_string(),
            export_dir: export_dir.to_string_lossy().to_string(),
            exported_inf_path,
            created_at: Utc::now().to_rfc3339(),
        };

        let manifest_path = export_dir.join("manifest.json");
        let json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| format!("Erro ao serializar manifest.json: {e}"))?;
        fs::write(&manifest_path, json)
            .map_err(|e| format!("Erro ao gravar manifest.json: {e}"))?;

        Ok(manifest)
    }

    pub fn record_manifest_only(&self, manifest: DriverBackupManifest) -> Result<(), String> {
        let dir = PathBuf::from(&manifest.export_dir);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        fs::write(dir.join("manifest.json"), json).map_err(|e| e.to_string())
    }

    pub fn list_backups(&self) -> Vec<DriverBackupManifest> {
        let mut out = Vec::new();
        let Ok(dirs) = fs::read_dir(&self.backup_dir) else {
            return out;
        };
        for item in dirs.flatten() {
            let mpath = item.path().join("manifest.json");
            if mpath.exists() {
                if let Ok(raw) = fs::read_to_string(&mpath) {
                    if let Ok(m) = serde_json::from_str::<DriverBackupManifest>(&raw) {
                        out.push(m);
                    }
                }
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out
    }

    pub fn restore_backup(&self, id: &str) -> Result<String, String> {
        if !is_elevated() {
            return Err("Reverter um driver requer privilégios de Administrador.".into());
        }
        let safe_id = Path::new(id)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "ID de backup inválido.".to_string())?;
        let export_dir = self.backup_dir.join(safe_id);
        let inf_path = find_first_inf(&export_dir)
            .ok_or_else(|| "Arquivo .inf exportado não encontrado neste backup.".to_string())?;

        let out = hidden_command("pnputil")
            .args(["/add-driver", &inf_path.to_string_lossy(), "/install"])
            .output()
            .map_err(|e| format!("Falha ao executar pnputil /add-driver: {e}"))?;

        let code = out.status.code().unwrap_or(-1);
        if out.status.success() || code == 3010 {
            let reboot_note = if code == 3010 {
                " (Reinicialização recomendada pelo Windows)."
            } else {
                ""
            };
            Ok(format!(
                "Driver '{}' reinstalado a partir do backup.{reboot_note}",
                inf_path.file_name().unwrap_or_default().to_string_lossy()
            ))
        } else {
            Err(format!(
                "Falha ao restaurar driver (código {code}): {}",
                decode_windows_output(&out.stdout).trim()
            ))
        }
    }
}

fn find_first_inf(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file()
            && p.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("inf"))
                .unwrap_or(false)
        {
            return Some(p);
        }
    }
    None
}
