use chrono::Utc;
use pulse_common::{decode_windows_output, hidden_command, is_elevated};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestorePointEntry {
    pub sequence_number: u32,
    pub description: String,
    pub creation_time: String,
    pub restore_point_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestorePointCreationResult {
    pub created: bool,
    pub skipped_frequency_guard: bool,
    pub message: String,
    pub created_at: String,
}

pub fn create_restore_point(description: &str) -> RestorePointCreationResult {
    let now = Utc::now().to_rfc3339();
    if !is_elevated() {
        return RestorePointCreationResult {
            created: false,
            skipped_frequency_guard: false,
            message: "Privilégios de Administrador necessários para criar Ponto de Restauração."
                .into(),
            created_at: now,
        };
    }

    let safe_desc = description.replace('\'', "''").chars().take(120).collect::<String>();
    let script = format!(
        "Checkpoint-Computer -Description '{safe_desc}' -RestorePointType 'MODIFY_SETTINGS' -ErrorAction Stop"
    );

    match hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
    {
        Ok(out) if out.status.success() => RestorePointCreationResult {
            created: true,
            skipped_frequency_guard: false,
            message: format!("Ponto de Restauração '{safe_desc}' criado com sucesso."),
            created_at: now,
        },
        Ok(out) => {
            let stderr = decode_windows_output(&out.stderr);
            let stdout = decode_windows_output(&out.stdout);
            let combined = format!("{stderr} {stdout}").trim().to_string();
            let lower = combined.to_ascii_lowercase();
            if lower.contains("1440") || lower.contains("frequency") || lower.contains("frequência") {
                RestorePointCreationResult {
                    created: false,
                    skipped_frequency_guard: true,
                    message: "Windows já possui um Ponto de Restauração recente (limite padrão de 24h); prosseguindo com backups locais.".into(),
                    created_at: now,
                }
            } else {
                RestorePointCreationResult {
                    created: false,
                    skipped_frequency_guard: false,
                    message: if combined.is_empty() {
                        "Proteção do Sistema desativada ou indisponível neste volume.".into()
                    } else {
                        combined
                    },
                    created_at: now,
                }
            }
        }
        Err(e) => RestorePointCreationResult {
            created: false,
            skipped_frequency_guard: false,
            message: format!("Falha ao acionar Checkpoint-Computer: {e}"),
            created_at: now,
        },
    }
}

pub fn list_restore_points() -> Vec<RestorePointEntry> {
    if !is_elevated() {
        return Vec::new();
    }
    let script = r#"
Get-ComputerRestorePoint -ErrorAction SilentlyContinue |
  Select-Object -Last 10 SequenceNumber, Description, CreationTime, RestorePointType |
  ConvertTo-Json -Compress
"#;
    let Ok(out) = hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let raw = decode_windows_output(&out.stdout).trim().to_string();
    if raw.is_empty() {
        return Vec::new();
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct RawRp {
        sequence_number: u32,
        description: Option<String>,
        creation_time: Option<String>,
        restore_point_type: Option<serde_json::Value>,
    }

    let parsed: Vec<RawRp> = if raw.starts_with('[') {
        serde_json::from_str(&raw).unwrap_or_default()
    } else if raw.starts_with('{') {
        serde_json::from_str::<RawRp>(&raw).into_iter().collect()
    } else {
        Vec::new()
    };

    parsed
        .into_iter()
        .rev()
        .map(|r| RestorePointEntry {
            sequence_number: r.sequence_number,
            description: r.description.unwrap_or_else(|| "SystemPulse".into()),
            creation_time: r.creation_time.unwrap_or_default(),
            restore_point_type: r
                .restore_point_type
                .map(|v| v.to_string())
                .unwrap_or_else(|| "MODIFY_SETTINGS".into()),
        })
        .collect()
}
