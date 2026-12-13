pub mod ms_catalog;
pub mod oem_catalogs;
pub mod silicon_vendors;

use crate::catalog_http::{CatalogCache, CatalogHttpClient};
use crate::hwid_matcher::{normalize_driver_date, DriverCandidateVerdict, HwidMatchRank};
use crate::pnp_inventory::{compare_driver_versions, normalize_hwid, PnpDeviceInfo};
use crate::system_identity::SystemIdentity;
use crate::trust::TrustStatus;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

pub const DEFAULT_CATALOG_CACHE_TTL: Duration = Duration::from_secs(6 * 3600);

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum DriverSourceTier {
    WindowsUpdate,
    MicrosoftCatalog,
    OemOfficial,
    SiliconVendor,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum InstallKind {
    InfCab,
    VerifiedInstaller,
    OfficialPortal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverCandidate {
    pub id: String,
    pub device_name: String,
    pub device_hwid: String,
    pub matched_hwid: String,
    pub match_rank: HwidMatchRank,
    pub source_tier: DriverSourceTier,
    pub source_label: String,
    pub installed_version: String,
    pub candidate_version: String,
    pub candidate_date: String,
    pub download_url: String,
    pub expected_sha256: Option<String>,
    pub size_bytes: Option<u64>,
    pub changelog_url: Option<String>,
    pub install_kind: InstallKind,
    pub trust_status: TrustStatus,
    pub verdict: DriverCandidateVerdict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSearchReport {
    pub candidates: Vec<DriverCandidate>,
    pub sources_queried: Vec<String>,
    pub cache_hit: bool,
    pub searched_at: String,
    pub warnings: Vec<String>,
}

fn verdict_score(v: DriverCandidateVerdict) -> u8 {
    match v {
        DriverCandidateVerdict::Upgrade => 3,
        DriverCandidateVerdict::Same => 2,
        DriverCandidateVerdict::Older => 1,
        DriverCandidateVerdict::IncompatibleArch => 0,
    }
}

fn install_kind_score(k: InstallKind) -> u8 {
    match k {
        InstallKind::InfCab => 3,
        InstallKind::VerifiedInstaller => 2,
        InstallKind::OfficialPortal => 1,
    }
}

fn tier_score(t: DriverSourceTier) -> u8 {
    match t {
        DriverSourceTier::WindowsUpdate => 4,
        DriverSourceTier::MicrosoftCatalog => 3,
        DriverSourceTier::OemOfficial => 2,
        DriverSourceTier::SiliconVendor => 1,
    }
}

/// Compares two candidates for the same device; `Ordering::Greater` means `a` is preferred over `b`.
pub fn compare_candidate_priority(a: &DriverCandidate, b: &DriverCandidate) -> Ordering {
    verdict_score(a.verdict)
        .cmp(&verdict_score(b.verdict))
        .then_with(|| a.match_rank.cmp(&b.match_rank))
        .then_with(|| install_kind_score(a.install_kind).cmp(&install_kind_score(b.install_kind)))
        .then_with(|| compare_driver_versions(&a.candidate_version, &b.candidate_version))
        .then_with(|| {
            let da = normalize_driver_date(&a.candidate_date).unwrap_or_default();
            let db = normalize_driver_date(&b.candidate_date).unwrap_or_default();
            da.cmp(&db)
        })
        .then_with(|| tier_score(a.source_tier).cmp(&tier_score(b.source_tier)))
}

/// Merges candidates across all tiers, filters out `IncompatibleArch`, and deduplicates
/// by device keeping the highest-specificity, newest, highest-trust candidate.
pub fn merge_and_deduplicate_candidates(candidates: Vec<DriverCandidate>) -> Vec<DriverCandidate> {
    let mut best_by_device: HashMap<String, DriverCandidate> = HashMap::new();

    for cand in candidates {
        if cand.verdict == DriverCandidateVerdict::IncompatibleArch {
            continue;
        }
        let key = if !cand.device_hwid.trim().is_empty() {
            normalize_hwid(&cand.device_hwid)
        } else {
            cand.device_name.trim().to_ascii_lowercase()
        };

        match best_by_device.get(&key) {
            Some(existing) => {
                if compare_candidate_priority(&cand, existing) == Ordering::Greater {
                    best_by_device.insert(key, cand);
                }
            }
            None => {
                best_by_device.insert(key, cand);
            }
        }
    }

    let mut result: Vec<DriverCandidate> = best_by_device.into_values().collect();
    result.sort_by(|a, b| {
        verdict_score(b.verdict)
            .cmp(&verdict_score(a.verdict))
            .then_with(|| b.match_rank.cmp(&a.match_rank))
            .then_with(|| {
                install_kind_score(b.install_kind).cmp(&install_kind_score(a.install_kind))
            })
            .then_with(|| a.device_name.cmp(&b.device_name))
    });
    result
}

/// Searches all official driver catalogs (Tier 1 MS Update Catalog, Tier 2 SMBIOS-gated OEM,
/// Tier 3 Silicon Vendors) with local JSON TTL caching, merging and deduplicating results.
pub async fn search_all_catalogs(
    devices: &[PnpDeviceInfo],
    identity: &SystemIdentity,
    app_dir: &Path,
    include_online: bool,
    force_refresh: bool,
) -> CatalogSearchReport {
    let cache = CatalogCache::new(app_dir);
    let cache_key = format!(
        "catalog_search_{}_{}_{}",
        if include_online { "online" } else { "offline" },
        identity.os_build,
        devices.len()
    );

    if !force_refresh {
        if let Some(mut cached) =
            cache.get::<CatalogSearchReport>(&cache_key, DEFAULT_CATALOG_CACHE_TTL)
        {
            cached.cache_hit = true;
            return cached;
        }
    }

    let mut all_candidates = Vec::new();
    let mut sources_queried = Vec::new();
    let mut warnings = Vec::new();

    let client = match CatalogHttpClient::default_catalog() {
        Ok(c) => Some(c),
        Err(e) => {
            warnings.push(e);
            None
        }
    };

    // Tier 1: Microsoft Update Catalog (online)
    if include_online {
        if let Some(ref http) = client {
            sources_queried.push("Microsoft Update Catalog".to_string());
            let (ms_cands, ms_warns) = ms_catalog::search_ms_catalog(http, devices, identity).await;
            all_candidates.extend(ms_cands);
            warnings.extend(ms_warns);
        }
    }

    // Tier 2: SMBIOS-gated OEM Catalog (Dell / Lenovo / HP only when matching local SMBIOS)
    if let Some(ref http) = client {
        let (oem_cands, oem_source, oem_warns) =
            oem_catalogs::search_oem_catalog(http, devices, identity, include_online).await;
        if let Some(src) = oem_source {
            sources_queried.push(src);
        }
        all_candidates.extend(oem_cands);
        warnings.extend(oem_warns);
    }

    // Tier 3: Silicon Vendors (NVIDIA / AMD / Intel) with graceful official portal fallback
    let (si_cands, si_sources, si_warns) =
        silicon_vendors::search_silicon_vendors(client.as_ref(), devices, identity, include_online)
            .await;
    sources_queried.extend(si_sources);
    all_candidates.extend(si_cands);
    warnings.extend(si_warns);

    let merged = merge_and_deduplicate_candidates(all_candidates);

    let report = CatalogSearchReport {
        candidates: merged,
        sources_queried,
        cache_hit: false,
        searched_at: Utc::now().to_rfc3339(),
        warnings,
    };

    if let Err(e) = cache.set(&cache_key, &report) {
        tracing::warn!("Falha ao gravar cache de busca de catálogos: {e}");
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_candidate(
        id: &str,
        device_hwid: &str,
        rank: HwidMatchRank,
        version: &str,
        tier: DriverSourceTier,
        kind: InstallKind,
        verdict: DriverCandidateVerdict,
    ) -> DriverCandidate {
        DriverCandidate {
            id: id.into(),
            device_name: "NVIDIA GeForce RTX 4070".into(),
            device_hwid: device_hwid.into(),
            matched_hwid: device_hwid.into(),
            match_rank: rank,
            source_tier: tier,
            source_label: format!("{tier:?}"),
            installed_version: "31.0.15.5186".into(),
            candidate_version: version.into(),
            candidate_date: "2025-01-15".into(),
            download_url: "https://catalog.s.download.windowsupdate.com/test.cab".into(),
            expected_sha256: None,
            size_bytes: Some(1024),
            changelog_url: None,
            install_kind: kind,
            trust_status: TrustStatus::Unsigned,
            verdict,
        }
    }

    #[test]
    fn merges_and_deduplicates_preferring_higher_rank_upgrade_and_newer_version() {
        let hwid = "PCI\\VEN_10DE&DEV_2786&SUBSYS_12341043&REV_A1";
        let c1 = sample_candidate(
            "portal",
            hwid,
            HwidMatchRank::VendorDevice,
            "32.0.15.6636",
            DriverSourceTier::SiliconVendor,
            InstallKind::OfficialPortal,
            DriverCandidateVerdict::Upgrade,
        );
        let c2 = sample_candidate(
            "ms_cab_exact",
            hwid,
            HwidMatchRank::ExactSubsysRev,
            "32.0.15.6603",
            DriverSourceTier::MicrosoftCatalog,
            InstallKind::InfCab,
            DriverCandidateVerdict::Upgrade,
        );
        let c3 = sample_candidate(
            "incompat_arm64",
            "PCI\\VEN_8086&DEV_1234",
            HwidMatchRank::ExactSubsysRev,
            "99.0.0.0",
            DriverSourceTier::MicrosoftCatalog,
            InstallKind::InfCab,
            DriverCandidateVerdict::IncompatibleArch,
        );

        let merged = merge_and_deduplicate_candidates(vec![c1, c2, c3]);
        assert_eq!(
            merged.len(),
            1,
            "IncompatibleArch must be filtered and duplicates merged"
        );
        assert_eq!(merged[0].id, "ms_cab_exact");
    }
}
