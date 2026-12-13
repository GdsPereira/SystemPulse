use pulse_common::{decode_windows_output, hidden_command};
use serde::{Deserialize, Serialize};
use std::process::Stdio;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterQueueItem {
    pub name: String,
    pub status: String,
    pub queued_jobs: u64,
}

fn run_powershell(script: &str) -> Result<String, String> {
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
        .output()
        .map_err(|e| format!("Não foi possível iniciar a consulta de impressão: {e}"))?;
    if !output.status.success() {
        return Err(decode_windows_output(&output.stderr).trim().to_owned());
    }
    Ok(decode_windows_output(&output.stdout).trim().to_owned())
}

pub fn list_printers() -> Result<Vec<PrinterQueueItem>, String> {
    let script = "$ErrorActionPreference='Stop'; $items=@(Get-Printer | ForEach-Object {$printer=$_; $jobs=@(Get-PrintJob -PrinterName $printer.Name -ErrorAction SilentlyContinue); [pscustomobject]@{name=$printer.Name;status=$printer.PrinterStatus.ToString();queued_jobs=$jobs.Count}}); ConvertTo-Json -InputObject @($items) -Compress";
    let raw = run_powershell(script)?;
    if raw.is_empty() || raw == "null" {
        return Ok(Vec::new());
    }
    serde_json::from_str(&raw).map_err(|e| format!("Resposta de impressoras inválida: {e}"))
}

pub fn clear_printer_queue(printer_name: &str) -> Result<String, String> {
    let name = printer_name.trim();
    if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        return Err("Nome de impressora inválido.".into());
    }
    let escaped = name.replace('\'', "''");
    let script = format!("$ErrorActionPreference='Stop'; $name='{escaped}'; $jobs=@(Get-PrintJob -PrinterName $name -ErrorAction Stop); foreach($job in $jobs){{Remove-PrintJob -InputObject $job -ErrorAction Stop}}; [pscustomobject]@{{printer=$name;removed=$jobs.Count}} | ConvertTo-Json -Compress");
    let raw = run_powershell(&script)?;
    let value: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("Resposta ao limpar fila inválida: {e}"))?;
    let removed = value
        .get("removed")
        .and_then(|v| v.as_u64())
        .unwrap_or_default();
    Ok(format!(
        "Fila de '{name}' limpa: {removed} trabalho(s) removido(s)."
    ))
}
