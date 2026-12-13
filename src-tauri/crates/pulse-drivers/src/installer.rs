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
$installer = $session.CreateUpdateInstaller()
$installer.Updates = $toInstall
$instRes = $installer.Install()
$obj = [PSCustomObject]@{{
  installed = $toInstall.Count
  resultCode = [int]$instRes.ResultCode
  reboot = [bool]$instRes.RebootRequired
  msg = "Instalação concluída (ResultCode=$($instRes.ResultCode))."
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
    #[derive(Deserialize)]
    struct RawInst {
        installed: Option<usize>,
        reboot: Option<bool>,
        msg: Option<String>,
    }
    let parsed: RawInst = serde_json::from_str(&raw).unwrap_or(RawInst {
        installed: Some(0),
        reboot: Some(false),
        msg: Some(raw),
    });

    if let Some(m) = parsed.msg {
        messages.push(m);
    }

    Ok(DriverInstallResult {
        restore_point_created: rp.created,
        restore_point_message: rp.message,
        backups_exported,
        installed_count: parsed.installed.unwrap_or(0),
        reboot_required: parsed.reboot.unwrap_or(false),
        messages,
    })
}

fn is_windows_update_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && [8, 13, 18, 23].iter().all(|&i| bytes[i] == b'-')
        && bytes.iter().enumerate().all(|(i, b)| {
            [8, 13, 18, 23].contains(&i) || b.is_ascii_hexdigit()
        })
}
