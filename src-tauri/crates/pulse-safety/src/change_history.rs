use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static HISTORY_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeRecord {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub action: String,
    pub summary: String,
    pub success: bool,
    pub reversible: bool,
    pub rollback_hint: Option<String>,
}

fn history_path(root: &Path) -> PathBuf {
    root.join("history").join("changes.json")
}

pub fn list_changes(root: &Path) -> Result<Vec<ChangeRecord>, String> {
    let _guard = HISTORY_LOCK
        .lock()
        .map_err(|_| "Histórico bloqueado.".to_string())?;
    let path = history_path(root);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let data = fs::read(&path).map_err(|e| format!("Falha ao ler histórico: {e}"))?;
    serde_json::from_slice(&data).map_err(|e| format!("Histórico inválido: {e}"))
}

pub fn record_change(
    root: &Path,
    action: &str,
    summary: &str,
    success: bool,
    reversible: bool,
    rollback_hint: Option<&str>,
) -> Result<ChangeRecord, String> {
    let _guard = HISTORY_LOCK
        .lock()
        .map_err(|_| "Histórico bloqueado.".to_string())?;
    let path = history_path(root);
    let mut records: Vec<ChangeRecord> = if path.exists() {
        let bytes = fs::read(&path).map_err(|e| format!("Falha ao ler histórico: {e}"))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("Histórico inválido: {e}"))?
    } else {
        Vec::new()
    };
    let record = ChangeRecord {
        id: format!("{}-{}", Utc::now().timestamp_millis(), std::process::id()),
        timestamp: Utc::now(),
        action: action.chars().take(80).collect(),
        summary: summary.chars().take(1000).collect(),
        success,
        reversible,
        rollback_hint: rollback_hint.map(|s| s.chars().take(500).collect()),
    };
    records.insert(0, record.clone());
    records.truncate(1000);
    let parent = path.parent().ok_or("Caminho do histórico inválido.")?;
    fs::create_dir_all(parent).map_err(|e| format!("Falha ao preparar histórico: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(&records)
        .map_err(|e| format!("Falha ao serializar histórico: {e}"))?;
    fs::write(&tmp, bytes).map_err(|e| format!("Falha ao gravar histórico temporário: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("Falha ao confirmar histórico: {e}"))?;
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_reads_local_change_history() {
        let root = std::env::temp_dir().join(format!(
            "systempulse-history-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let stored = record_change(
            &root,
            "cleanup",
            "Removed 3 old temp files",
            true,
            false,
            None,
        )
        .unwrap();
        let records = list_changes(&root).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, stored.id);
        fs::remove_dir_all(root).unwrap();
    }
}
