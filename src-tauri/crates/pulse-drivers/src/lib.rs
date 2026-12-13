pub mod catalog_http;
pub mod gpu_vendors;
pub mod hwid_matcher;
pub mod installer;
pub mod pnp_inventory;
pub mod providers;
pub mod runtimes;
pub mod system_identity;
pub mod trust;
pub mod wua_search;

use gpu_vendors::{detect_gpu_drivers, GpuDriverSummary};
use pnp_inventory::{enumerate_pnp_devices, DriverStatus, PnpDeviceInfo};
use runtimes::{scan_game_runtimes, RuntimeItem};
use serde::{Deserialize, Serialize};
use wua_search::{search_wua_driver_updates, WuaSearchOutcome};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverSuiteSnapshot {
    pub devices: Vec<PnpDeviceInfo>,
    pub gpu_summaries: Vec<GpuDriverSummary>,
    pub runtimes: Vec<RuntimeItem>,
    pub wua: WuaSearchOutcome,
    pub total_devices: usize,
    pub problem_devices_count: usize,
    pub missing_runtimes_count: usize,
}

pub fn scan_local_drivers_and_runtimes() -> DriverSuiteSnapshot {
    let devices = enumerate_pnp_devices();
    let gpu_summaries = detect_gpu_drivers(&devices);
    let runtimes = scan_game_runtimes();
    let problem_devices_count = devices
        .iter()
        .filter(|d| d.status == DriverStatus::Problem)
        .count();
    let missing_runtimes_count = runtimes.iter().filter(|r| !r.installed).count();
    let total_devices = devices.len();

    DriverSuiteSnapshot {
        devices,
        gpu_summaries,
        runtimes,
        wua: WuaSearchOutcome::Unavailable {
            reason: "Clique em 'Buscar WHQL Online' para consultar o Windows Update.".into(),
        },
        total_devices,
        problem_devices_count,
        missing_runtimes_count,
    }
}

pub fn scan_full_drivers_with_wua() -> DriverSuiteSnapshot {
    let mut snap = scan_local_drivers_and_runtimes();
    snap.wua = search_wua_driver_updates(&snap.devices);
    snap
}
