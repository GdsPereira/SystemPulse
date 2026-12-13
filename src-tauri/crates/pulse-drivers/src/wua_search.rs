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

    let raw = decode_windows_output(&out.stdout);
    parse_wua_search_output(&raw, local_devices)
}

fn truncate_diagnostic(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn parse_wua_search_output(raw: &str, local_devices: &[PnpDeviceInfo]) -> WuaSearchOutcome {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" {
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

    let parsed: Vec<RawWua> = if trimmed.starts_with('[') {
        match serde_json::from_str::<Vec<RawWua>>(trimmed) {
            Ok(v) => v,
            Err(e) => {
                return WuaSearchOutcome::Unavailable {
                    reason: format!(
                        "Falha ao interpretar JSON de ofertas do Windows Update: {e} (trecho: {})",
                        truncate_diagnostic(trimmed, 160)
                    ),
                };
            }
        }
    } else if trimmed.starts_with('{') {
        match serde_json::from_str::<RawWua>(trimmed) {
            Ok(v) => vec![v],
            Err(e) => {
                return WuaSearchOutcome::Unavailable {
                    reason: format!(
                        "Falha ao interpretar JSON de oferta do Windows Update: {e} (trecho: {})",
                        truncate_diagnostic(trimmed, 160)
                    ),
                };
            }
        }
    } else {
        return WuaSearchOutcome::Unavailable {
            reason: format!(
                "Resposta inesperada (não-JSON) do Windows Update: {}",
                truncate_diagnostic(trimmed, 160)
            ),
        };
    };

    let updates = parsed
        .into_iter()
        .map(|r| {
            let hw = r.driver_hardware_id.unwrap_or_default();
            let norm_hw = normalize_hwid(&hw);
            let hardware_match = local_devices.iter().find(|d| {
                !norm_hw.is_empty()
                    && d.hardware_ids
                        .iter()
                        .any(|dh| normalize_hwid(dh) == norm_hw)
            });
            let compatible_match = local_devices.iter().find(|d| {
                !norm_hw.is_empty()
                    && d.compatible_ids
                        .iter()
                        .any(|dh| normalize_hwid(dh) == norm_hw)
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
                title: r
                    .title
                    .unwrap_or_else(|| "Atualização de driver do Windows Update".into()),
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
                    if m.driver_version.is_empty() {
                        None
                    } else {
                        Some(m.driver_version.clone())
                    }
                }),
                matched_device_driver_date: matched.and_then(|m| {
                    if m.driver_date.is_empty() {
                        None
                    } else {
                        Some(m.driver_date.clone())
                    }
                }),
                matched_hardware_id: matched.map(|_| hw.clone()),
                match_kind,
            }
        })
        .collect();

    WuaSearchOutcome::Ok { updates }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_wua_empty_and_null_return_ok_empty() {
        assert!(matches!(
            parse_wua_search_output("", &[]),
            WuaSearchOutcome::Ok { updates } if updates.is_empty()
        ));
        assert!(matches!(
            parse_wua_search_output("  null \r\n", &[]),
            WuaSearchOutcome::Ok { updates } if updates.is_empty()
        ));
    }

    #[test]
    fn parse_wua_valid_single_and_array() {
        let single = r#"{"UpdateId":"11111111-2222-3333-4444-555555555555","Title":"GPU Driver","DriverHardwareID":"PCI\\VEN_10DE&DEV_2684","MaxDownloadSize":1024}"#;
        match parse_wua_search_output(single, &[]) {
            WuaSearchOutcome::Ok { updates } => {
                assert_eq!(updates.len(), 1);
                assert_eq!(updates[0].title, "GPU Driver");
                assert_eq!(updates[0].max_download_bytes, 1024);
            }
            WuaSearchOutcome::Unavailable { reason } => panic!("unexpected error: {reason}"),
        }

        let arr = format!("[{single}]");
        match parse_wua_search_output(&arr, &[]) {
            WuaSearchOutcome::Ok { updates } => assert_eq!(updates.len(), 1),
            WuaSearchOutcome::Unavailable { reason } => panic!("unexpected error: {reason}"),
        }
    }

    #[test]
    fn parse_wua_malformed_json_array_returns_unavailable() {
        let outcome = parse_wua_search_output(r#"[{"UpdateId": "abc""#, &[]);
        match outcome {
            WuaSearchOutcome::Unavailable { reason } => {
                assert!(
                    reason.contains("JSON"),
                    "expected JSON diagnostic, got: {reason}"
                );
            }
            WuaSearchOutcome::Ok { .. } => panic!("malformed JSON array must not return Ok"),
        }
    }

    #[test]
    fn parse_wua_malformed_json_object_returns_unavailable() {
        let outcome =
            parse_wua_search_output(r#"{"UpdateId": 123, "MaxDownloadSize": "NaN"}"#, &[]);
        match outcome {
            WuaSearchOutcome::Unavailable { reason } => {
                assert!(
                    reason.contains("JSON"),
                    "expected JSON diagnostic, got: {reason}"
                );
            }
            WuaSearchOutcome::Ok { .. } => panic!("malformed JSON object must not return Ok"),
        }
    }

    #[test]
    fn parse_wua_non_json_stdout_returns_unavailable() {
        let outcome = parse_wua_search_output("WARNING: Windows Update service busy", &[]);
        match outcome {
            WuaSearchOutcome::Unavailable { reason } => {
                assert!(reason.contains("não-JSON"));
                assert!(reason.contains("WARNING"));
            }
            WuaSearchOutcome::Ok { .. } => panic!("non-JSON stdout must not return Ok"),
        }
    }
}
