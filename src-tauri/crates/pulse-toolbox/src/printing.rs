use pulse_common::process::run_powershell_script;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const PRINTER_CMD_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterQueueItem {
    pub name: String,
    pub status: String,
    pub queued_jobs: u64,
}

fn run_powershell(script: &str, env_vars: &[(&str, &str)]) -> Result<String, String> {
    let output = run_powershell_script(script, env_vars, PRINTER_CMD_TIMEOUT)
        .map_err(|e| format!("Não foi possível iniciar a consulta de impressão: {e}"))?;
    if output.timed_out {
        return Err("Tempo limite excedido ao consultar o serviço de impressão.".into());
    }
    if !output.success {
        let err = output.stderr.trim();
        let msg = if err.is_empty() {
            output.stdout.trim()
        } else {
            err
        };
        return Err(msg.to_owned());
    }
    Ok(output.stdout.trim().to_owned())
}

fn parse_printer_list(raw: &str) -> Result<Vec<PrinterQueueItem>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }
    let value: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("Resposta de impressoras inválida: {e}"))?;
    match value {
        serde_json::Value::Null => Ok(Vec::new()),
        serde_json::Value::Array(_) => serde_json::from_value(value)
            .map_err(|e| format!("Resposta de impressoras inválida: {e}")),
        serde_json::Value::Object(_) => serde_json::from_value(value)
            .map(|item| vec![item])
            .map_err(|e| format!("Resposta de impressoras inválida: {e}")),
        _ => Err("Resposta de impressoras inválida: formato JSON inesperado.".into()),
    }
}

fn validate_printer_name(printer_name: &str) -> Result<&str, String> {
    let name = printer_name.trim();
    if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        return Err("Nome de impressora inválido.".into());
    }
    Ok(name)
}

fn parse_clear_queue_response(printer_name: &str, raw: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Resposta ao limpar fila inválida: {e}"))?;
    let removed = value
        .get("removed")
        .and_then(|v| v.as_u64())
        .unwrap_or_default();
    Ok(format!(
        "Fila de '{printer_name}' limpa: {removed} trabalho(s) removido(s)."
    ))
}

pub fn list_printers() -> Result<Vec<PrinterQueueItem>, String> {
    let script = "$ErrorActionPreference='Stop'; $items=@(Get-Printer | ForEach-Object {$printer=$_; $jobs=@(Get-PrintJob -PrinterName $printer.Name -ErrorAction SilentlyContinue); [pscustomobject]@{name=$printer.Name;status=$printer.PrinterStatus.ToString();queued_jobs=$jobs.Count}}); ConvertTo-Json -InputObject @($items) -Compress";
    let raw = run_powershell(script, &[])?;
    parse_printer_list(&raw)
}

pub fn clear_printer_queue(printer_name: &str) -> Result<String, String> {
    let name = validate_printer_name(printer_name)?;
    let script = "$ErrorActionPreference='Stop'; $name=$env:SYSTEMPULSE_PRINTER_NAME; $jobs=@(Get-PrintJob -PrinterName $name -ErrorAction Stop); foreach($job in $jobs){Remove-PrintJob -InputObject $job -ErrorAction Stop}; [pscustomobject]@{printer=$name;removed=$jobs.Count} | ConvertTo-Json -Compress";
    let raw = run_powershell(script, &[("SYSTEMPULSE_PRINTER_NAME", name)])?;
    parse_clear_queue_response(name, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_printer_list_handles_array_of_printers() {
        let raw = r#"[
            {"name":"Microsoft Print to PDF","status":"Normal","queued_jobs":0},
            {"name":"Impressora Escritório HP","status":"Paused","queued_jobs":4}
        ]"#;
        let items = parse_printer_list(raw).expect("valid printer array should parse");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Microsoft Print to PDF");
        assert_eq!(items[0].status, "Normal");
        assert_eq!(items[0].queued_jobs, 0);
        assert_eq!(items[1].name, "Impressora Escritório HP");
        assert_eq!(items[1].status, "Paused");
        assert_eq!(items[1].queued_jobs, 4);
    }

    #[test]
    fn parse_printer_list_handles_single_object_powershell_quirk() {
        let raw = r#"{"name":"Epson L3250","status":"PaperJam","queued_jobs":2}"#;
        let items = parse_printer_list(raw).expect("single printer object should parse");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Epson L3250");
        assert_eq!(items[0].status, "PaperJam");
        assert_eq!(items[0].queued_jobs, 2);
    }

    #[test]
    fn parse_printer_list_handles_empty_whitespace_and_null() {
        assert!(parse_printer_list("").unwrap().is_empty());
        assert!(parse_printer_list("   \r\n\t ").unwrap().is_empty());
        assert!(parse_printer_list("null").unwrap().is_empty());
        assert!(parse_printer_list("  null  ").unwrap().is_empty());
        assert!(parse_printer_list("[]").unwrap().is_empty());
    }

    #[test]
    fn parse_printer_list_rejects_malformed_and_unexpected_json() {
        let err = parse_printer_list("{not json").expect_err("malformed JSON must fail");
        assert!(err.contains("Resposta de impressoras inválida"));

        let err_type = parse_printer_list("123").expect_err("non-array/object JSON must fail");
        assert!(err_type.contains("Resposta de impressoras inválida"));

        let err_missing = parse_printer_list(r#"[{"name":"HP"}]"#)
            .expect_err("missing required fields must fail");
        assert!(err_missing.contains("Resposta de impressoras inválida"));
    }

    #[test]
    fn validate_printer_name_accepts_valid_names_and_trims() {
        assert_eq!(
            validate_printer_name("  HP LaserJet Pro  ").unwrap(),
            "HP LaserJet Pro"
        );
        assert_eq!(
            validate_printer_name(r"\\servidor\Impressora Recepção").unwrap(),
            r"\\servidor\Impressora Recepção"
        );
        let max_len = "a".repeat(256);
        assert_eq!(validate_printer_name(&max_len).unwrap(), max_len);
    }

    #[test]
    fn validate_printer_name_rejects_empty_too_long_and_control_chars() {
        for invalid in [
            "",
            "   ",
            &"x".repeat(257),
            "HP\nLaserJet",
            "HP\rLaserJet",
            "HP\0LaserJet",
            "HP\tLaserJet",
        ] {
            let err = validate_printer_name(invalid)
                .expect_err(&format!("expected invalid printer name: {invalid:?}"));
            assert_eq!(err, "Nome de impressora inválido.");
        }
    }

    #[test]
    fn parse_clear_queue_response_extracts_count_and_rejects_invalid_json() {
        let msg =
            parse_clear_queue_response("HP OfficeJet", r#"{"printer":"HP OfficeJet","removed":5}"#)
                .expect("valid response should parse");
        assert_eq!(
            msg,
            "Fila de 'HP OfficeJet' limpa: 5 trabalho(s) removido(s)."
        );

        let msg_default =
            parse_clear_queue_response("HP OfficeJet", r#"{"printer":"HP OfficeJet"}"#)
                .expect("missing removed should default to 0");
        assert_eq!(
            msg_default,
            "Fila de 'HP OfficeJet' limpa: 0 trabalho(s) removido(s)."
        );

        let err = parse_clear_queue_response("HP OfficeJet", "not-json")
            .expect_err("malformed response must fail");
        assert!(err.contains("Resposta ao limpar fila inválida"));
    }
}
