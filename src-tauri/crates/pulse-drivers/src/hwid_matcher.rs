use crate::pnp_inventory::{compare_driver_versions, normalize_hwid};
use crate::system_identity::OsArch;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HwidBus {
    Pci,
    Usb,
    Acpi,
    Hdaudio,
    Other(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParsedHwid {
    pub raw_normalized: String,
    pub bus: HwidBus,
    pub vendor_id: Option<String>,
    pub device_id: Option<String>,
    pub subsys: Option<String>,
    pub rev: Option<String>,
    pub mi: Option<String>,
    pub func: Option<String>,
    pub class_code: Option<String>,
    pub device_identifier: Option<String>,
}

impl ParsedHwid {
    /// Parses a Windows PnP Hardware ID or Compatible ID string into structured components.
    ///
    /// Supports `PCI\...`, `USB\...`, `ACPI\...`, `HDAUDIO\...`, and generic `BUS\...` formats,
    /// case-insensitively and normalized to uppercase.
    pub fn parse(raw: &str) -> Option<Self> {
        let normalized = normalize_hwid(raw);
        let (bus_str, body) = normalized.split_once('\\')?;
        let bus_str = bus_str.trim();
        let body = body.trim();
        if bus_str.is_empty() || body.is_empty() {
            return None;
        }

        let bus = match bus_str {
            "PCI" => HwidBus::Pci,
            "USB" => HwidBus::Usb,
            "ACPI" => HwidBus::Acpi,
            "HDAUDIO" => HwidBus::Hdaudio,
            other => HwidBus::Other(other.to_string()),
        };

        let mut vendor_id = None;
        let mut device_id = None;
        let mut subsys = None;
        let mut rev = None;
        let mut mi = None;
        let mut func = None;
        let mut class_code = None;

        for token in body.split('&') {
            let token = token.trim();
            if let Some(val) = token
                .strip_prefix("VEN_")
                .or_else(|| token.strip_prefix("VID_"))
            {
                if !val.is_empty() {
                    vendor_id = Some(val.to_string());
                }
            } else if let Some(val) = token
                .strip_prefix("DEV_")
                .or_else(|| token.strip_prefix("PID_"))
            {
                if !val.is_empty() {
                    device_id = Some(val.to_string());
                }
            } else if let Some(val) = token.strip_prefix("SUBSYS_") {
                if !val.is_empty() {
                    subsys = Some(val.to_string());
                }
            } else if let Some(val) = token.strip_prefix("REV_") {
                if !val.is_empty() {
                    rev = Some(val.to_string());
                }
            } else if let Some(val) = token.strip_prefix("MI_") {
                if !val.is_empty() {
                    mi = Some(val.to_string());
                }
            } else if let Some(val) = token.strip_prefix("FUNC_") {
                if !val.is_empty() {
                    func = Some(val.to_string());
                }
            } else if let Some(val) = token
                .strip_prefix("CC_")
                .or_else(|| token.strip_prefix("CLASS_"))
            {
                if !val.is_empty() {
                    class_code = Some(val.to_string());
                }
            }
        }

        let device_identifier =
            if (vendor_id.is_none() && device_id.is_none()) || bus == HwidBus::Acpi {
                Some(body.to_string())
            } else {
                None
            };

        Some(Self {
            raw_normalized: normalized,
            bus,
            vendor_id,
            device_id,
            subsys,
            rev,
            mi,
            func,
            class_code,
            device_identifier,
        })
    }
}

/// Convenience wrapper around [`ParsedHwid::parse`].
pub fn parse_hwid(raw: &str) -> Option<ParsedHwid> {
    ParsedHwid::parse(raw)
}

/// Match specificity ordered from lowest to highest:
/// `ExactSubsysRev > Subsys > VendorDevice > CompatibleId > NoMatch`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HwidMatchRank {
    NoMatch,
    CompatibleId,
    VendorDevice,
    Subsys,
    ExactSubsysRev,
}

fn match_single_hardware_id(dev: &ParsedHwid, cand: &ParsedHwid) -> HwidMatchRank {
    if dev.bus != cand.bus {
        return HwidMatchRank::NoMatch;
    }

    // If both specify a USB interface (MI_) or HDAUDIO function (FUNC_), they must match.
    if cand.mi.is_some() && dev.mi.is_some() && cand.mi != dev.mi {
        return HwidMatchRank::NoMatch;
    }
    if cand.func.is_some() && dev.func.is_some() && cand.func != dev.func {
        return HwidMatchRank::NoMatch;
    }
    if cand.class_code.is_some() && dev.class_code.is_some() && cand.class_code != dev.class_code {
        return HwidMatchRank::NoMatch;
    }

    // Structured VEN/DEV (or VID/PID) matching
    if let (Some(c_ven), Some(c_dev)) = (&cand.vendor_id, &cand.device_id) {
        if dev.vendor_id.as_deref() != Some(c_ven.as_str())
            || dev.device_id.as_deref() != Some(c_dev.as_str())
        {
            return HwidMatchRank::NoMatch;
        }

        if let Some(c_subsys) = &cand.subsys {
            if dev.subsys.as_deref() != Some(c_subsys.as_str()) {
                return HwidMatchRank::NoMatch;
            }
            if let Some(c_rev) = &cand.rev {
                if dev.rev.as_deref() == Some(c_rev.as_str()) {
                    return HwidMatchRank::ExactSubsysRev;
                }
                return HwidMatchRank::NoMatch;
            }
            return HwidMatchRank::Subsys;
        }

        if let Some(c_rev) = &cand.rev {
            if dev.rev.as_deref() != Some(c_rev.as_str()) {
                return HwidMatchRank::NoMatch;
            }
            // USB devices have no SUBSYS field, so VID+PID+REV is the most specific HWID.
            if cand.bus == HwidBus::Usb {
                return HwidMatchRank::ExactSubsysRev;
            }
            return HwidMatchRank::VendorDevice;
        }

        return HwidMatchRank::VendorDevice;
    }

    // Non-VEN/DEV hardware IDs (e.g., ACPI\PNP0C0A, ACPI\MSFT0101)
    if dev.raw_normalized == cand.raw_normalized {
        return HwidMatchRank::ExactSubsysRev;
    }

    HwidMatchRank::NoMatch
}

fn matches_compatible_id(compat: &ParsedHwid, cand: &ParsedHwid) -> bool {
    if compat.raw_normalized == cand.raw_normalized {
        return true;
    }
    if compat.bus != cand.bus {
        return false;
    }
    if cand.vendor_id.is_none()
        && cand.device_id.is_none()
        && cand.class_code.is_some()
        && compat.class_code == cand.class_code
    {
        return true;
    }
    match_single_hardware_id(compat, cand) != HwidMatchRank::NoMatch
}

/// Ranks how specifically `candidate_hwid` matches a PnP device's `hardware_ids` and `compatible_ids`.
pub fn rank_hwid_match(
    device_hwids: &[String],
    device_compat_ids: &[String],
    candidate_hwid: &str,
) -> HwidMatchRank {
    let norm_cand = normalize_hwid(candidate_hwid);
    if norm_cand.is_empty() {
        return HwidMatchRank::NoMatch;
    }

    let parsed_cand = ParsedHwid::parse(&norm_cand);
    let mut best = HwidMatchRank::NoMatch;

    for dh in device_hwids {
        let norm_dh = normalize_hwid(dh);
        if norm_dh.is_empty() {
            continue;
        }
        let rank = match (&parsed_cand, ParsedHwid::parse(&norm_dh)) {
            (Some(cand), Some(dev)) => match_single_hardware_id(&dev, cand),
            _ if norm_dh == norm_cand => HwidMatchRank::VendorDevice,
            _ => HwidMatchRank::NoMatch,
        };
        if rank > best {
            best = rank;
        }
        if best == HwidMatchRank::ExactSubsysRev {
            return best;
        }
    }

    if best == HwidMatchRank::NoMatch {
        for cid in device_compat_ids {
            let norm_cid = normalize_hwid(cid);
            if norm_cid.is_empty() {
                continue;
            }
            let matched = match (&parsed_cand, ParsedHwid::parse(&norm_cid)) {
                (Some(cand), Some(compat)) => matches_compatible_id(&compat, cand),
                _ => norm_cid == norm_cand,
            };
            if matched {
                return HwidMatchRank::CompatibleId;
            }
        }
    }

    best
}

/// Normalizes a driver date string from `MM-DD-YYYY`, `MM/DD/YYYY`, `YYYY-MM-DD`, or `YYYY/MM/DD`
/// into canonical `YYYY-MM-DD` format. Returns `None` for empty or invalid dates.
pub fn normalize_driver_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let sep = if trimmed.contains('-') && !trimmed.contains('/') {
        '-'
    } else if trimmed.contains('/') && !trimmed.contains('-') {
        '/'
    } else {
        return None;
    };

    let parts: Vec<&str> = trimmed.split(sep).collect();
    if parts.len() != 3 {
        return None;
    }

    let (year_str, month_str, day_str) = if parts[0].len() == 4 {
        (parts[0], parts[1], parts[2])
    } else if parts[2].len() == 4 {
        (parts[2], parts[0], parts[1])
    } else {
        return None;
    };

    let year = year_str.parse::<i32>().ok()?;
    let month = month_str.parse::<u32>().ok()?;
    let day = day_str.parse::<u32>().ok()?;

    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    Some(format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        date.month(),
        date.day()
    ))
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DriverCandidateVerdict {
    Upgrade,
    Same,
    Older,
    IncompatibleArch,
}

/// Evaluates whether a candidate driver is an upgrade, identical, older, or incompatible
/// with the host architecture.
///
/// Combines strict architecture enforcement, semantic version comparison via
/// [`compare_driver_versions`], and normalized `YYYY-MM-DD` date tie-breaking when versions match.
pub fn evaluate_candidate(
    installed_version: &str,
    installed_date: &str,
    host_arch: OsArch,
    candidate_version: &str,
    candidate_date: &str,
    candidate_arch: OsArch,
) -> DriverCandidateVerdict {
    if candidate_arch != host_arch {
        return DriverCandidateVerdict::IncompatibleArch;
    }

    match compare_driver_versions(candidate_version, installed_version) {
        Ordering::Greater => DriverCandidateVerdict::Upgrade,
        Ordering::Less => DriverCandidateVerdict::Older,
        Ordering::Equal => {
            match (
                normalize_driver_date(candidate_date),
                normalize_driver_date(installed_date),
            ) {
                (Some(cand_date), Some(inst_date)) => match cand_date.cmp(&inst_date) {
                    Ordering::Greater => DriverCandidateVerdict::Upgrade,
                    Ordering::Less => DriverCandidateVerdict::Older,
                    Ordering::Equal => DriverCandidateVerdict::Same,
                },
                _ => DriverCandidateVerdict::Same,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pci_usb_acpi_and_hdaudio_hwids() {
        let pci = ParsedHwid::parse(" pci\\ven_10de&dev_25a2&subsys_12341043&rev_a1 ").unwrap();
        assert_eq!(pci.bus, HwidBus::Pci);
        assert_eq!(pci.vendor_id.as_deref(), Some("10DE"));
        assert_eq!(pci.device_id.as_deref(), Some("25A2"));
        assert_eq!(pci.subsys.as_deref(), Some("12341043"));
        assert_eq!(pci.rev.as_deref(), Some("A1"));

        let usb = ParsedHwid::parse("usb\\vid_046d&pid_c52b&rev_1211&mi_01").unwrap();
        assert_eq!(usb.bus, HwidBus::Usb);
        assert_eq!(usb.vendor_id.as_deref(), Some("046D"));
        assert_eq!(usb.device_id.as_deref(), Some("C52B"));
        assert_eq!(usb.rev.as_deref(), Some("1211"));
        assert_eq!(usb.mi.as_deref(), Some("01"));

        let acpi = ParsedHwid::parse("acpi\\pnp0c0a").unwrap();
        assert_eq!(acpi.bus, HwidBus::Acpi);
        assert_eq!(acpi.device_identifier.as_deref(), Some("PNP0C0A"));

        let hda = ParsedHwid::parse("HDAUDIO\\FUNC_01&VEN_10EC&DEV_0897&SUBSYS_104387C5&REV_1004")
            .unwrap();
        assert_eq!(hda.bus, HwidBus::Hdaudio);
        assert_eq!(hda.func.as_deref(), Some("01"));
        assert_eq!(hda.vendor_id.as_deref(), Some("10EC"));
        assert_eq!(hda.device_id.as_deref(), Some("0897"));
        assert_eq!(hda.subsys.as_deref(), Some("104387C5"));
        assert_eq!(hda.rev.as_deref(), Some("1004"));

        assert!(ParsedHwid::parse("invalid_no_backslash").is_none());
        assert!(ParsedHwid::parse("").is_none());
    }

    #[test]
    fn ranks_specificity_in_strict_order() {
        assert!(HwidMatchRank::ExactSubsysRev > HwidMatchRank::Subsys);
        assert!(HwidMatchRank::Subsys > HwidMatchRank::VendorDevice);
        assert!(HwidMatchRank::VendorDevice > HwidMatchRank::CompatibleId);
        assert!(HwidMatchRank::CompatibleId > HwidMatchRank::NoMatch);

        let hwids = vec![
            "PCI\\VEN_10DE&DEV_25A2&SUBSYS_12341043&REV_A1".to_string(),
            "PCI\\VEN_10DE&DEV_25A2&SUBSYS_12341043".to_string(),
            "PCI\\VEN_10DE&DEV_25A2".to_string(),
        ];
        let compat = vec![
            "PCI\\VEN_10DE&CC_030000".to_string(),
            "PCI\\CC_030000".to_string(),
        ];

        assert_eq!(
            rank_hwid_match(
                &hwids,
                &compat,
                "pci\\ven_10de&dev_25a2&subsys_12341043&rev_a1"
            ),
            HwidMatchRank::ExactSubsysRev
        );
        assert_eq!(
            rank_hwid_match(&hwids, &compat, "PCI\\VEN_10DE&DEV_25A2&SUBSYS_12341043"),
            HwidMatchRank::Subsys
        );
        assert_eq!(
            rank_hwid_match(&hwids, &compat, "PCI\\VEN_10DE&DEV_25A2"),
            HwidMatchRank::VendorDevice
        );
        assert_eq!(
            rank_hwid_match(&hwids, &compat, "PCI\\CC_030000"),
            HwidMatchRank::CompatibleId
        );
        assert_eq!(
            rank_hwid_match(&hwids, &compat, "PCI\\VEN_10DE&DEV_25A2&SUBSYS_99991043"),
            HwidMatchRank::NoMatch
        );
        assert_eq!(
            rank_hwid_match(
                &hwids,
                &compat,
                "PCI\\VEN_10DE&DEV_25A2&SUBSYS_12341043&REV_B2"
            ),
            HwidMatchRank::NoMatch
        );
    }

    #[test]
    fn normalizes_driver_dates_across_formats() {
        assert_eq!(
            normalize_driver_date("05-12-2024"),
            Some("2024-05-12".to_string())
        );
        assert_eq!(
            normalize_driver_date("5/9/2024"),
            Some("2024-05-09".to_string())
        );
        assert_eq!(
            normalize_driver_date("2024-11-03"),
            Some("2024-11-03".to_string())
        );
        assert_eq!(
            normalize_driver_date("2024/1/7"),
            Some("2024-01-07".to_string())
        );
        assert_eq!(normalize_driver_date("13-45-2024"), None);
        assert_eq!(normalize_driver_date("2024-02-30"), None);
        assert_eq!(normalize_driver_date("not-a-date"), None);
        assert_eq!(normalize_driver_date(""), None);
    }

    #[test]
    fn evaluates_candidates_with_version_date_and_arch() {
        assert_eq!(
            evaluate_candidate(
                "32.0.15.5186",
                "03-01-2024",
                OsArch::X64,
                "32.0.15.6636",
                "12/05/2024",
                OsArch::X64
            ),
            DriverCandidateVerdict::Upgrade
        );
        assert_eq!(
            evaluate_candidate(
                "32.0.15.6636",
                "2024-12-05",
                OsArch::X64,
                "32.0.15.5186",
                "2024-03-01",
                OsArch::X64
            ),
            DriverCandidateVerdict::Older
        );
        // Same version, newer date -> Upgrade
        assert_eq!(
            evaluate_candidate(
                "10.0.22621.1",
                "01-15-2024",
                OsArch::X64,
                "10.0.22621.1",
                "2024-06-20",
                OsArch::X64
            ),
            DriverCandidateVerdict::Upgrade
        );
        // Same version, identical date in different formats -> Same
        assert_eq!(
            evaluate_candidate(
                "10.0.22621.1",
                "06/20/2024",
                OsArch::X64,
                "10.0.22621.1",
                "2024-06-20",
                OsArch::X64
            ),
            DriverCandidateVerdict::Same
        );
        // Incompatible architecture must always be rejected even if newer version
        assert_eq!(
            evaluate_candidate(
                "1.0.0.0",
                "2020-01-01",
                OsArch::X64,
                "99.0.0.0",
                "2026-01-01",
                OsArch::Arm64
            ),
            DriverCandidateVerdict::IncompatibleArch
        );
    }
}
