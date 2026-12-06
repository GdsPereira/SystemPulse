use crate::pnp_inventory::{DeviceCategory, PnpDeviceInfo};
use pulse_common::hidden_command;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuDriverSummary {
    pub adapter_name: String,
    pub vendor: String,
    pub driver_version: String,
    pub driver_date: String,
    pub inf_name: String,
    pub official_portal_url: String,
}

pub fn detect_gpu_drivers(devices: &[PnpDeviceInfo]) -> Vec<GpuDriverSummary> {
    let nvidia_smi_ver = hidden_command("nvidia-smi")
        .args(["--query-gpu=driver_version", "--format=csv,noheader"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    devices
        .iter()
        .filter(|d| d.category == DeviceCategory::Gpu)
        .map(|d| {
            let lower = d.name.to_ascii_lowercase();
            let (vendor, portal, version) = if lower.contains("nvidia") {
                (
                    "NVIDIA".to_string(),
                    "https://www.nvidia.com/Download/index.aspx".to_string(),
                    nvidia_smi_ver
                        .clone()
                        .unwrap_or_else(|| d.driver_version.clone()),
                )
            } else if lower.contains("amd") || lower.contains("radeon") {
                (
                    "AMD".to_string(),
                    "https://www.amd.com/en/support".to_string(),
                    d.driver_version.clone(),
                )
            } else if lower.contains("intel") {
                (
                    "Intel".to_string(),
                    "https://www.intel.com/content/www/us/en/support/detect.html".to_string(),
                    d.driver_version.clone(),
                )
            } else {
                (
                    d.provider_name.clone(),
                    "https://www.catalog.update.microsoft.com".to_string(),
                    d.driver_version.clone(),
                )
            };

            GpuDriverSummary {
                adapter_name: d.name.clone(),
                vendor,
                driver_version: version,
                driver_date: d.driver_date.clone(),
                inf_name: d.inf_name.clone(),
                official_portal_url: portal,
            }
        })
        .collect()
}
