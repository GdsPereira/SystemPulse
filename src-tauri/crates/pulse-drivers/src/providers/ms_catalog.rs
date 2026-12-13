use crate::catalog_http::{validate_official_url, CatalogHttpClient};
use crate::hwid_matcher::{
    evaluate_candidate, normalize_driver_date, rank_hwid_match, DriverCandidateVerdict,
    HwidMatchRank,
};
use crate::pnp_inventory::{DeviceCategory, DriverStatus, PnpDeviceInfo};
use crate::providers::{DriverCandidate, DriverSourceTier, InstallKind};
use crate::system_identity::{OsArch, SystemIdentity};
use crate::trust::TrustStatus;
use std::collections::HashMap;

const MS_CATALOG_SEARCH_URL: &str = "https://www.catalog.update.microsoft.com/Search.aspx";
const MS_CATALOG_DOWNLOAD_DIALOG_URL: &str =
    "https://www.catalog.update.microsoft.com/DownloadDialog.aspx";
const MAX_DEVICES_PER_LIVE_SCAN: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsCatalogRow {
    pub update_id: String,
    pub title: String,
    pub products: String,
    pub classification: String,
    pub last_updated: String,
    pub version: String,
    pub size_bytes: Option<u64>,
}

/// Percent-encodes an HWID query string for `Search.aspx?q=...`.
pub fn encode_query_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

fn decode_html_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn strip_html_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_html_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parses human-readable sizes like `"12.5 MB"`, `"850 KB"`, `"1.1 GB"` into bytes.
pub fn parse_size_label(raw: &str) -> Option<u64> {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }
    let num_str = parts[0].replace(',', ".");
    let val = num_str.parse::<f64>().ok()?;
    let unit = parts.get(1).copied().unwrap_or("B").to_ascii_uppercase();
    let mult = match unit.as_str() {
        "B" | "BYTES" => 1.0,
        "KB" => 1024.0,
        "MB" => 1024.0 * 1024.0,
        "GB" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((val * mult).max(0.0) as u64)
}

fn extract_guid_from_row(row_html: &str) -> Option<String> {
    for marker in ["goToDetails(\"", "goToDetails('", "id=\""] {
        let mut cursor = 0;
        while let Some(idx) = row_html[cursor..].find(marker) {
            let start = cursor + idx + marker.len();
            let rest = &row_html[start..];
            let end = rest
                .find(|c: char| matches!(c, '"' | '\'' | '_' | ')'))
                .unwrap_or(0);
            if end == 36 {
                let candidate = &rest[..end];
                if is_guid(candidate) {
                    return Some(candidate.to_string());
                }
            }
            cursor = start;
        }
    }
    None
}

fn is_guid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && [8, 13, 18, 23].iter().all(|&i| b[i] == b'-')
        && b.iter()
            .enumerate()
            .all(|(i, ch)| [8, 13, 18, 23].contains(&i) || ch.is_ascii_hexdigit())
}

fn extract_td_cells(row_html: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let lower = row_html.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(td_start) = lower[pos..].find("<td") {
        let abs_start = pos + td_start;
        let Some(tag_close) = lower[abs_start..].find('>') else {
            break;
        };
        let content_start = abs_start + tag_close + 1;
        let Some(td_end) = lower[content_start..].find("</td>") else {
            break;
        };
        let raw_cell = &row_html[content_start..content_start + td_end];
        cells.push(strip_html_tags(raw_cell));
        pos = content_start + td_end + 5;
    }
    cells
}

/// Parses Microsoft Update Catalog `Search.aspx` HTML rows into structured [`MsCatalogRow`] entries.
pub fn parse_ms_catalog_search_html(html: &str) -> Vec<MsCatalogRow> {
    let mut rows = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut pos = 0;

    while let Some(tr_start) = lower[pos..].find("<tr") {
        let abs_start = pos + tr_start;
        let Some(tr_end_rel) = lower[abs_start..].find("</tr>") else {
            break;
        };
        let row_html = &html[abs_start..abs_start + tr_end_rel + 5];
        pos = abs_start + tr_end_rel + 5;

        let Some(update_id) = extract_guid_from_row(row_html) else {
            continue;
        };
        let cells = extract_td_cells(row_html);
        // Standard MS Catalog table columns:
        // [0] checkbox/empty (optional), Title, Products, Classification, Last Updated, Version, Size, Download
        // Find where Title starts (first non-empty cell).
        let first_non_empty = cells.iter().position(|c| !c.is_empty()).unwrap_or(0);
        if cells.len() < first_non_empty + 6 {
            continue;
        }
        let title = cells[first_non_empty].clone();
        let products = cells[first_non_empty + 1].clone();
        let classification = cells[first_non_empty + 2].clone();
        let last_updated = cells[first_non_empty + 3].clone();
        let version = cells[first_non_empty + 4].clone();
        let size_bytes = parse_size_label(&cells[first_non_empty + 5]);

        if title.is_empty() {
            continue;
        }

        rows.push(MsCatalogRow {
            update_id,
            title,
            products,
            classification,
            last_updated,
            version,
            size_bytes,
        });
    }

    rows
}

/// Extracts strictly allowlisted HTTPS `.cab` download URLs from Microsoft Update Catalog's
/// `DownloadDialog.aspx` JavaScript response. Any HTTP or non-allowlisted URL is rejected.
pub fn parse_download_dialog_cab_urls(html: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut cursor = 0;

    while let Some(idx) = html[cursor..].find("https://") {
        let start = cursor + idx;
        let rest = &html[start..];
        let end = rest
            .find(|c: char| matches!(c, '\'' | '"' | '<' | '>' | ' ' | '\r' | '\n' | ';' | ')'))
            .unwrap_or(rest.len());
        let raw_url = &rest[..end];
        if raw_url.to_ascii_lowercase().ends_with(".cab") && validate_official_url(raw_url).is_ok()
        {
            if !urls.iter().any(|u: &String| u == raw_url) {
                urls.push(raw_url.to_string());
            }
        }
        cursor = start + end.max(8);
    }

    urls
}

fn infer_arch_from_metadata(title: &str, products: &str, host_arch: OsArch) -> OsArch {
    let combined = format!("{title} {products}").to_ascii_lowercase();
    if combined.contains("arm64") {
        OsArch::Arm64
    } else if combined.contains("x86") && !combined.contains("x64") && !combined.contains("amd64") {
        OsArch::X86
    } else if combined.contains("x64") || combined.contains("amd64") || combined.contains("64-bit")
    {
        OsArch::X64
    } else {
        host_arch
    }
}

/// Builds verified [`DriverCandidate`] entries from parsed Microsoft Update Catalog rows.
pub fn build_ms_catalog_candidates(
    device: &PnpDeviceInfo,
    queried_hwid: &str,
    rows: &[MsCatalogRow],
    cab_urls_by_update_id: &HashMap<String, String>,
    identity: &SystemIdentity,
) -> Vec<DriverCandidate> {
    let match_rank = rank_hwid_match(&device.hardware_ids, &device.compatible_ids, queried_hwid);
    if match_rank == HwidMatchRank::NoMatch {
        return Vec::new();
    }

    let primary_hwid = device
        .hardware_ids
        .first()
        .cloned()
        .unwrap_or_else(|| queried_hwid.to_string());

    let mut candidates = Vec::new();
    for row in rows {
        let Some(cab_url) = cab_urls_by_update_id.get(&row.update_id) else {
            continue;
        };
        if validate_official_url(cab_url).is_err() {
            continue;
        }

        let cand_arch = infer_arch_from_metadata(&row.title, &row.products, identity.os_arch);
        let norm_date =
            normalize_driver_date(&row.last_updated).unwrap_or_else(|| row.last_updated.clone());
        let verdict = evaluate_candidate(
            &device.driver_version,
            &device.driver_date,
            identity.os_arch,
            &row.version,
            &norm_date,
            cand_arch,
        );
        if verdict == DriverCandidateVerdict::IncompatibleArch {
            continue;
        }

        candidates.push(DriverCandidate {
            id: format!("mscat_{}", row.update_id),
            device_name: device.name.clone(),
            device_hwid: primary_hwid.clone(),
            matched_hwid: queried_hwid.to_string(),
            match_rank,
            source_tier: DriverSourceTier::MicrosoftCatalog,
            source_label: "Microsoft Update Catalog".to_string(),
            installed_version: device.driver_version.clone(),
            candidate_version: row.version.clone(),
            candidate_date: norm_date,
            download_url: cab_url.clone(),
            expected_sha256: None,
            size_bytes: row.size_bytes,
            changelog_url: Some(format!(
                "https://www.catalog.update.microsoft.com/ScopedViewInline.aspx?updateid={}",
                row.update_id
            )),
            install_kind: InstallKind::InfCab,
            trust_status: TrustStatus::Unsigned, // Verified after download via WinVerifyTrust
            verdict,
        });
    }

    candidates
}

fn select_priority_devices(devices: &[PnpDeviceInfo]) -> Vec<&PnpDeviceInfo> {
    let mut prioritized: Vec<&PnpDeviceInfo> = devices
        .iter()
        .filter(|d| {
            d.hardware_ids.iter().any(|h| {
                let u = h.to_ascii_uppercase();
                u.starts_with("PCI\\") || u.starts_with("USB\\") || u.starts_with("HDAUDIO\\")
            })
        })
        .collect();

    prioritized.sort_by_key(|d| {
        let status_prio = match d.status {
            DriverStatus::Problem => 0,
            DriverStatus::GenericInbox => 1,
            DriverStatus::UpdateAvailable => 2,
            DriverStatus::Healthy => 3,
        };
        let cat_prio = match d.category {
            DeviceCategory::Gpu => 0,
            DeviceCategory::Network => 1,
            DeviceCategory::Audio => 2,
            DeviceCategory::StorageChipset => 3,
            DeviceCategory::UsbPeripheral => 4,
            DeviceCategory::Other => 5,
        };
        (status_prio, cat_prio)
    });

    prioritized.truncate(MAX_DEVICES_PER_LIVE_SCAN);
    prioritized
}

/// Queries Microsoft Update Catalog online for priority local PnP devices.
pub async fn search_ms_catalog(
    client: &CatalogHttpClient,
    devices: &[PnpDeviceInfo],
    identity: &SystemIdentity,
) -> (Vec<DriverCandidate>, Vec<String>) {
    let mut candidates = Vec::new();
    let mut warnings = Vec::new();

    for dev in select_priority_devices(devices) {
        let Some(query_hwid) = dev.hardware_ids.first() else {
            continue;
        };
        let search_url = format!(
            "{MS_CATALOG_SEARCH_URL}?q={}",
            encode_query_component(query_hwid)
        );
        let html = match client.get_text(&search_url).await {
            Ok(body) => body,
            Err(e) => {
                warnings.push(format!(
                    "Microsoft Update Catalog indisponível para '{}': {e}",
                    dev.name
                ));
                break; // Avoid spamming failing network requests when offline
            }
        };

        let rows = parse_ms_catalog_search_html(&html);
        if rows.is_empty() {
            continue;
        }

        // Resolve .cab URL for the top 2 rows to keep requests lean.
        let mut cab_map = HashMap::new();
        for row in rows.iter().take(2) {
            let payload = format!(
                r#"[{{"size":0,"languages":"","uidInfo":"{}","updateID":"{}"}}]"#,
                row.update_id, row.update_id
            );
            if let Ok(dialog_html) = client
                .post_form_text(MS_CATALOG_DOWNLOAD_DIALOG_URL, &[("updateIDs", &payload)])
                .await
            {
                if let Some(first_cab) = parse_download_dialog_cab_urls(&dialog_html).into_iter().next() {
                    cab_map.insert(row.update_id.clone(), first_cab);
                }
            }
        }

        candidates.extend(build_ms_catalog_candidates(
            dev,
            query_hwid,
            &rows,
            &cab_map,
            identity,
        ));
    }

    (candidates, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system_identity::OemVendor;

    const SAMPLE_SEARCH_HTML: &str = r#"
    <table id="ctl00_catalogBody_updateMatches">
      <tr id="row1">
        <td><a id="11111111-2222-3333-4444-555555555555_link" onclick='goToDetails("11111111-2222-3333-4444-555555555555")'>NVIDIA - Display - 32.0.15.6636</a></td>
        <td>Windows 11 Client, version 22H2 and later, x64</td>
        <td>Drivers (Display)</td>
        <td>12/05/2024</td>
        <td>32.0.15.6636</td>
        <td>712.5 MB</td>
        <td><input type="button" value="Download" /></td>
      </tr>
      <tr id="row2">
        <td><a id="aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee_link" onclick='goToDetails("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")'>NVIDIA - Display - 32.0.15.6636 ARM64</a></td>
        <td>Windows 11 ARM64</td>
        <td>Drivers (Display)</td>
        <td>12/05/2024</td>
        <td>32.0.15.6636</td>
        <td>500 MB</td>
        <td><input type="button" value="Download" /></td>
      </tr>
    </table>
    "#;

    const SAMPLE_DOWNLOAD_DIALOG_HTML: &str = r#"
    <script type="text/javascript">
      var downloadInformation = new Array();
      downloadInformation[0] = new Object();
      downloadInformation[0].files = new Array();
      downloadInformation[0].files[0] = new Object();
      downloadInformation[0].files[0].url = 'https://catalog.s.download.windowsupdate.com/d/msdownload/update/driver/drvs/2024/12/nvidia_32.0.15.6636.cab';
      downloadInformation[0].files[1] = new Object();
      downloadInformation[0].files[1].url = 'http://catalog.s.download.windowsupdate.com/insecure.cab';
      downloadInformation[0].files[2] = new Object();
      downloadInformation[0].files[2].url = 'https://evil-mirror.example/malware.cab';
    </script>
    "#;

    fn sample_identity() -> SystemIdentity {
        SystemIdentity {
            manufacturer: "Dell Inc.".into(),
            product_name: "XPS 15".into(),
            system_sku: None,
            baseboard_product: None,
            oem_vendor: OemVendor::Dell,
            os_arch: OsArch::X64,
            os_major: 10,
            os_minor: 0,
            os_build: 22631,
            os_ubr: Some(4000),
            os_product_name: "Windows 11 Pro".into(),
        }
    }

    fn sample_device() -> PnpDeviceInfo {
        PnpDeviceInfo {
            id: "pnp_1".into(),
            name: "NVIDIA GeForce RTX 4070".into(),
            manufacturer: "NVIDIA".into(),
            class_name: "Display".into(),
            category: DeviceCategory::Gpu,
            hardware_ids: vec![
                "PCI\\VEN_10DE&DEV_2786&SUBSYS_12341043&REV_A1".into(),
                "PCI\\VEN_10DE&DEV_2786".into(),
            ],
            compatible_ids: vec!["PCI\\CC_030000".into()],
            driver_version: "31.0.15.5186".into(),
            driver_date: "03-01-2024".into(),
            provider_name: "NVIDIA".into(),
            inf_name: "oem12.inf".into(),
            is_oem_inf: true,
            problem_code: None,
            status: DriverStatus::Healthy,
        }
    }

    #[test]
    fn parses_ms_catalog_html_and_download_dialog_strictly() {
        let rows = parse_ms_catalog_search_html(SAMPLE_SEARCH_HTML);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].update_id, "11111111-2222-3333-4444-555555555555");
        assert_eq!(rows[0].version, "32.0.15.6636");
        assert_eq!(rows[0].last_updated, "12/05/2024");
        assert!(rows[0].size_bytes.unwrap() > 700 * 1024 * 1024);

        let cab_urls = parse_download_dialog_cab_urls(SAMPLE_DOWNLOAD_DIALOG_HTML);
        assert_eq!(cab_urls.len(), 1, "HTTP and non-allowlisted .cab URLs must be rejected");
        assert_eq!(
            cab_urls[0],
            "https://catalog.s.download.windowsupdate.com/d/msdownload/update/driver/drvs/2024/12/nvidia_32.0.15.6636.cab"
        );

        let mut map = HashMap::new();
        map.insert(rows[0].update_id.clone(), cab_urls[0].clone());
        map.insert(rows[1].update_id.clone(), cab_urls[0].clone());

        let cands = build_ms_catalog_candidates(
            &sample_device(),
            "PCI\\VEN_10DE&DEV_2786&SUBSYS_12341043&REV_A1",
            &rows,
            &map,
            &sample_identity(),
        );
        assert_eq!(cands.len(), 1, "ARM64 row must be filtered out on X64 host");
        assert_eq!(cands[0].verdict, DriverCandidateVerdict::Upgrade);
        assert_eq!(cands[0].match_rank, HwidMatchRank::ExactSubsysRev);
        assert_eq!(cands[0].install_kind, InstallKind::InfCab);
        assert_eq!(cands[0].source_tier, DriverSourceTier::MicrosoftCatalog);
    }
}
