use crate::catalog_http::{validate_official_url, CatalogHttpClient};
use crate::hwid_matcher::{
    evaluate_candidate, normalize_driver_date, parse_hwid, rank_hwid_match, DriverCandidateVerdict,
    HwidMatchRank,
};
use crate::pnp_inventory::{DeviceCategory, PnpDeviceInfo};
use crate::providers::ms_catalog::parse_size_label;
use crate::providers::{DriverCandidate, DriverSourceTier, InstallKind};
use crate::system_identity::{OsArch, SystemIdentity};
use crate::trust::TrustStatus;
use serde::Deserialize;

pub const NVIDIA_PORTAL_URL: &str = "https://www.nvidia.com/Download/index.aspx";
pub const AMD_PORTAL_URL: &str = "https://www.amd.com/en/support";
pub const INTEL_PORTAL_URL: &str = "https://www.intel.com/content/www/us/en/support/detect.html";

const NVIDIA_AJAX_LOOKUP_URL: &str =
    "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&pfid=990&osID=135&languageCode=1033&isWHQL=1&dch=1&sort1=0&numberOfResults=1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiliconVendor {
    Nvidia,
    Amd,
    Intel,
}

impl SiliconVendor {
    pub fn from_pci_vendor_id(ven: &str) -> Option<Self> {
        match ven.trim().to_ascii_uppercase().as_str() {
            "10DE" => Some(Self::Nvidia),
            "1002" => Some(Self::Amd),
            "8086" => Some(Self::Intel),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Nvidia => "NVIDIA Official",
            Self::Amd => "AMD Official",
            Self::Intel => "Intel Official",
        }
    }

    pub fn portal_url(self) -> &'static str {
        match self {
            Self::Nvidia => NVIDIA_PORTAL_URL,
            Self::Amd => AMD_PORTAL_URL,
            Self::Intel => INTEL_PORTAL_URL,
        }
    }
}

/// Identifies the silicon vendor (`VEN_10DE`, `VEN_1002`, `VEN_8086`) from a PnP device's HWIDs.
pub fn detect_device_silicon_vendor(device: &PnpDeviceInfo) -> Option<(SiliconVendor, String)> {
    for hwid in &device.hardware_ids {
        if let Some(parsed) = parse_hwid(hwid) {
            if let Some(ven) = parsed.vendor_id.as_deref() {
                if let Some(sv) = SiliconVendor::from_pci_vendor_id(ven) {
                    return Some((sv, parsed.raw_normalized));
                }
            }
        }
    }
    None
}

/// Parses NVIDIA's official `AjaxDriverService.php` JSON response into a [`DriverCandidate`].
pub fn parse_nvidia_ajax_json(
    json: &str,
    device: &PnpDeviceInfo,
    identity: &SystemIdentity,
) -> Option<DriverCandidate> {
    #[derive(Deserialize)]
    struct Root {
        #[serde(rename = "IDS")]
        ids: Option<Vec<IdWrapper>>,
    }
    #[derive(Deserialize)]
    struct IdWrapper {
        #[serde(rename = "downloadInfo")]
        download_info: Option<DownloadInfo>,
    }
    #[derive(Deserialize)]
    struct DownloadInfo {
        #[serde(rename = "Version")]
        version: Option<String>,
        #[serde(rename = "ReleaseDateTime")]
        release_date: Option<String>,
        #[serde(rename = "DownloadURL")]
        download_url: Option<String>,
        #[serde(rename = "DownloadURLFileSize")]
        file_size: Option<String>,
        #[serde(rename = "DetailsURL")]
        details_url: Option<String>,
    }

    let root: Root = serde_json::from_str(json).ok()?;
    let info = root.ids?.into_iter().next()?.download_info?;
    let url = info.download_url?;
    validate_official_url(&url).ok()?;

    let version = info.version.unwrap_or_default();
    let date_raw = info.release_date.unwrap_or_default();
    let date_only = date_raw.split_whitespace().next().unwrap_or(&date_raw);
    let norm_date = normalize_driver_date(date_only).unwrap_or_else(|| date_only.to_string());
    let size_bytes = info.file_size.as_deref().and_then(parse_size_label);
    let changelog_url = info
        .details_url
        .filter(|u| validate_official_url(u).is_ok())
        .or_else(|| Some(NVIDIA_PORTAL_URL.to_string()));

    let primary_hwid = device.hardware_ids.first().cloned().unwrap_or_default();
    let verdict = evaluate_candidate(
        &device.driver_version,
        &device.driver_date,
        identity.os_arch,
        &version,
        &norm_date,
        OsArch::X64,
    );
    if verdict == DriverCandidateVerdict::IncompatibleArch {
        return None;
    }

    Some(DriverCandidate {
        id: format!("nvidia_{version}"),
        device_name: device.name.clone(),
        device_hwid: primary_hwid.clone(),
        matched_hwid: primary_hwid,
        match_rank: HwidMatchRank::VendorDevice,
        source_tier: DriverSourceTier::SiliconVendor,
        source_label: SiliconVendor::Nvidia.label().to_string(),
        installed_version: device.driver_version.clone(),
        candidate_version: version,
        candidate_date: norm_date,
        download_url: url,
        expected_sha256: None,
        size_bytes,
        changelog_url,
        install_kind: InstallKind::VerifiedInstaller,
        trust_status: TrustStatus::Unsigned,
        verdict,
    })
}

#[derive(Debug, Deserialize)]
struct VendorFeedPayload {
    drivers: Vec<VendorFeedEntry>,
}

#[derive(Debug, Deserialize)]
struct VendorFeedEntry {
    id: String,
    version: String,
    release_date: String,
    download_url: String,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    size_bytes: Option<u64>,
    #[serde(default)]
    release_notes_url: Option<String>,
    #[serde(default)]
    hardware_ids: Vec<String>,
}

/// Parses an official AMD driver feed JSON payload for a matching `VEN_1002` device.
pub fn parse_amd_feed_json(
    json: &str,
    device: &PnpDeviceInfo,
    identity: &SystemIdentity,
) -> Option<DriverCandidate> {
    parse_generic_silicon_feed(json, device, identity, SiliconVendor::Amd)
}

/// Parses an official Intel DSA / download feed JSON payload for a matching `VEN_8086` device.
pub fn parse_intel_dsa_json(
    json: &str,
    device: &PnpDeviceInfo,
    identity: &SystemIdentity,
) -> Option<DriverCandidate> {
    parse_generic_silicon_feed(json, device, identity, SiliconVendor::Intel)
}

fn parse_generic_silicon_feed(
    json: &str,
    device: &PnpDeviceInfo,
    identity: &SystemIdentity,
    vendor: SiliconVendor,
) -> Option<DriverCandidate> {
    let payload: VendorFeedPayload = serde_json::from_str(json).ok()?;
    let primary_hwid = device.hardware_ids.first().cloned().unwrap_or_default();

    for entry in payload.drivers {
        if validate_official_url(&entry.download_url).is_err() {
            continue;
        }
        let mut best_rank = HwidMatchRank::NoMatch;
        let mut matched_hwid = primary_hwid.clone();
        for ch in &entry.hardware_ids {
            let r = rank_hwid_match(&device.hardware_ids, &device.compatible_ids, ch);
            if r > best_rank {
                best_rank = r;
                matched_hwid = ch.clone();
            }
        }
        if best_rank == HwidMatchRank::NoMatch {
            continue;
        }

        let norm_date = normalize_driver_date(&entry.release_date)
            .unwrap_or_else(|| entry.release_date.clone());
        let verdict = evaluate_candidate(
            &device.driver_version,
            &device.driver_date,
            identity.os_arch,
            &entry.version,
            &norm_date,
            identity.os_arch,
        );
        if verdict == DriverCandidateVerdict::IncompatibleArch {
            continue;
        }

        let changelog_url = entry
            .release_notes_url
            .filter(|u| validate_official_url(u).is_ok())
            .or_else(|| Some(vendor.portal_url().to_string()));

        return Some(DriverCandidate {
            id: format!(
                "{}_{}",
                vendor.label().to_ascii_lowercase().replace(' ', "_"),
                entry.id
            ),
            device_name: device.name.clone(),
            device_hwid: primary_hwid,
            matched_hwid,
            match_rank: best_rank,
            source_tier: DriverSourceTier::SiliconVendor,
            source_label: vendor.label().to_string(),
            installed_version: device.driver_version.clone(),
            candidate_version: entry.version,
            candidate_date: norm_date,
            download_url: entry.download_url,
            expected_sha256: entry.sha256,
            size_bytes: entry.size_bytes,
            changelog_url,
            install_kind: InstallKind::VerifiedInstaller,
            trust_status: TrustStatus::Unsigned,
            verdict,
        });
    }

    None
}

/// Builds a safe official-portal fallback candidate when offline or when a vendor does not
/// expose a direct unauthenticated binary package for the specific HWID.
pub fn build_official_portal_fallback(
    device: &PnpDeviceInfo,
    vendor: SiliconVendor,
    matched_hwid: &str,
) -> DriverCandidate {
    DriverCandidate {
        id: format!(
            "portal_{}_{}",
            vendor.label().to_ascii_lowercase().replace(' ', "_"),
            device.id
        ),
        device_name: device.name.clone(),
        device_hwid: device
            .hardware_ids
            .first()
            .cloned()
            .unwrap_or_else(|| matched_hwid.to_string()),
        matched_hwid: matched_hwid.to_string(),
        match_rank: HwidMatchRank::VendorDevice,
        source_tier: DriverSourceTier::SiliconVendor,
        source_label: format!("{} (Portal Oficial)", vendor.label()),
        installed_version: device.driver_version.clone(),
        candidate_version: device.driver_version.clone(),
        candidate_date: device.driver_date.clone(),
        download_url: vendor.portal_url().to_string(),
        expected_sha256: None,
        size_bytes: None,
        changelog_url: Some(vendor.portal_url().to_string()),
        install_kind: InstallKind::OfficialPortal,
        trust_status: TrustStatus::Verified,
        verdict: DriverCandidateVerdict::Same,
    }
}

/// Queries Tier 3 Silicon Vendors (NVIDIA `VEN_10DE`, AMD `VEN_1002`, Intel `VEN_8086`)
/// for detected GPUs/key silicon devices, falling back gracefully to official vendor portals.
pub async fn search_silicon_vendors(
    client: Option<&CatalogHttpClient>,
    devices: &[PnpDeviceInfo],
    identity: &SystemIdentity,
    include_online: bool,
) -> (Vec<DriverCandidate>, Vec<String>, Vec<String>) {
    let mut candidates = Vec::new();
    let mut sources = Vec::new();
    let mut warnings = Vec::new();

    for dev in devices {
        // Focus silicon vendor lookups on GPUs and primary network/chipset devices to avoid noise.
        if !matches!(
            dev.category,
            DeviceCategory::Gpu | DeviceCategory::Network | DeviceCategory::StorageChipset
        ) {
            continue;
        }
        let Some((vendor, matched_hwid)) = detect_device_silicon_vendor(dev) else {
            continue;
        };

        let label = vendor.label().to_string();
        if !sources.contains(&label) {
            sources.push(label);
        }

        let mut found_direct = false;
        if include_online {
            if let Some(http) = client {
                if vendor == SiliconVendor::Nvidia && dev.category == DeviceCategory::Gpu {
                    match http.get_text(NVIDIA_AJAX_LOOKUP_URL).await {
                        Ok(json) => {
                            if let Some(cand) = parse_nvidia_ajax_json(&json, dev, identity) {
                                candidates.push(cand);
                                found_direct = true;
                            }
                        }
                        Err(e) => {
                            warnings.push(format!(
                                "Consulta online NVIDIA indisponível; usando portal oficial ({e})."
                            ));
                        }
                    }
                }
            }
        }

        if !found_direct && dev.category == DeviceCategory::Gpu {
            candidates.push(build_official_portal_fallback(dev, vendor, &matched_hwid));
        }
    }

    (candidates, sources, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pnp_inventory::DriverStatus;
    use crate::system_identity::OemVendor;

    fn sample_identity() -> SystemIdentity {
        SystemIdentity {
            manufacturer: "ASUS".into(),
            product_name: "ROG".into(),
            system_sku: None,
            baseboard_product: None,
            oem_vendor: OemVendor::Asus,
            os_arch: OsArch::X64,
            os_major: 10,
            os_minor: 0,
            os_build: 22631,
            os_ubr: None,
            os_product_name: "Windows 11 Pro".into(),
        }
    }

    fn make_gpu(name: &str, hwid: &str, ver: &str) -> PnpDeviceInfo {
        PnpDeviceInfo {
            id: "gpu_0".into(),
            name: name.into(),
            manufacturer: name.into(),
            class_name: "Display".into(),
            category: DeviceCategory::Gpu,
            hardware_ids: vec![hwid.into()],
            compatible_ids: vec![],
            driver_version: ver.into(),
            driver_date: "2024-01-01".into(),
            provider_name: name.into(),
            inf_name: "oem1.inf".into(),
            is_oem_inf: true,
            problem_code: None,
            status: DriverStatus::Healthy,
        }
    }

    #[test]
    fn parses_nvidia_amd_and_intel_offline_fixtures() {
        let id = sample_identity();

        let nv_dev = make_gpu(
            "NVIDIA GeForce RTX 4080",
            "PCI\\VEN_10DE&DEV_2704",
            "551.86",
        );
        let nv_json = r#"{
            "Success": "1",
            "IDS": [{
                "downloadInfo": {
                    "Version": "566.36",
                    "ReleaseDateTime": "2024-12-05 00:00:00",
                    "DownloadURL": "https://us.download.nvidia.com/Windows/566.36/566.36-desktop-win10-win11-64bit-international-dch-whql.exe",
                    "DownloadURLFileSize": "720.4 MB",
                    "DetailsURL": "https://www.nvidia.com/Download/driverResults.aspx/237719/en-us/"
                }
            }]
        }"#;
        let nv_cand =
            parse_nvidia_ajax_json(nv_json, &nv_dev, &id).expect("NVIDIA fixture should parse");
        assert_eq!(nv_cand.candidate_version, "566.36");
        assert_eq!(nv_cand.verdict, DriverCandidateVerdict::Upgrade);
        assert_eq!(nv_cand.install_kind, InstallKind::VerifiedInstaller);

        let amd_dev = make_gpu(
            "AMD Radeon RX 7900 XTX",
            "PCI\\VEN_1002&DEV_744C",
            "31.0.24002.92",
        );
        let amd_json = r#"{
            "drivers": [{
                "id": "adrenalin_24_12_1",
                "version": "32.0.12033.1030",
                "release_date": "2024-12-05",
                "download_url": "https://drivers.amd.com/drivers/whql-amd-software-adrenalin-edition-24.12.1-win10-win11.exe",
                "sha256": "1111111111111111111111111111111111111111111111111111111111111111",
                "size_bytes": 750000000,
                "hardware_ids": ["PCI\\VEN_1002&DEV_744C"]
            }]
        }"#;
        let amd_cand =
            parse_amd_feed_json(amd_json, &amd_dev, &id).expect("AMD fixture should parse");
        assert_eq!(amd_cand.source_label, "AMD Official");
        assert_eq!(amd_cand.verdict, DriverCandidateVerdict::Upgrade);

        let intel_dev = make_gpu(
            "Intel(R) Arc(TM) A770 Graphics",
            "PCI\\VEN_8086&DEV_56A0",
            "31.0.101.5522",
        );
        let intel_json = r#"{
            "drivers": [{
                "id": "arc_101_6257",
                "version": "32.0.101.6257",
                "release_date": "2024-12-10",
                "download_url": "https://downloadmirror.intel.com/842510/gfx_win_101.6257.exe",
                "hardware_ids": ["PCI\\VEN_8086&DEV_56A0"]
            }]
        }"#;
        let intel_cand =
            parse_intel_dsa_json(intel_json, &intel_dev, &id).expect("Intel fixture should parse");
        assert_eq!(intel_cand.source_label, "Intel Official");
        assert_eq!(intel_cand.verdict, DriverCandidateVerdict::Upgrade);
    }

    #[test]
    fn offline_fallback_emits_allowlisted_official_portal() {
        let amd_dev = make_gpu(
            "AMD Radeon RX 7800 XT",
            "PCI\\VEN_1002&DEV_747E",
            "31.0.24002.92",
        );
        let fallback =
            build_official_portal_fallback(&amd_dev, SiliconVendor::Amd, "PCI\\VEN_1002&DEV_747E");
        assert_eq!(fallback.install_kind, InstallKind::OfficialPortal);
        assert!(validate_official_url(&fallback.download_url).is_ok());
    }
}
