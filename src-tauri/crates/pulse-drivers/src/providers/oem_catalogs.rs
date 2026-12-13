use crate::catalog_http::{validate_official_url, CatalogHttpClient};
use crate::hwid_matcher::{
    evaluate_candidate, normalize_driver_date, rank_hwid_match, DriverCandidateVerdict,
    HwidMatchRank,
};
use crate::pnp_inventory::PnpDeviceInfo;
use crate::providers::{DriverCandidate, DriverSourceTier, InstallKind};
use crate::system_identity::{OemVendor, OsArch, SystemIdentity};
use crate::trust::TrustStatus;

const DELL_CATALOG_BASE: &str = "https://downloads.dell.com/";
const LENOVO_CATALOG_BASE: &str = "https://download.lenovo.com/catalog/";
const HP_CATALOG_BASE: &str = "https://ftp.hp.com/pub/caps-softpaq/cmit/softpaq/";

fn extract_attr(tag: &str, attr_name: &str) -> Option<String> {
    let double_pat = format!("{attr_name}=\"");
    if let Some(idx) = tag.find(&double_pat) {
        let rest = &tag[idx + double_pat.len()..];
        let end = rest.find('"')?;
        return Some(rest[..end].trim().to_string());
    }
    let single_pat = format!("{attr_name}='");
    if let Some(idx) = tag.find(&single_pat) {
        let rest = &tag[idx + single_pat.len()..];
        let end = rest.find('\'')?;
        return Some(rest[..end].trim().to_string());
    }
    None
}

fn extract_tag_text(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start_idx = block.find(&open)?;
    let after_open = &block[start_idx + open.len()..];
    let gt_idx = after_open.find('>')?;
    let content_start = &after_open[gt_idx + 1..];
    let end_idx = content_start.find(&close)?;
    let text = content_start[..end_idx].trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn extract_all_blocks<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(rel_start) = xml[pos..].find(&open) {
        let abs_start = pos + rel_start;
        let Some(rel_end) = xml[abs_start..].find(&close) else {
            break;
        };
        let abs_end = abs_start + rel_end + close.len();
        out.push(&xml[abs_start..abs_end]);
        pos = abs_end;
    }
    out
}

fn extract_all_tag_texts(block: &str, tag: &str) -> Vec<String> {
    extract_all_blocks(block, tag)
        .into_iter()
        .filter_map(|b| extract_tag_text(b, tag))
        .collect()
}

fn find_best_device_match<'a>(
    devices: &'a [PnpDeviceInfo],
    candidate_hwids: &[String],
) -> Option<(&'a PnpDeviceInfo, String, HwidMatchRank)> {
    let mut best: Option<(&PnpDeviceInfo, String, HwidMatchRank)> = None;
    for dev in devices {
        for ch in candidate_hwids {
            let rank = rank_hwid_match(&dev.hardware_ids, &dev.compatible_ids, ch);
            if rank == HwidMatchRank::NoMatch {
                continue;
            }
            let replace = match &best {
                Some((_, _, best_rank)) => rank > *best_rank,
                None => true,
            };
            if replace {
                best = Some((dev, ch.clone(), rank));
            }
        }
    }
    best
}

fn infer_install_kind(url: &str) -> InstallKind {
    if url.to_ascii_lowercase().ends_with(".cab") {
        InstallKind::InfCab
    } else {
        InstallKind::VerifiedInstaller
    }
}

/// Parses Dell `CatalogPC` XML `<SoftwareComponent>` entries and matches them against local devices.
pub fn parse_dell_catalog_xml(
    xml: &str,
    devices: &[PnpDeviceInfo],
    identity: &SystemIdentity,
) -> Vec<DriverCandidate> {
    let mut candidates = Vec::new();

    for (idx, block) in extract_all_blocks(xml, "SoftwareComponent")
        .into_iter()
        .enumerate()
    {
        let header_end = block.find('>').unwrap_or(block.len());
        let header = &block[..header_end];

        let Some(rel_path) = extract_attr(header, "path") else {
            continue;
        };
        let version = extract_attr(header, "vendorVersion")
            .or_else(|| extract_attr(header, "dellVersion"))
            .unwrap_or_default();
        let date_raw = extract_attr(header, "dateTime")
            .or_else(|| extract_attr(header, "releaseDate"))
            .unwrap_or_default();
        let date_only = date_raw.split('T').next().unwrap_or(&date_raw);
        let norm_date = normalize_driver_date(date_only).unwrap_or_else(|| date_only.to_string());
        let size_bytes = extract_attr(header, "size").and_then(|s| s.parse::<u64>().ok());
        let sha256 = extract_attr(header, "hashSHA256").or_else(|| extract_attr(header, "sha256"));
        let release_id = extract_attr(header, "releaseID").unwrap_or_else(|| format!("dell_{idx}"));

        let full_url = if rel_path.starts_with("https://") {
            rel_path
        } else {
            format!("{DELL_CATALOG_BASE}{}", rel_path.trim_start_matches('/'))
        };
        if validate_official_url(&full_url).is_err() {
            continue;
        }

        // Collect HWIDs from <PCIInfo vendorID="..." deviceID="..." subVendorID="..." subDeviceID="..."/>
        // and optional <HardwareID>...</HardwareID>.
        let mut hwids = extract_all_tag_texts(block, "HardwareID");
        let mut pos = 0;
        while let Some(pci_start) = block[pos..].find("<PCIInfo") {
            let abs = pos + pci_start;
            let Some(end) = block[abs..].find('>') else {
                break;
            };
            let pci_tag = &block[abs..abs + end + 1];
            if let (Some(ven), Some(dev)) = (
                extract_attr(pci_tag, "vendorID"),
                extract_attr(pci_tag, "deviceID"),
            ) {
                if let (Some(sub_dev), Some(sub_ven)) = (
                    extract_attr(pci_tag, "subDeviceID"),
                    extract_attr(pci_tag, "subVendorID"),
                ) {
                    hwids.push(format!(
                        "PCI\\VEN_{ven}&DEV_{dev}&SUBSYS_{sub_dev}{sub_ven}"
                    ));
                } else {
                    hwids.push(format!("PCI\\VEN_{ven}&DEV_{dev}"));
                }
            }
            pos = abs + end + 1;
        }

        let Some((dev, matched_hwid, rank)) = find_best_device_match(devices, &hwids) else {
            continue;
        };

        let verdict = evaluate_candidate(
            &dev.driver_version,
            &dev.driver_date,
            identity.os_arch,
            &version,
            &norm_date,
            OsArch::X64,
        );
        if verdict == DriverCandidateVerdict::IncompatibleArch {
            continue;
        }

        candidates.push(DriverCandidate {
            id: format!("dell_{release_id}"),
            device_name: dev.name.clone(),
            device_hwid: dev
                .hardware_ids
                .first()
                .cloned()
                .unwrap_or_else(|| matched_hwid.clone()),
            matched_hwid,
            match_rank: rank,
            source_tier: DriverSourceTier::OemOfficial,
            source_label: "Dell Official Catalog".to_string(),
            installed_version: dev.driver_version.clone(),
            candidate_version: version,
            candidate_date: norm_date,
            download_url: full_url.clone(),
            expected_sha256: sha256,
            size_bytes,
            changelog_url: Some("https://www.dell.com/support/home".to_string()),
            install_kind: infer_install_kind(&full_url),
            trust_status: TrustStatus::Unsigned,
            verdict,
        });
    }

    candidates
}

/// Parses Lenovo System Update XML `<package>` entries and matches them against local devices.
pub fn parse_lenovo_catalog_xml(
    xml: &str,
    devices: &[PnpDeviceInfo],
    identity: &SystemIdentity,
) -> Vec<DriverCandidate> {
    let mut candidates = Vec::new();

    for (idx, block) in extract_all_blocks(xml, "package").into_iter().enumerate() {
        let id = extract_tag_text(block, "id").unwrap_or_else(|| format!("lenovo_{idx}"));
        let version = extract_tag_text(block, "version").unwrap_or_default();
        let date_raw = extract_tag_text(block, "date").unwrap_or_default();
        let norm_date = normalize_driver_date(&date_raw).unwrap_or(date_raw);
        let Some(url) =
            extract_tag_text(block, "location").or_else(|| extract_tag_text(block, "url"))
        else {
            continue;
        };
        if validate_official_url(&url).is_err() {
            continue;
        }
        let sha256 = extract_tag_text(block, "sha256");
        let size_bytes = extract_tag_text(block, "size").and_then(|s| s.parse::<u64>().ok());

        let mut hwids = extract_all_tag_texts(block, "hwid");
        hwids.extend(extract_all_tag_texts(block, "hardware_id"));

        let Some((dev, matched_hwid, rank)) = find_best_device_match(devices, &hwids) else {
            continue;
        };

        let verdict = evaluate_candidate(
            &dev.driver_version,
            &dev.driver_date,
            identity.os_arch,
            &version,
            &norm_date,
            identity.os_arch,
        );
        if verdict == DriverCandidateVerdict::IncompatibleArch {
            continue;
        }

        candidates.push(DriverCandidate {
            id: format!("lenovo_{id}"),
            device_name: dev.name.clone(),
            device_hwid: dev
                .hardware_ids
                .first()
                .cloned()
                .unwrap_or_else(|| matched_hwid.clone()),
            matched_hwid,
            match_rank: rank,
            source_tier: DriverSourceTier::OemOfficial,
            source_label: "Lenovo System Update".to_string(),
            installed_version: dev.driver_version.clone(),
            candidate_version: version,
            candidate_date: norm_date,
            download_url: url.clone(),
            expected_sha256: sha256,
            size_bytes,
            changelog_url: Some("https://pcsupport.lenovo.com/".to_string()),
            install_kind: infer_install_kind(&url),
            trust_status: TrustStatus::Unsigned,
            verdict,
        });
    }

    candidates
}

/// Parses HP SoftPaq catalog XML `<SoftPaq>` entries and matches them against local devices.
pub fn parse_hp_softpaq_xml(
    xml: &str,
    devices: &[PnpDeviceInfo],
    identity: &SystemIdentity,
) -> Vec<DriverCandidate> {
    let mut candidates = Vec::new();

    for (idx, block) in extract_all_blocks(xml, "SoftPaq").into_iter().enumerate() {
        let id = extract_tag_text(block, "Id").unwrap_or_else(|| format!("hp_{idx}"));
        let version = extract_tag_text(block, "Version").unwrap_or_default();
        let date_raw = extract_tag_text(block, "DateReleased").unwrap_or_default();
        let norm_date = normalize_driver_date(&date_raw).unwrap_or(date_raw);
        let Some(url) = extract_tag_text(block, "Url") else {
            continue;
        };
        if validate_official_url(&url).is_err() {
            continue;
        }
        let sha256 = extract_tag_text(block, "Sha256");
        let size_bytes = extract_tag_text(block, "Size").and_then(|s| s.parse::<u64>().ok());

        let hwids = extract_all_tag_texts(block, "HardwareId");
        let Some((dev, matched_hwid, rank)) = find_best_device_match(devices, &hwids) else {
            continue;
        };

        let verdict = evaluate_candidate(
            &dev.driver_version,
            &dev.driver_date,
            identity.os_arch,
            &version,
            &norm_date,
            identity.os_arch,
        );
        if verdict == DriverCandidateVerdict::IncompatibleArch {
            continue;
        }

        candidates.push(DriverCandidate {
            id: format!("hp_{id}"),
            device_name: dev.name.clone(),
            device_hwid: dev
                .hardware_ids
                .first()
                .cloned()
                .unwrap_or_else(|| matched_hwid.clone()),
            matched_hwid,
            match_rank: rank,
            source_tier: DriverSourceTier::OemOfficial,
            source_label: "HP SoftPaq Catalog".to_string(),
            installed_version: dev.driver_version.clone(),
            candidate_version: version,
            candidate_date: norm_date,
            download_url: url.clone(),
            expected_sha256: sha256,
            size_bytes,
            changelog_url: Some("https://support.hp.com/".to_string()),
            install_kind: infer_install_kind(&url),
            trust_status: TrustStatus::Unsigned,
            verdict,
        });
    }

    candidates
}

/// Returns the SMBIOS-gated OEM catalog endpoint URL for the detected vendor, or `None`
/// for non-supported OEMs (ensuring we NEVER download another OEM's catalog).
pub fn oem_catalog_endpoint(identity: &SystemIdentity) -> Option<(&'static str, String)> {
    match identity.oem_vendor {
        OemVendor::Dell => Some((
            "Dell Official Catalog",
            format!("{DELL_CATALOG_BASE}catalog/CatalogPC.xml"),
        )),
        OemVendor::Lenovo => {
            let model_code: String = identity
                .product_name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(4)
                .collect();
            if model_code.len() < 4 {
                return None;
            }
            let os_tag = if identity.os_build >= 22000 {
                "Win11"
            } else {
                "Win10"
            };
            Some((
                "Lenovo System Update",
                format!("{LENOVO_CATALOG_BASE}{model_code}_{os_tag}.xml"),
            ))
        }
        OemVendor::Hp => {
            let sku: String = identity
                .system_sku
                .as_deref()
                .unwrap_or(&identity.product_name)
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(16)
                .collect();
            if sku.is_empty() {
                return None;
            }
            Some((
                "HP SoftPaq Catalog",
                format!("{HP_CATALOG_BASE}{sku}_64_11.0.xml"),
            ))
        }
        _ => None,
    }
}

/// Strictly SMBIOS-gated Tier 2 OEM catalog lookup. Only queries the detected OEM;
/// never downloads other OEMs' catalogs.
pub async fn search_oem_catalog(
    client: &CatalogHttpClient,
    devices: &[PnpDeviceInfo],
    identity: &SystemIdentity,
    include_online: bool,
) -> (Vec<DriverCandidate>, Option<String>, Vec<String>) {
    let Some((label, url)) = oem_catalog_endpoint(identity) else {
        return (Vec::new(), None, Vec::new());
    };

    if !include_online {
        return (Vec::new(), None, Vec::new());
    }

    let mut warnings = Vec::new();
    match client.get_text(&url).await {
        Ok(xml) => {
            let cands = match identity.oem_vendor {
                OemVendor::Dell => parse_dell_catalog_xml(&xml, devices, identity),
                OemVendor::Lenovo => parse_lenovo_catalog_xml(&xml, devices, identity),
                OemVendor::Hp => parse_hp_softpaq_xml(&xml, devices, identity),
                _ => Vec::new(),
            };
            (cands, Some(label.to_string()), warnings)
        }
        Err(e) => {
            warnings.push(format!("{label} indisponível neste momento: {e}"));
            (Vec::new(), Some(label.to_string()), warnings)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pnp_inventory::{DeviceCategory, DriverStatus};

    fn make_identity(oem: OemVendor, product: &str, sku: Option<&str>) -> SystemIdentity {
        SystemIdentity {
            manufacturer: format!("{oem:?}"),
            product_name: product.into(),
            system_sku: sku.map(str::to_string),
            baseboard_product: None,
            oem_vendor: oem,
            os_arch: OsArch::X64,
            os_major: 10,
            os_minor: 0,
            os_build: 22631,
            os_ubr: None,
            os_product_name: "Windows 11 Pro".into(),
        }
    }

    fn sample_wifi_device() -> PnpDeviceInfo {
        PnpDeviceInfo {
            id: "pnp_net".into(),
            name: "Intel(R) Wi-Fi 6E AX211 160MHz".into(),
            manufacturer: "Intel Corporation".into(),
            class_name: "Net".into(),
            category: DeviceCategory::Network,
            hardware_ids: vec![
                "PCI\\VEN_8086&DEV_51F0&SUBSYS_00908086&REV_01".into(),
                "PCI\\VEN_8086&DEV_51F0".into(),
            ],
            compatible_ids: vec![],
            driver_version: "22.250.1.2".into(),
            driver_date: "2023-08-01".into(),
            provider_name: "Intel".into(),
            inf_name: "oem8.inf".into(),
            is_oem_inf: true,
            problem_code: None,
            status: DriverStatus::Healthy,
        }
    }

    #[test]
    fn smbios_gating_only_enables_detected_oem() {
        let dell = make_identity(OemVendor::Dell, "XPS 15 9530", None);
        assert_eq!(
            oem_catalog_endpoint(&dell).map(|(l, _)| l),
            Some("Dell Official Catalog")
        );

        let lenovo = make_identity(OemVendor::Lenovo, "20XW003GUS", None);
        assert_eq!(
            oem_catalog_endpoint(&lenovo).map(|(l, _)| l),
            Some("Lenovo System Update")
        );

        let hp = make_identity(OemVendor::Hp, "EliteBook 840", Some("8B41"));
        assert_eq!(
            oem_catalog_endpoint(&hp).map(|(l, _)| l),
            Some("HP SoftPaq Catalog")
        );

        let custom = make_identity(OemVendor::Asus, "ROG Strix", None);
        assert!(
            oem_catalog_endpoint(&custom).is_none(),
            "non-supported OEMs must never query Dell/Lenovo/HP catalogs"
        );
    }

    #[test]
    fn parses_dell_lenovo_and_hp_xml_fixtures() {
        let devices = vec![sample_wifi_device()];

        let dell_xml = r#"
        <Manifest>
          <SoftwareComponent releaseID="R12345" path="FOLDER12345M/1/Intel-AX211-WiFi_WIN64.EXE" vendorVersion="23.80.0.7" dateTime="2024-10-12T00:00:00Z" size="45123456" sha256="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa">
            <SupportedDevices>
              <Device><PCIInfo vendorID="8086" deviceID="51F0" subDeviceID="0090" subVendorID="8086" /></Device>
            </SupportedDevices>
          </SoftwareComponent>
        </Manifest>
        "#;
        let dell_cands = parse_dell_catalog_xml(
            dell_xml,
            &devices,
            &make_identity(OemVendor::Dell, "XPS", None),
        );
        assert_eq!(dell_cands.len(), 1);
        assert_eq!(dell_cands[0].source_tier, DriverSourceTier::OemOfficial);
        assert_eq!(dell_cands[0].match_rank, HwidMatchRank::Subsys);
        assert_eq!(dell_cands[0].verdict, DriverCandidateVerdict::Upgrade);
        assert!(dell_cands[0]
            .download_url
            .starts_with("https://downloads.dell.com/"));

        let lenovo_xml = r#"
        <packages>
          <package>
            <id>n3aw123w</id>
            <version>23.90.0.2</version>
            <date>2024-11-05</date>
            <location>https://download.lenovo.com/pccbbs/mobiles/n3aw123w.exe</location>
            <sha256>bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</sha256>
            <size>51200000</size>
            <hwid>PCI\VEN_8086&DEV_51F0</hwid>
          </package>
          <package>
            <id>evil_pkg</id>
            <version>99.0.0.0</version>
            <date>2025-01-01</date>
            <location>https://evil-mirror.example/bad.exe</location>
            <hwid>PCI\VEN_8086&DEV_51F0</hwid>
          </package>
        </packages>
        "#;
        let lenovo_cands = parse_lenovo_catalog_xml(
            lenovo_xml,
            &devices,
            &make_identity(OemVendor::Lenovo, "20XW", None),
        );
        assert_eq!(
            lenovo_cands.len(),
            1,
            "untrusted mirror in Lenovo XML must be rejected"
        );
        assert_eq!(lenovo_cands[0].id, "lenovo_n3aw123w");
        assert_eq!(lenovo_cands[0].verdict, DriverCandidateVerdict::Upgrade);

        let hp_xml = r#"
        <SoftPaqs>
          <SoftPaq>
            <Id>sp154321</Id>
            <Name>Intel Wireless LAN Driver</Name>
            <Version>23.70.2.3</Version>
            <DateReleased>2024-09-20</DateReleased>
            <Url>https://ftp.hp.com/pub/softpaq/sp154001-154500/sp154321.exe</Url>
            <Sha256>cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc</Sha256>
            <Size>48000000</Size>
            <HardwareId>PCI\VEN_8086&DEV_51F0&SUBSYS_00908086</HardwareId>
          </SoftPaq>
        </SoftPaqs>
        "#;
        let hp_cands = parse_hp_softpaq_xml(
            hp_xml,
            &devices,
            &make_identity(OemVendor::Hp, "EliteBook", Some("8B41")),
        );
        assert_eq!(hp_cands.len(), 1);
        assert_eq!(hp_cands[0].id, "hp_sp154321");
        assert_eq!(hp_cands[0].match_rank, HwidMatchRank::Subsys);
        assert_eq!(hp_cands[0].verdict, DriverCandidateVerdict::Upgrade);
    }
}
