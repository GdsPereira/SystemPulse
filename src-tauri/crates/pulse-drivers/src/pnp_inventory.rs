use pulse_common::to_wide_null;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use windows::core::PCWSTR;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_Status, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiGetClassDevsW, SetupDiGetDeviceRegistryPropertyW, CM_DEVNODE_STATUS_FLAGS, CM_PROB,
    DIGCF_ALLCLASSES, DIGCF_PRESENT, DN_HAS_PROBLEM, HDEVINFO, SPDRP_CLASS, SPDRP_COMPATIBLEIDS, SPDRP_DEVICEDESC,
    SPDRP_DRIVER, SPDRP_FRIENDLYNAME, SPDRP_HARDWAREID, SPDRP_MFG, SP_DEVINFO_DATA,
    SETUP_DI_REGISTRY_PROPERTY,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
};

struct SafeDevInfo(HDEVINFO);
impl Drop for SafeDevInfo {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }
}

struct SafeHKey(HKEY);
impl Drop for SafeHKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeviceCategory {
    Gpu,
    Network,
    Audio,
    StorageChipset,
    UsbPeripheral,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DriverStatus {
    Healthy,
    Problem,
    GenericInbox,
    UpdateAvailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PnpDeviceInfo {
    pub id: String,
    pub name: String,
    pub manufacturer: String,
    pub class_name: String,
    pub category: DeviceCategory,
    pub hardware_ids: Vec<String>,
    pub compatible_ids: Vec<String>,
    pub driver_version: String,
    pub driver_date: String,
    pub provider_name: String,
    pub inf_name: String,
    pub is_oem_inf: bool,
    pub problem_code: Option<u32>,
    pub status: DriverStatus,
}

fn get_dev_prop_string(
    dev_info: HDEVINFO,
    dev_data: &SP_DEVINFO_DATA,
    prop: SETUP_DI_REGISTRY_PROPERTY,
) -> Option<String> {
    unsafe {
        let mut reg_type = 0u32;
        let mut req_size = 0u32;
        let _ = SetupDiGetDeviceRegistryPropertyW(
            dev_info,
            dev_data,
            prop,
            Some(&mut reg_type),
            None,
            Some(&mut req_size),
        );
        if req_size == 0 {
            return None;
        }
        let mut buf = vec![0u8; req_size as usize];
        if SetupDiGetDeviceRegistryPropertyW(
            dev_info,
            dev_data,
            prop,
            Some(&mut reg_type),
            Some(&mut buf),
            Some(&mut req_size),
        )
        .is_ok()
        {
            let u16s: Vec<u16> = buf
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let end = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
            let s = String::from_utf16_lossy(&u16s[..end]).trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn get_dev_prop_multi_sz(
    dev_info: HDEVINFO,
    dev_data: &SP_DEVINFO_DATA,
    prop: SETUP_DI_REGISTRY_PROPERTY,
) -> Vec<String> {
    unsafe {
        let mut reg_type = 0u32;
        let mut req_size = 0u32;
        let _ = SetupDiGetDeviceRegistryPropertyW(
            dev_info,
            dev_data,
            prop,
            Some(&mut reg_type),
            None,
            Some(&mut req_size),
        );
        if req_size == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; req_size as usize];
        if SetupDiGetDeviceRegistryPropertyW(
            dev_info,
            dev_data,
            prop,
            Some(&mut reg_type),
            Some(&mut buf),
            Some(&mut req_size),
        )
        .is_ok()
        {
            let u16s: Vec<u16> = buf
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            return u16s
                .split(|&c| c == 0)
                .map(String::from_utf16_lossy)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    Vec::new()
}

fn read_reg_str(hkey: HKEY, val_name: &str) -> Option<String> {
    let wname = to_wide_null(val_name);
    unsafe {
        let mut size = 0u32;
        if RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
        .is_err()
            || size == 0
        {
            return None;
        }
        let mut buf = vec![0u16; (size as usize + 1) / 2];
        if RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn read_driver_class_metadata(driver_key: &str) -> (String, String, String, String) {
    let sub = format!(r"SYSTEM\CurrentControlSet\Control\Class\{driver_key}");
    let wsub = to_wide_null(&sub);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(wsub.as_ptr()), 0, KEY_READ, &mut hkey)
            .is_err()
        {
            return (String::new(), String::new(), String::new(), String::new());
        }
        let _guard = SafeHKey(hkey);
        let ver = read_reg_str(hkey, "DriverVersion").unwrap_or_default();
        let date = read_reg_str(hkey, "DriverDate").unwrap_or_default();
        let provider = read_reg_str(hkey, "ProviderName").unwrap_or_default();
        let inf = read_reg_str(hkey, "InfPath").unwrap_or_default();
        (ver, date, provider, inf)
    }
}

pub fn classify_device(class_name: &str, dev_name: &str) -> DeviceCategory {
    let c = class_name.to_ascii_lowercase();
    let n = dev_name.to_ascii_lowercase();
    if c == "display" || n.contains("geforce") || n.contains("radeon") || n.contains("uhd graphics") {
        DeviceCategory::Gpu
    } else if c == "net" || n.contains("wi-fi") || n.contains("ethernet") || n.contains("realtek gaming") {
        DeviceCategory::Network
    } else if c == "media" || c == "audioendpoint" || n.contains("audio") || n.contains("sound") {
        DeviceCategory::Audio
    } else if c == "hdc" || c == "scsiadapter" || c == "diskdrive" || c == "system" && (n.contains("chipset") || n.contains("pci express") || n.contains("sata")) {
        DeviceCategory::StorageChipset
    } else if c == "usb" || c == "hidclass" || c == "bluetooth" {
        DeviceCategory::UsbPeripheral
    } else {
        DeviceCategory::Other
    }
}

pub fn compare_driver_versions(a: &str, b: &str) -> Ordering {
    let parse = |s: &str| -> Vec<u64> {
        s.split('.')
            .map(|p| p.trim().parse::<u64>().unwrap_or(0))
            .collect()
    };
    let va = parse(a);
    let vb = parse(b);
    let max_len = va.len().max(vb.len());
    for i in 0..max_len {
        let xa = *va.get(i).unwrap_or(&0);
        let xb = *vb.get(i).unwrap_or(&0);
        match xa.cmp(&xb) {
            Ordering::Equal => continue,
            non_eq => return non_eq,
        }
    }
    Ordering::Equal
}

pub fn normalize_hwid(hwid: &str) -> String {
    hwid.trim().to_ascii_uppercase()
}

pub fn enumerate_pnp_devices() -> Vec<PnpDeviceInfo> {
    let mut devices = Vec::new();
    unsafe {
        let Ok(dev_info) = SetupDiGetClassDevsW(None, None, None, DIGCF_PRESENT | DIGCF_ALLCLASSES)
        else {
            return devices;
        };
        let _guard = SafeDevInfo(dev_info);

        let mut idx = 0u32;
        loop {
            let mut dev_data = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInfo(dev_info, idx, &mut dev_data).is_err() {
                break;
            }
            idx += 1;

            let class_name =
                get_dev_prop_string(dev_info, &dev_data, SPDRP_CLASS).unwrap_or_default();
            if class_name.eq_ignore_ascii_case("SoftwareDevice")
                || class_name.eq_ignore_ascii_case("PrintQueue")
                || class_name.eq_ignore_ascii_case("Volume")
            {
                continue;
            }

            let name = get_dev_prop_string(dev_info, &dev_data, SPDRP_FRIENDLYNAME)
                .or_else(|| get_dev_prop_string(dev_info, &dev_data, SPDRP_DEVICEDESC))
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }

            let hardware_ids = get_dev_prop_multi_sz(dev_info, &dev_data, SPDRP_HARDWAREID);
            let compatible_ids = get_dev_prop_multi_sz(dev_info, &dev_data, SPDRP_COMPATIBLEIDS);
            if hardware_ids.is_empty() {
                continue;
            }

            let manufacturer =
                get_dev_prop_string(dev_info, &dev_data, SPDRP_MFG).unwrap_or_default();
            let driver_key =
                get_dev_prop_string(dev_info, &dev_data, SPDRP_DRIVER).unwrap_or_default();
            let (driver_version, driver_date, provider_name, inf_name) =
                if !driver_key.is_empty() {
                    read_driver_class_metadata(&driver_key)
                } else {
                    (String::new(), String::new(), String::new(), String::new())
                };

            let mut status_flags = CM_DEVNODE_STATUS_FLAGS(0);
            let mut prob_code = CM_PROB(0);
            let problem_code = if CM_Get_DevNode_Status(
                &mut status_flags,
                &mut prob_code,
                dev_data.DevInst,
                0,
            ) == windows::Win32::Devices::DeviceAndDriverInstallation::CR_SUCCESS
                && (status_flags.0 & DN_HAS_PROBLEM.0) != 0
            {
                Some(prob_code.0)
            } else {
                None
            };

            let is_oem_inf = inf_name.to_ascii_lowercase().starts_with("oem");
            let category = classify_device(&class_name, &name);
            let is_generic_display = category == DeviceCategory::Gpu
                && (name.to_ascii_lowercase().contains("basic display")
                    || provider_name.eq_ignore_ascii_case("microsoft"));

            let status = if problem_code.is_some() {
                DriverStatus::Problem
            } else if is_generic_display || inf_name.is_empty() {
                DriverStatus::GenericInbox
            } else {
                DriverStatus::Healthy
            };

            devices.push(PnpDeviceInfo {
                id: format!("pnp_{idx}"),
                name,
                manufacturer,
                class_name,
                category,
                hardware_ids,
                compatible_ids,
                driver_version,
                driver_date,
                provider_name,
                inf_name,
                is_oem_inf,
                problem_code,
                status,
            });
        }
    }

    // Prioritize problems and GPU/Net/Audio at top
    devices.sort_by_key(|d| {
        let status_rank = match d.status {
            DriverStatus::Problem => 0,
            DriverStatus::UpdateAvailable => 1,
            DriverStatus::GenericInbox => 2,
            DriverStatus::Healthy => 3,
        };
        let cat_rank = match d.category {
            DeviceCategory::Gpu => 0,
            DeviceCategory::Network => 1,
            DeviceCategory::Audio => 2,
            DeviceCategory::StorageChipset => 3,
            DeviceCategory::UsbPeripheral => 4,
            DeviceCategory::Other => 5,
        };
        (status_rank, cat_rank, d.name.clone())
    });

    devices
}
