use crate::pnp_inventory::{normalize_hwid, PnpDeviceInfo};
use pulse_common::{decode_windows_output, hidden_command};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WuaDriverUpdate {
    pub update_id: String,
    pub title: String,
    pub driver_class: String,
    pub driver_manufacturer: String,
    pub driver_provider: String,
    pub driver_model: String,
    pub driver_hardware_id: String,
    pub driver_ver_date: String,
    pub max_download_bytes: u64,
    pub matched_device_name: Option<String>,
    pub matched_inf_name: Option<String>,
    pub matched_device_driver_version: Option<String>,
    pub matched_device_driver_date: Option<String>,
    pub matched_hardware_id: Option<String>,
    pub match_kind: DriverMatchKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DriverMatchKind {
    HardwareId,
    CompatibleId,
    Unmatched,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum WuaSearchOutcome {
    Ok { updates: Vec<WuaDriverUpdate> },
    Unavailable { reason: String },
}

pub fn search_wua_driver_updates(local_devices: &[PnpDeviceInfo]) -> WuaSearchOutcome {
    let script = r#"
try {
  $session = New-Object -ComObject Microsoft.Update.Session
  $searcher = $session.CreateUpdateSearcher()
  $searcher.Online = $true
  $res = $searcher.Search("IsInstalled=0 and Type='Driver'")
  $items = @()
  foreach ($u in $res.Updates) {
    $items += [PSCustomObject]@{
      UpdateId = $u.Identity.UpdateID
      Title = $u.Title
      DriverClass = $u.DriverClass
      DriverManufacturer = $u.DriverManufacturer
      DriverProvider = $u.DriverProvider
      DriverModel = $u.DriverModel
      DriverHardwareID = $u.DriverHardwareID
      DriverVerDate = if ($u.DriverVerDate) { $u.DriverVerDate.ToString("yyyy-MM-dd") } else { "" }
      MaxDownloadSize = [int64]$u.MaxDownloadSize
    }
  }
  $items | ConvertTo-Json -Compress
} catch {
  Write-Error $_.Exception.Message
  exit 2
}
"#;

    let out = match hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            return WuaSearchOutcome::Unavailable {
                reason: format!("Falha ao acionar Windows Update Agent: {e}"),
            }
        }
    };

    if !out.status.success() {
        let err = decode_windows_output(&out.stderr).trim().to_string();
        return WuaSearchOutcome::Unavailable {
            reason: if err.is_empty() {
                "Windows Update offline ou indisponível neste ambiente.".into()
            } else {
                err
            },
        };
    }

    let raw = decode_windows_output(&out.stdout).trim().to_string();
    if raw.is_empty() || raw == "null" {
        return WuaSearchOutcome::Ok {
            updates: Vec::new(),
        };
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct RawWua {
        update_id: Option<String>,
        title: Option<String>,
        driver_class: Option<String>,
        driver_manufacturer: Option<String>,
        driver_provider: Option<String>,
        driver_model: Option<String>,
        driver_hardware_id: Option<String>,
        driver_ver_date: Option<String>,
        max_download_size: Option<u64>,
    }

    let parsed: Vec<RawWua> = if raw.starts_with('[') {
        serde_json::from_str(&raw).unwrap_or_default()
    } else if raw.starts_with('{') {
        serde_json::from_str::<RawWua>(&raw).into_iter().collect()
    } else {
        Vec::new()
    };

    let updates = parsed
        .into_iter()
        .map(|r| {
            let hw = r.driver_hardware_id.unwrap_or_default();
            let norm_hw = normalize_hwid(&hw);
            let hardware_match = local_devices.iter().find(|d| {
                !norm_hw.is_empty()
                    && d.hardware_ids.iter().any(|dh| normalize_hwid(dh) == norm_hw)
            });
            let compatible_match = local_devices.iter().find(|d| {
                !norm_hw.is_empty()
                    && d.compatible_ids.iter().any(|dh| normalize_hwid(dh) == norm_hw)
            });
            let (matched, match_kind) = if let Some(device) = hardware_match {
                (Some(device), DriverMatchKind::HardwareId)
            } else if let Some(device) = compatible_match {
                (Some(device), DriverMatchKind::CompatibleId)
            } else {
                (None, DriverMatchKind::Unmatched)
            };

            WuaDriverUpdate {
                update_id: r.update_id.unwrap_or_default(),
                title: r.title.unwrap_or_else(|| "Atualização de driver do Windows Update".into()),
                driver_class: r.driver_class.unwrap_or_default(),
                driver_manufacturer: r.driver_manufacturer.unwrap_or_default(),
                driver_provider: r.driver_provider.unwrap_or_default(),
                driver_model: r.driver_model.unwrap_or_default(),
                driver_hardware_id: hw.clone(),
                driver_ver_date: r.driver_ver_date.unwrap_or_default(),
                max_download_bytes: r.max_download_size.unwrap_or(0),
                matched_device_name: matched.map(|m| m.name.clone()),
                matched_inf_name: matched.and_then(|m| {
                    if m.is_oem_inf {
                        Some(m.inf_name.clone())
                    } else {
                        None
                    }
                }),
                matched_device_driver_version: matched.and_then(|m| {
                    if m.driver_version.is_empty() { None } else { Some(m.driver_version.clone()) }
                }),
                matched_device_driver_date: matched.and_then(|m| {
                    if m.driver_date.is_empty() { None } else { Some(m.driver_date.clone()) }
                }),
                matched_hardware_id: matched.map(|_| hw.clone()),
                match_kind,
            }
        })
        .collect();

    WuaSearchOutcome::Ok { updates }
}
