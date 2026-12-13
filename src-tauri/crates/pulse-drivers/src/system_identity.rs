use pulse_common::{to_wide_null, SafeHKey};
use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, REG_VALUE_TYPE,
};
use windows::Win32::System::SystemInformation::{
    GetNativeSystemInfo, PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64,
    PROCESSOR_ARCHITECTURE_INTEL, SYSTEM_INFO,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OemVendor {
    Dell,
    Lenovo,
    Hp,
    Asus,
    Msi,
    Acer,
    Microsoft,
    Other(String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum OsArch {
    X64,
    Arm64,
    X86,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SystemIdentity {
    pub manufacturer: String,
    pub product_name: String,
    pub system_sku: Option<String>,
    pub baseboard_product: Option<String>,
    pub oem_vendor: OemVendor,
    pub os_arch: OsArch,
    pub os_major: u32,
    pub os_minor: u32,
    pub os_build: u32,
    #[serde(default)]
    pub os_ubr: Option<u32>,
    #[serde(default)]
    pub os_product_name: String,
}

fn has_token(lower: &str, token: &str) -> bool {
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| part == token)
}

/// Classifies an SMBIOS manufacturer string into a normalized [`OemVendor`].
pub fn classify_oem_vendor(manufacturer: &str) -> OemVendor {
    let trimmed = manufacturer.trim();
    let lower = trimmed.to_ascii_lowercase();

    if lower.is_empty() {
        return OemVendor::Other(String::new());
    }

    if has_token(&lower, "dell") || lower.contains("alienware") {
        OemVendor::Dell
    } else if lower.contains("lenovo") {
        OemVendor::Lenovo
    } else if has_token(&lower, "hp")
        || lower.contains("hewlett-packard")
        || lower.contains("hewlett packard")
    {
        OemVendor::Hp
    } else if has_token(&lower, "asus") || lower.contains("asustek") {
        OemVendor::Asus
    } else if has_token(&lower, "msi")
        || lower.contains("micro-star")
        || lower.contains("micro star")
    {
        OemVendor::Msi
    } else if has_token(&lower, "acer") {
        OemVendor::Acer
    } else if lower.contains("microsoft") {
        OemVendor::Microsoft
    } else {
        OemVendor::Other(trimmed.to_string())
    }
}

/// Parses an architecture string (e.g. `"AMD64"`, `"x64"`, `"ARM64"`, `"x86"`) into [`OsArch`].
pub fn parse_os_arch(raw: &str) -> Option<OsArch> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "x64" | "amd64" | "x86_64" | "x86-64" | "win64" | "64-bit" => Some(OsArch::X64),
        "arm64" | "aarch64" | "arm64ec" => Some(OsArch::Arm64),
        "x86" | "i386" | "i686" | "ia32" | "win32" | "32-bit" => Some(OsArch::X86),
        _ => None,
    }
}

fn read_reg_string(hkey: HKEY, val_name: &str) -> Option<String> {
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
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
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

fn read_reg_dword(hkey: HKEY, val_name: &str) -> Option<u32> {
    let wname = to_wide_null(val_name);
    unsafe {
        let mut reg_type = REG_VALUE_TYPE(0);
        let mut val = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        if RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok()
            && reg_type == REG_DWORD
            && size == std::mem::size_of::<u32>() as u32
        {
            return Some(val);
        }
    }
    None
}

fn detect_native_os_arch() -> OsArch {
    unsafe {
        let mut info = SYSTEM_INFO::default();
        GetNativeSystemInfo(&mut info);
        let arch = info.Anonymous.Anonymous.wProcessorArchitecture;
        if arch == PROCESSOR_ARCHITECTURE_AMD64 {
            return OsArch::X64;
        }
        if arch == PROCESSOR_ARCHITECTURE_ARM64 {
            return OsArch::Arm64;
        }
        if arch == PROCESSOR_ARCHITECTURE_INTEL {
            return OsArch::X86;
        }
    }
    parse_os_arch(std::env::consts::ARCH).unwrap_or(OsArch::X64)
}

fn parse_major_minor_from_current_version(ver: &str) -> Option<(u32, u32)> {
    let mut parts = ver.trim().split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    Some((major, minor))
}

/// Detects the local machine's SMBIOS hardware identity and Windows OS version/architecture.
pub fn detect_system_identity() -> SystemIdentity {
    let (manufacturer, product_name, system_sku, baseboard_product) = read_smbios_registry();
    let (os_major, os_minor, os_build, os_ubr, os_product_name) = read_os_version_registry();
    let oem_vendor = classify_oem_vendor(&manufacturer);
    let os_arch = detect_native_os_arch();

    SystemIdentity {
        manufacturer,
        product_name,
        system_sku,
        baseboard_product,
        oem_vendor,
        os_arch,
        os_major,
        os_minor,
        os_build,
        os_ubr,
        os_product_name,
    }
}

fn read_smbios_registry() -> (String, String, Option<String>, Option<String>) {
    let subkey = to_wide_null(r"HARDWARE\DESCRIPTION\System\BIOS");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return (String::new(), String::new(), None, None);
        }
        let _guard = SafeHKey(hkey);
        let manufacturer = read_reg_string(hkey, "SystemManufacturer").unwrap_or_default();
        let product_name = read_reg_string(hkey, "SystemProductName").unwrap_or_default();
        let system_sku = read_reg_string(hkey, "SystemSKU");
        let baseboard_product = read_reg_string(hkey, "BaseBoardProduct");
        (manufacturer, product_name, system_sku, baseboard_product)
    }
}

fn read_os_version_registry() -> (u32, u32, u32, Option<u32>, String) {
    let subkey = to_wide_null(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return (0, 0, 0, None, String::new());
        }
        let _guard = SafeHKey(hkey);

        let build = read_reg_string(hkey, "CurrentBuildNumber")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let ubr = read_reg_dword(hkey, "UBR");
        let product_name = read_reg_string(hkey, "ProductName").unwrap_or_default();

        let (major, minor) = match (
            read_reg_dword(hkey, "CurrentMajorVersionNumber"),
            read_reg_dword(hkey, "CurrentMinorVersionNumber"),
        ) {
            (Some(maj), Some(min)) => (maj, min),
            _ => read_reg_string(hkey, "CurrentVersion")
                .as_deref()
                .and_then(parse_major_minor_from_current_version)
                .unwrap_or(if build >= 10240 { (10, 0) } else { (0, 0) }),
        };

        (major, minor, build, ubr, product_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_major_oem_vendors() {
        assert_eq!(classify_oem_vendor("Dell Inc."), OemVendor::Dell);
        assert_eq!(classify_oem_vendor("Alienware"), OemVendor::Dell);
        assert_eq!(classify_oem_vendor("LENOVO"), OemVendor::Lenovo);
        assert_eq!(classify_oem_vendor("HP"), OemVendor::Hp);
        assert_eq!(classify_oem_vendor("HP Inc."), OemVendor::Hp);
        assert_eq!(classify_oem_vendor("Hewlett-Packard"), OemVendor::Hp);
        assert_eq!(
            classify_oem_vendor("ASUSTeK COMPUTER INC."),
            OemVendor::Asus
        );
        assert_eq!(classify_oem_vendor("ASUS"), OemVendor::Asus);
        assert_eq!(
            classify_oem_vendor("Micro-Star International Co., Ltd."),
            OemVendor::Msi
        );
        assert_eq!(classify_oem_vendor("MSI"), OemVendor::Msi);
        assert_eq!(classify_oem_vendor("Acer"), OemVendor::Acer);
        assert_eq!(
            classify_oem_vendor("Microsoft Corporation"),
            OemVendor::Microsoft
        );
    }

    #[test]
    fn avoids_false_positive_oem_matches() {
        assert_eq!(
            classify_oem_vendor("Alpha Systems"),
            OemVendor::Other("Alpha Systems".to_string())
        );
        assert_eq!(
            classify_oem_vendor("Tracer Tech"),
            OemVendor::Other("Tracer Tech".to_string())
        );
        assert_eq!(
            classify_oem_vendor("Gigabyte Technology Co., Ltd."),
            OemVendor::Other("Gigabyte Technology Co., Ltd.".to_string())
        );
        assert_eq!(classify_oem_vendor("   "), OemVendor::Other(String::new()));
    }

    #[test]
    fn parses_os_arch_variants() {
        assert_eq!(parse_os_arch("AMD64"), Some(OsArch::X64));
        assert_eq!(parse_os_arch("x86_64"), Some(OsArch::X64));
        assert_eq!(parse_os_arch("x64"), Some(OsArch::X64));
        assert_eq!(parse_os_arch("ARM64"), Some(OsArch::Arm64));
        assert_eq!(parse_os_arch("aarch64"), Some(OsArch::Arm64));
        assert_eq!(parse_os_arch("x86"), Some(OsArch::X86));
        assert_eq!(parse_os_arch("i686"), Some(OsArch::X86));
        assert_eq!(parse_os_arch("Win32"), Some(OsArch::X86));
        assert_eq!(parse_os_arch("mips64"), None);
        assert_eq!(parse_os_arch(""), None);
    }

    #[test]
    fn detects_local_system_identity_smoke() {
        let id = detect_system_identity();
        assert!(
            id.os_major >= 6,
            "expected Windows major >= 6, got {}",
            id.os_major
        );
        assert!(id.os_build > 0, "expected non-zero Windows build number");
    }
}
