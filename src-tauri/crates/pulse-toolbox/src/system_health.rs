use pulse_common::{decode_windows_output, hidden_command};
use serde::{Deserialize, Serialize};
use std::process::Stdio;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicalDiskHealth {
    pub name: String,
    pub health: Option<String>,
    pub operational_status: Option<String>,
    pub media_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemCrashEvent {
    pub occurred_at: Option<String>,
    pub event_id: u32,
    pub source: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemHealthOverview {
    pub system_volume_free_bytes: Option<u64>,
    pub system_volume_total_bytes: Option<u64>,
    pub pending_reboot: Option<bool>,
    pub latest_hotfix_id: Option<String>,
    pub latest_hotfix_date: Option<String>,
    pub minidump_count: Option<u64>,
    pub recent_crash_events: Vec<SystemCrashEvent>,
    pub disks: Vec<PhysicalDiskHealth>,
    pub warning: Option<String>,
}

fn parse_physical_disk(item: &serde_json::Value) -> PhysicalDiskHealth {
    PhysicalDiskHealth {
        name: item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Disco")
            .to_owned(),
        health: item
            .get("health")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        operational_status: item
            .get("operational")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        media_type: item
            .get("media")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
    }
}

fn parse_crash_event(item: &serde_json::Value) -> SystemCrashEvent {
    SystemCrashEvent {
        occurred_at: item
            .get("occurredAt")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        event_id: item
            .get("eventId")
            .and_then(|v| v.as_u64())
            .unwrap_or_default() as u32,
        source: item
            .get("source")
            .and_then(|v| v.as_str())
            .unwrap_or("Windows")
            .to_owned(),
        summary: item
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or("Sem detalhes")
            .to_owned(),
    }
}

fn parse_array_or_object<T, F>(value: &serde_json::Value, key: &str, map_fn: F) -> Vec<T>
where
    F: Fn(&serde_json::Value) -> T,
{
    match value.get(key) {
        Some(serde_json::Value::Array(items)) => items.iter().map(map_fn).collect(),
        Some(obj @ serde_json::Value::Object(_)) => vec![map_fn(obj)],
        _ => Vec::new(),
    }
}

fn parse_system_health_json(text: &str) -> SystemHealthOverview {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(value) if value.is_object() => {
            let disks = parse_array_or_object(&value, "disks", parse_physical_disk);
            let recent_crash_events = parse_array_or_object(&value, "crashes", parse_crash_event);
            SystemHealthOverview {
                system_volume_free_bytes: value.get("freeBytes").and_then(|v| v.as_u64()),
                system_volume_total_bytes: value.get("totalBytes").and_then(|v| v.as_u64()),
                pending_reboot: value.get("pendingReboot").and_then(|v| v.as_bool()),
                latest_hotfix_id: value
                    .get("hotfixId")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned),
                latest_hotfix_date: value
                    .get("hotfixDate")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned),
                minidump_count: value.get("minidumps").and_then(|v| v.as_u64()),
                recent_crash_events,
                disks,
                warning: None,
            }
        }
        Ok(_) => empty_overview(
            "A resposta do Windows não pôde ser interpretada: objeto JSON esperado.".into(),
        ),
        Err(error) => empty_overview(format!(
            "A resposta do Windows não pôde ser interpretada: {error}"
        )),
    }
}

fn format_task_user(domain: &str, username: &str) -> Result<String, String> {
    let user = format!("{domain}\\{username}");
    if user.ends_with('\\') {
        return Err("Não foi possível identificar o usuário atual para agendar a tarefa.".into());
    }
    Ok(user)
}

pub fn get_system_health() -> SystemHealthOverview {
    let script = "$ErrorActionPreference='Stop'; $vol=Get-CimInstance Win32_LogicalDisk -Filter \"DeviceID='C:'\"; $pending=$false; $pending=$pending -or (Test-Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Component Based Servicing\\RebootPending'); $pending=$pending -or (Test-Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired'); if(!$pending){$pending=[bool](Get-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager' -Name PendingFileRenameOperations -ErrorAction SilentlyContinue)}; $hotfix=Get-HotFix | Sort-Object InstalledOn -Descending | Select-Object -First 1; $dumps=@(Get-ChildItem -LiteralPath (Join-Path $env:windir 'Minidump') -Filter '*.dmp' -File -ErrorAction SilentlyContinue); $physical=@(); try { $physical=@(Get-PhysicalDisk | ForEach-Object { $media=if($_.MediaType){$_.MediaType.ToString()}else{$null}; [pscustomobject]@{name=$_.FriendlyName;health=$_.HealthStatus.ToString();operational=($_.OperationalStatus -join ', ');media=$media} }) } catch {}; $crashes=@(); try {$crashes=@(Get-WinEvent -FilterHashtable @{LogName='System';Id=1001,41;StartTime=(Get-Date).AddDays(-90)} -MaxEvents 5 -ErrorAction Stop | ForEach-Object {$message=($_.Message -replace '[\\r\\n]+',' ').Trim(); if($message.Length -gt 400){$message=$message.Substring(0,400)}; [pscustomobject]@{occurredAt=$_.TimeCreated.ToString('o');eventId=[uint32]$_.Id;source=$_.ProviderName;summary=$message}})} catch {}; [pscustomobject]@{freeBytes=$vol.FreeSpace;totalBytes=$vol.Size;pendingReboot=$pending;hotfixId=$hotfix.HotFixID;hotfixDate=if($hotfix.InstalledOn){$hotfix.InstalledOn.ToString('o')}else{$null};minidumps=$dumps.Count;disks=$physical;crashes=$crashes} | ConvertTo-Json -Depth 4 -Compress";
    let output = hidden_command("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "RemoteSigned",
            "-Command",
            script,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    match output {
        Ok(output) if output.status.success() => {
            let text = decode_windows_output(&output.stdout);
            parse_system_health_json(&text)
        }
        Ok(output) => empty_overview(format!(
            "Consulta de diagnóstico falhou: {}",
            decode_windows_output(&output.stderr).trim()
        )),
        Err(error) => empty_overview(format!("PowerShell não pôde ser iniciado: {error}")),
    }
}

fn empty_overview(warning: String) -> SystemHealthOverview {
    SystemHealthOverview {
        system_volume_free_bytes: None,
        system_volume_total_bytes: None,
        pending_reboot: None,
        latest_hotfix_id: None,
        latest_hotfix_date: None,
        minidump_count: None,
        recent_crash_events: Vec::new(),
        disks: Vec::new(),
        warning: Some(warning),
    }
}

pub fn open_windows_update() -> Result<(), String> {
    hidden_command("cmd.exe")
        .args(["/C", "start", "", "ms-settings:windowsupdate"])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Não foi possível abrir o Windows Update: {e}"))
}

pub fn configure_monthly_maintenance(enable: bool) -> Result<String, String> {
    const TASK: &str = "SystemPulse-Monthly-Maintenance";
    if !enable {
        let out = hidden_command("schtasks.exe")
            .args(["/Delete", "/TN", TASK, "/F"])
            .output()
            .map_err(|e| format!("Não foi possível remover a tarefa: {e}"))?;
        if out.status.success() {
            return Ok("Manutenção mensal desativada.".into());
        }
        return Err(format!(
            "Não foi possível remover a tarefa existente: {}",
            decode_windows_output(&out.stderr)
        ));
    }
    let user = format_task_user(
        &std::env::var("USERDOMAIN").unwrap_or_default(),
        &std::env::var("USERNAME").unwrap_or_default(),
    )?;
    let exe = std::env::current_exe()
        .map_err(|e| format!("Não foi possível localizar o executável: {e}"))?;
    let run = format!("\"{}\" --scheduled-maintenance", exe.display());
    let out = hidden_command("schtasks.exe")
        .args([
            "/Create", "/TN", TASK, "/TR", &run, "/SC", "MONTHLY", "/MO", "1", "/D", "1", "/ST",
            "03:00", "/RU", &user, "/IT", "/RL", "HIGHEST", "/F",
        ])
        .output()
        .map_err(|e| format!("Não foi possível criar a tarefa: {e}"))?;
    if out.status.success() {
        Ok("Manutenção mensal agendada para o dia 1 às 03:00. Só remove temporários do usuário com mais de sete dias.".into())
    } else {
        Err(format!(
            "Agendador do Windows recusou a tarefa: {}",
            decode_windows_output(&out.stderr)
        ))
    }
}

pub fn monthly_maintenance_enabled() -> bool {
    hidden_command("schtasks.exe")
        .args(["/Query", "/TN", "SystemPulse-Monthly-Maintenance"])
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_system_health_json_parses_full_healthy_payload() {
        let raw = r#"{
            "freeBytes": 120000000000,
            "totalBytes": 500000000000,
            "pendingReboot": false,
            "hotfixId": "KB5034441",
            "hotfixDate": "2026-02-15T00:00:00.0000000-03:00",
            "minidumps": 0,
            "disks": [
                {"name": "Samsung SSD 980 PRO", "health": "Healthy", "operational": "OK", "media": "SSD"},
                {"name": "Seagate Barracuda", "health": "Warning", "operational": "Degraded", "media": "HDD"}
            ],
            "crashes": []
        }"#;
        let health = parse_system_health_json(raw);
        assert!(health.warning.is_none());
        assert_eq!(health.system_volume_free_bytes, Some(120_000_000_000));
        assert_eq!(health.system_volume_total_bytes, Some(500_000_000_000));
        assert_eq!(health.pending_reboot, Some(false));
        assert_eq!(health.latest_hotfix_id.as_deref(), Some("KB5034441"));
        assert_eq!(
            health.latest_hotfix_date.as_deref(),
            Some("2026-02-15T00:00:00.0000000-03:00")
        );
        assert_eq!(health.minidump_count, Some(0));
        assert_eq!(health.disks.len(), 2);
        assert_eq!(health.disks[0].name, "Samsung SSD 980 PRO");
        assert_eq!(health.disks[0].health.as_deref(), Some("Healthy"));
        assert_eq!(health.disks[1].health.as_deref(), Some("Warning"));
        assert_eq!(health.disks[1].media_type.as_deref(), Some("HDD"));
        assert!(health.recent_crash_events.is_empty());
    }

    #[test]
    fn parse_system_health_json_parses_crashes_and_pending_reboot() {
        let raw = r#"{
            "freeBytes": 5000000000,
            "totalBytes": 256000000000,
            "pendingReboot": true,
            "minidumps": 2,
            "disks": [],
            "crashes": [
                {"occurredAt": "2026-03-01T18:45:00Z", "eventId": 41, "source": "Microsoft-Windows-Kernel-Power", "summary": "O sistema foi reiniciado sem um desligamento correto primeiro."},
                {"occurredAt": "2026-02-20T09:10:00Z", "eventId": 1001, "source": "Microsoft-Windows-WER-SystemErrorReporting", "summary": "O computador foi reinicializado após uma verificação de erro."}
            ]
        }"#;
        let health = parse_system_health_json(raw);
        assert!(health.warning.is_none());
        assert_eq!(health.pending_reboot, Some(true));
        assert_eq!(health.minidump_count, Some(2));
        assert_eq!(health.recent_crash_events.len(), 2);
        assert_eq!(health.recent_crash_events[0].event_id, 41);
        assert_eq!(
            health.recent_crash_events[0].source,
            "Microsoft-Windows-Kernel-Power"
        );
        assert_eq!(health.recent_crash_events[1].event_id, 1001);
    }

    #[test]
    fn parse_system_health_json_handles_single_object_disks_and_crashes_quirk() {
        let raw = r#"{
            "pendingReboot": false,
            "disks": {"name": "NVMe Kingston", "health": "Healthy", "operational": "OK", "media": "SSD"},
            "crashes": {"occurredAt": "2026-03-02T10:00:00Z", "eventId": 41, "source": "Kernel-Power", "summary": "Falha de energia"}
        }"#;
        let health = parse_system_health_json(raw);
        assert!(health.warning.is_none());
        assert_eq!(health.disks.len(), 1);
        assert_eq!(health.disks[0].name, "NVMe Kingston");
        assert_eq!(health.recent_crash_events.len(), 1);
        assert_eq!(health.recent_crash_events[0].event_id, 41);
    }

    #[test]
    fn parse_system_health_json_applies_fallbacks_for_missing_fields() {
        let raw = r#"{"disks": [{}], "crashes": [{}]}"#;
        let health = parse_system_health_json(raw);
        assert!(health.warning.is_none());
        assert!(health.system_volume_free_bytes.is_none());
        assert!(health.pending_reboot.is_none());
        assert_eq!(health.disks.len(), 1);
        assert_eq!(health.disks[0].name, "Disco");
        assert!(health.disks[0].health.is_none());
        assert_eq!(health.recent_crash_events.len(), 1);
        assert_eq!(health.recent_crash_events[0].event_id, 0);
        assert_eq!(health.recent_crash_events[0].source, "Windows");
        assert_eq!(health.recent_crash_events[0].summary, "Sem detalhes");
    }

    #[test]
    fn parse_system_health_json_returns_warning_on_malformed_or_non_object_json() {
        let malformed = parse_system_health_json("{invalid json");
        assert!(malformed.system_volume_free_bytes.is_none());
        assert!(malformed.disks.is_empty());
        assert!(malformed
            .warning
            .as_deref()
            .unwrap_or_default()
            .contains("A resposta do Windows não pôde ser interpretada"));

        let array_root = parse_system_health_json("[]");
        assert!(array_root
            .warning
            .as_deref()
            .unwrap_or_default()
            .contains("objeto JSON esperado"));
    }

    #[test]
    fn format_task_user_validates_username_presence() {
        assert_eq!(
            format_task_user("DESKTOP-01", "usuario").unwrap(),
            "DESKTOP-01\\usuario"
        );
        assert_eq!(format_task_user("", "usuario").unwrap(), "\\usuario");
        assert!(format_task_user("DESKTOP-01", "").is_err());
        assert!(format_task_user("", "").is_err());
    }
}
