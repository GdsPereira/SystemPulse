use pulse_common::{decode_windows_output, hidden_command};
use serde::{Deserialize, Serialize};
use std::process::Stdio;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUpdateItem {
    pub update_id: String,
    pub title: String,
    pub kb_ids: Vec<String>,
    pub downloaded: bool,
    pub mandatory: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUpdateInstallResult {
    pub update_id: String,
    pub result_code: i32,
    pub reboot_required: bool,
    pub message: String,
}

fn powershell(script: &str) -> Result<String, String> {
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
        .map_err(|e| format!("Não foi possível iniciar a busca do Windows Update: {e}"))?;
    if !output.status.success() {
        let err = decode_windows_output(&output.stderr);
        return Err(if err.trim().is_empty() {
            "Windows Update Agent retornou erro.".into()
        } else {
            err.trim().into()
        });
    }
    Ok(decode_windows_output(&output.stdout).trim().to_owned())
}

fn normalize_update_item(mut value: serde_json::Value) -> Result<WindowsUpdateItem, String> {
    if let Some(obj) = value.as_object_mut() {
        match obj.get("kb_ids") {
            None | Some(serde_json::Value::Null) => {
                obj.insert("kb_ids".to_string(), serde_json::Value::Array(Vec::new()));
            }
            Some(serde_json::Value::String(kb)) => {
                let kb = kb.clone();
                obj.insert(
                    "kb_ids".to_string(),
                    serde_json::Value::Array(vec![serde_json::Value::String(kb)]),
                );
            }
            _ => {}
        }
    }
    serde_json::from_value(value).map_err(|e| format!("Resposta do Windows Update inválida: {e}"))
}

fn parse_updates_list(raw: &str) -> Result<Vec<WindowsUpdateItem>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }
    let value: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("Resposta do Windows Update inválida: {e}"))?;
    match value {
        serde_json::Value::Null => Ok(Vec::new()),
        serde_json::Value::Array(items) => items
            .into_iter()
            .map(normalize_update_item)
            .collect(),
        obj @ serde_json::Value::Object(_) => Ok(vec![normalize_update_item(obj)?]),
        _ => Err("Resposta do Windows Update inválida: formato JSON inesperado.".into()),
    }
}

fn validate_update_id(update_id: &str) -> Result<&str, String> {
    let id = update_id.trim();
    if id.len() != 36
        || !id.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
    {
        return Err("Identificador de atualização inválido.".into());
    }
    Ok(id)
}

fn parse_install_result(raw: &str) -> Result<WindowsUpdateInstallResult, String> {
    let result: WindowsUpdateInstallResult =
        serde_json::from_str(raw).map_err(|e| format!("Resultado da instalação inválido: {e}"))?;
    if !matches!(result.result_code, 2 | 3) {
        return Err(format!(
            "A instalação da atualização terminou com código {}.",
            result.result_code
        ));
    }
    Ok(result)
}

pub fn search_updates() -> Result<Vec<WindowsUpdateItem>, String> {
    let script = r#"$ErrorActionPreference='Stop'; $s=New-Object -ComObject Microsoft.Update.Session; $q=$s.CreateUpdateSearcher(); $r=$q.Search("IsInstalled=0 and Type='Software' and IsHidden=0"); $items=@(); foreach($u in $r.Updates){$items += [pscustomobject]@{update_id=$u.Identity.UpdateID;title=$u.Title;kb_ids=@($u.KBArticleIDs);downloaded=[bool]$u.IsDownloaded;mandatory=[bool]$u.IsMandatory;size_bytes=[int64]$u.MaxDownloadSize}}; ConvertTo-Json -InputObject @($items) -Depth 3 -Compress"#;
    let raw = powershell(script)?;
    parse_updates_list(&raw)
}

pub fn install_update(update_id: &str) -> Result<WindowsUpdateInstallResult, String> {
    let id = validate_update_id(update_id)?;
    let script = format!(
        r#"$ErrorActionPreference='Stop'; $id='{id}'; $s=New-Object -ComObject Microsoft.Update.Session; $q=$s.CreateUpdateSearcher(); $r=$q.Search("IsInstalled=0 and Type='Software' and IsHidden=0"); $u=$null; foreach($candidate in $r.Updates){{if($candidate.Identity.UpdateID -eq $id){{$u=$candidate;break}}}}; if(!$u){{throw 'A atualização não está mais disponível. Verifique novamente.'}}; if(!$u.EulaAccepted){{[void]$u.AcceptEula()}}; $c=New-Object -ComObject Microsoft.Update.UpdateColl; [void]$c.Add($u); $d=$s.CreateUpdateDownloader(); $d.Updates=$c; $dr=$d.Download(); if($dr.ResultCode -notin 2,3){{throw "Download falhou (código $($dr.ResultCode))."}}; $i=$s.CreateUpdateInstaller(); $i.Updates=$c; $ir=$i.Install(); [pscustomobject]@{{update_id=$id;result_code=[int]$ir.ResultCode;reboot_required=[bool]$ir.RebootRequired;message=$u.Title}} | ConvertTo-Json -Compress"#
    );
    let raw = powershell(&script)?;
    parse_install_result(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_updates_list_handles_multiple_updates() {
        let raw = r#"[
            {"update_id":"11111111-2222-3333-4444-555555555555","title":"Atualização Cumulativa do Windows 11","kb_ids":["5034441","5034442"],"downloaded":true,"mandatory":true,"size_bytes":429496729},
            {"update_id":"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee","title":"Intel Driver Update","kb_ids":[],"downloaded":false,"mandatory":false,"size_bytes":10485760}
        ]"#;
        let updates = parse_updates_list(raw).expect("valid updates array should parse");
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].kb_ids, vec!["5034441", "5034442"]);
        assert!(updates[0].downloaded);
        assert!(updates[0].mandatory);
        assert_eq!(updates[0].size_bytes, 429_496_729);
        assert!(updates[1].kb_ids.is_empty());
        assert!(!updates[1].mandatory);
    }

    #[test]
    fn parse_updates_list_handles_single_object_and_scalar_or_null_kb_ids() {
        let raw_single = r#"{"update_id":"11111111-2222-3333-4444-555555555555","title":"Defender Update","kb_ids":"2267602","downloaded":true,"mandatory":false,"size_bytes":1024}"#;
        let items = parse_updates_list(raw_single).expect("single update object should parse");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kb_ids, vec!["2267602"]);

        let raw_null_kb = r#"{"update_id":"11111111-2222-3333-4444-555555555555","title":"Tool Update","kb_ids":null,"downloaded":false,"mandatory":false,"size_bytes":512}"#;
        let items_null = parse_updates_list(raw_null_kb).expect("null kb_ids should normalize");
        assert!(items_null[0].kb_ids.is_empty());
    }

    #[test]
    fn parse_updates_list_handles_empty_whitespace_and_null() {
        assert!(parse_updates_list("").unwrap().is_empty());
        assert!(parse_updates_list("  \r\n ").unwrap().is_empty());
        assert!(parse_updates_list("null").unwrap().is_empty());
        assert!(parse_updates_list("[]").unwrap().is_empty());
    }

    #[test]
    fn parse_updates_list_rejects_malformed_and_unexpected_json() {
        let err = parse_updates_list("{broken").expect_err("broken JSON must fail");
        assert!(err.contains("Resposta do Windows Update inválida"));

        let err_num = parse_updates_list("42").expect_err("non-array/object must fail");
        assert!(err_num.contains("Resposta do Windows Update inválida"));
    }

    #[test]
    fn validate_update_id_accepts_valid_uuids_and_trims() {
        assert_eq!(
            validate_update_id("12345678-90ab-cdef-1234-567890abcdef").unwrap(),
            "12345678-90ab-cdef-1234-567890abcdef"
        );
        assert_eq!(
            validate_update_id("  ABCDEF01-2345-6789-ABCD-EF0123456789  ").unwrap(),
            "ABCDEF01-2345-6789-ABCD-EF0123456789"
        );
    }

    #[test]
    fn validate_update_id_rejects_malformed_ids_and_injection() {
        for invalid in [
            "",
            "12345678-90ab-cdef-1234-567890abcde",
            "12345678-90ab-cdef-1234-567890abcdef0",
            "12345678_90ab_cdef_1234_567890abcdef",
            "1234567g-90ab-cdef-1234-567890abcdef",
            "12345678-90ab-cdef-1234-567890abcde'",
        ] {
            let err = validate_update_id(invalid)
                .expect_err(&format!("expected invalid update_id: {invalid:?}"));
            assert_eq!(err, "Identificador de atualização inválido.");
        }
    }

    #[test]
    fn parse_install_result_checks_result_codes_and_reboot_required() {
        let ok_no_reboot = parse_install_result(
            r#"{"update_id":"12345678-90ab-cdef-1234-567890abcdef","result_code":2,"reboot_required":false,"message":"Defender Update"}"#,
        )
        .expect("result_code 2 must succeed");
        assert_eq!(ok_no_reboot.result_code, 2);
        assert!(!ok_no_reboot.reboot_required);

        let ok_with_reboot = parse_install_result(
            r#"{"update_id":"12345678-90ab-cdef-1234-567890abcdef","result_code":3,"reboot_required":true,"message":"Cumulative Update"}"#,
        )
        .expect("result_code 3 must succeed");
        assert_eq!(ok_with_reboot.result_code, 3);
        assert!(ok_with_reboot.reboot_required);

        let err_failed = parse_install_result(
            r#"{"update_id":"12345678-90ab-cdef-1234-567890abcdef","result_code":4,"reboot_required":false,"message":"Failed Update"}"#,
        )
        .expect_err("result_code 4 must fail");
        assert!(err_failed.contains("código 4"));

        let err_aborted = parse_install_result(
            r#"{"update_id":"12345678-90ab-cdef-1234-567890abcdef","result_code":5,"reboot_required":false,"message":"Aborted Update"}"#,
        )
        .expect_err("result_code 5 must fail");
        assert!(err_aborted.contains("código 5"));

        let err_json = parse_install_result("not-json").expect_err("malformed JSON must fail");
        assert!(err_json.contains("Resultado da instalação inválido"));
    }
}
