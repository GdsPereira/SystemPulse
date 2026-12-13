use crate::pnp_inventory::PnpDeviceInfo;
use crate::wua_search::{search_wua_driver_updates, DriverMatchKind, WuaSearchOutcome};
use pulse_common::{decode_windows_output, hidden_command, is_elevated};
use pulse_safety::driver_backup::DriverBackupManager;
use pulse_safety::restore_point::create_restore_point;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInstallResult {
    pub restore_point_created: bool,
    pub restore_point_message: String,
    pub backups_exported: usize,
    pub installed_count: usize,
    pub reboot_required: bool,
    pub messages: Vec<String>,
}

pub fn install_wua_drivers_safely(
    update_ids: &[String],
    local_devices: &[PnpDeviceInfo],
    matched_inf_names: &[String],
    app_data_dir: &Path,
) -> Result<DriverInstallResult, String> {
    if !is_elevated() {
        return Err("Instalar drivers requer privilégios de Administrador. Clique em 'Elevar Admin'.".into());
    }
    if update_ids.is_empty() {
        return Err("Nenhum driver selecionado para instalação.".into());
    }

    if update_ids.iter().any(|id| !is_windows_update_id(id)) {
        return Err("A seleção contém um identificador de atualização inválido.".into());
    }
    let current_scan = search_wua_driver_updates(local_devices);
    let available = match current_scan {
        WuaSearchOutcome::Ok { updates } => updates,
        WuaSearchOutcome::Unavailable { reason } => {
            return Err(format!("Não foi possível revalidar a oferta no Windows Update: {reason}"));
        }
    };
    for id in update_ids {
        let update = available.iter().find(|u| u.update_id.eq_ignore_ascii_case(id));
        match update {
            Some(u) if u.match_kind != DriverMatchKind::Unmatched => {}
            Some(_) => return Err(format!("A oferta {id} não corresponde a um dispositivo local.")),
            None => return Err(format!("A oferta {id} não está mais disponível no Windows Update.")),
        }
    }

    // 1. Create Windows Restore Point
    let rp = create_restore_point("SystemPulse — Antes de Atualizar Drivers");
    let mut messages = vec![rp.message.clone()];

    // 2. Export local OEM drivers before updating
    let drv_backup_mgr = DriverBackupManager::new(app_data_dir);
    let mut backups_exported = 0usize;
    for inf in matched_inf_names {
        if inf.to_ascii_lowercase().starts_with("oem") {
            if let Some(dev) = local_devices
                .iter()
                .find(|d| d.inf_name.eq_ignore_ascii_case(inf))
            {
                let hwid = dev.hardware_ids.first().cloned().unwrap_or_default();
                match drv_backup_mgr.export_driver(
                    &dev.name,
                    &hwid,
                    &dev.inf_name,
                    &dev.driver_version,
                    &dev.driver_date,
                ) {
                    Ok(m) => {
                        backups_exported += 1;
                        messages.push(format!("Backup exportado: {} ({})", m.device_name, m.inf_name));
                    }
                    Err(e) => {
                        messages.push(format!("Aviso de backup ({}): {e}", dev.inf_name));
                    }
                }
            }
        }
    }

    // 3. Download & Install matching WUA Updates via COM
    let ids_joined = update_ids
        .iter()
        .map(|id| format!("'{}'", id.replace('\'', "")))
        .collect::<Vec<_>>()
        .join(",");

    let script = format!(
        r#"
$targetIds = @({ids_joined})
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$res = $searcher.Search("IsInstalled=0 and Type='Driver'")
$toInstall = New-Object -ComObject Microsoft.Update.UpdateColl
foreach ($u in $res.Updates) {{
  if ($targetIds -contains $u.Identity.UpdateID) {{
    if (-not $u.EulaAccepted) {{ $u.AcceptEula() }}
    [void]$toInstall.Add($u)
  }}
}}
if ($toInstall.Count -eq 0) {{
  Write-Output '{{"installed":0,"reboot":false,"msg":"Nenhuma atualização pendente encontrada."}}'
  exit 0
}}
$downloader = $session.CreateUpdateDownloader()
$downloader.Updates = $toInstall
$dlRes = $downloader.Download()
$dlCode = [int]$dlRes.ResultCode
if ($dlCode -ne 2 -and $dlCode -ne 3) {{
  $obj = [PSCustomObject]@{{
    installed = 0
    dlResultCode = $dlCode
    resultCode = $null
    reboot = $false
    msg = "Falha no download do Windows Update (DownloadResultCode=$dlCode, HResult=$($dlRes.HResult))."
  }}
  $obj | ConvertTo-Json -Compress
  exit 0
}}
$installer = $session.CreateUpdateInstaller()
$installer.Updates = $toInstall
$instRes = $installer.Install()
$instCode = [int]$instRes.ResultCode
$succeededCount = 0
try {{
  for ($i = 0; $i -lt $toInstall.Count; $i++) {{
    $uRes = $instRes.GetUpdateResult($i)
    $uCode = [int]$uRes.ResultCode
    if ($uCode -eq 2 -or $uCode -eq 3) {{
      $succeededCount++
    }}
  }}
}} catch {{
  if ($instCode -eq 2) {{
    $succeededCount = $toInstall.Count
  }}
}}
$obj = [PSCustomObject]@{{
  installed = $succeededCount
  dlResultCode = $dlCode
  resultCode = $instCode
  reboot = [bool]$instRes.RebootRequired
  msg = "Instalação concluída (DownloadResultCode=$dlCode, InstallResultCode=$instCode, Instalados=$succeededCount/$($toInstall.Count))."
}}
$obj | ConvertTo-Json -Compress
"#
    );

    let out = hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| format!("Falha ao executar instalador WUA: {e}"))?;

    if !out.status.success() {
        return Err(format!(
            "Erro no Windows Update Installer: {}",
            decode_windows_output(&out.stderr).trim()
        ));
    }

    let raw = decode_windows_output(&out.stdout).trim().to_string();
    let parsed = parse_wua_install_response(&raw)?;

    if let Some(m) = parsed.message {
        messages.push(m);
    }

    Ok(DriverInstallResult {
        restore_point_created: rp.created,
        restore_point_message: rp.message,
        backups_exported,
        installed_count: parsed.installed_count,
        reboot_required: parsed.reboot_required,
        messages,
    })
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedWuaInstall {
    installed_count: usize,
    reboot_required: bool,
    message: Option<String>,
}

fn wua_operation_result_label(code: i32) -> &'static str {
    match code {
        0 => "NotStarted",
        1 => "InProgress",
        2 => "Succeeded",
        3 => "SucceededWithErrors",
        4 => "Failed",
        5 => "Aborted",
        _ => "Unknown",
    }
}

fn parse_wua_install_response(raw: &str) -> Result<ParsedWuaInstall, String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawInst {
        installed: Option<usize>,
        dl_result_code: Option<i32>,
        result_code: Option<i32>,
        reboot: Option<bool>,
        msg: Option<String>,
    }

    let trimmed = raw.trim();
    let parsed: RawInst = serde_json::from_str(trimmed).map_err(|e| {
        format!("Falha ao interpretar resposta JSON do instalador WUA: {e} (saída: {trimmed})")
    })?;

    let installed_count = parsed.installed.unwrap_or(0);
    let reboot_required = parsed.reboot.unwrap_or(false);
    let detail = parsed.msg.clone().unwrap_or_default();

    if let Some(dl_code) = parsed.dl_result_code {
        if dl_code != 2 && dl_code != 3 {
            let label = wua_operation_result_label(dl_code);
            return Err(format!(
                "Download do Windows Update falhou (ResultCode={dl_code} {label}): {detail}"
            ));
        }
    }

    match parsed.result_code {
        None if parsed.dl_result_code.is_none() => Ok(ParsedWuaInstall {
            installed_count,
            reboot_required,
            message: parsed.msg,
        }),
        None => Err(format!(
            "Instalador WUA não retornou ResultCode após o download: {detail}"
        )),
        Some(2) => Ok(ParsedWuaInstall {
            installed_count,
            reboot_required,
            message: parsed.msg,
        }),
        Some(3) => {
            if installed_count > 0 {
                let msg = if detail.is_empty() {
                    format!(
                        "Instalação concluída com erros parciais (ResultCode=3 SucceededWithErrors, instalados={installed_count})."
                    )
                } else {
                    detail
                };
                Ok(ParsedWuaInstall {
                    installed_count,
                    reboot_required,
                    message: Some(msg),
                })
            } else {
                Err(format!(
                    "Instalação do Windows Update concluiu com erros e nenhum driver foi instalado (ResultCode=3 SucceededWithErrors): {detail}"
                ))
            }
        }
        Some(code) => {
            let label = wua_operation_result_label(code);
            Err(format!(
                "Instalação do Windows Update falhou (ResultCode={code} {label}, instalados={installed_count}): {detail}"
            ))
        }
    }
}

fn is_windows_update_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && [8, 13, 18, 23].iter().all(|&i| bytes[i] == b'-')
        && bytes.iter().enumerate().all(|(i, b)| {
            [8, 13, 18, 23].contains(&i) || b.is_ascii_hexdigit()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_wua_install_succeeded_code_2() {
        let raw = r#"{"installed":2,"dlResultCode":2,"resultCode":2,"reboot":true,"msg":"OK"}"#;
        let res = parse_wua_install_response(raw).expect("code 2 should succeed");
        assert_eq!(res.installed_count, 2);
        assert!(res.reboot_required);
        assert_eq!(res.message.as_deref(), Some("OK"));
    }

    #[test]
    fn parse_wua_install_succeeded_with_errors_partial_and_zero() {
        let partial = r#"{"installed":1,"dlResultCode":2,"resultCode":3,"reboot":false,"msg":"1/2 instalados"}"#;
        let res = parse_wua_install_response(partial).expect("partial install with code 3 should report actual count");
        assert_eq!(res.installed_count, 1);

        let none_installed = r#"{"installed":0,"dlResultCode":2,"resultCode":3,"reboot":false,"msg":"0/2 instalados"}"#;
        let err = parse_wua_install_response(none_installed).expect_err("0 installed on code 3 must fail");
        assert!(err.contains("ResultCode=3"));
    }

    #[test]
    fn parse_wua_install_download_failed_or_aborted() {
        let dl_failed = r#"{"installed":0,"dlResultCode":4,"resultCode":null,"reboot":false,"msg":"Download failed"}"#;
        let err = parse_wua_install_response(dl_failed).expect_err("dlResultCode 4 must fail");
        assert!(err.contains("ResultCode=4"));
        assert!(err.contains("Failed"));

        let dl_aborted = r#"{"installed":0,"dlResultCode":5,"resultCode":null,"reboot":false,"msg":"Download aborted"}"#;
        let err = parse_wua_install_response(dl_aborted).expect_err("dlResultCode 5 must fail");
        assert!(err.contains("ResultCode=5"));
        assert!(err.contains("Aborted"));
    }

    #[test]
    fn parse_wua_install_failed_or_aborted() {
        let failed = r#"{"installed":0,"dlResultCode":2,"resultCode":4,"reboot":false,"msg":"Install failed"}"#;
        let err = parse_wua_install_response(failed).expect_err("resultCode 4 must fail");
        assert!(err.contains("ResultCode=4"));
        assert!(err.contains("Failed"));

        let aborted = r#"{"installed":0,"dlResultCode":2,"resultCode":5,"reboot":false,"msg":"Install aborted"}"#;
        let err = parse_wua_install_response(aborted).expect_err("resultCode 5 must fail");
        assert!(err.contains("ResultCode=5"));
        assert!(err.contains("Aborted"));
    }

    #[test]
    fn parse_wua_install_no_pending_updates() {
        let raw = r#"{"installed":0,"reboot":false,"msg":"Nenhuma atualização pendente encontrada."}"#;
        let res = parse_wua_install_response(raw).expect("0 pending updates should succeed");
        assert_eq!(res.installed_count, 0);
        assert!(!res.reboot_required);
    }

    #[test]
    fn parse_wua_install_malformed_json_returns_err() {
        let err = parse_wua_install_response("not valid json {")
            .expect_err("malformed JSON must return Err");
        assert!(err.contains("JSON"));
    }
}
