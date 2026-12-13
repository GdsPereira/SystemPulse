use pulse_drivers::hwid_matcher::{
    evaluate_candidate, normalize_driver_date, parse_hwid, rank_hwid_match, DriverCandidateVerdict,
    HwidBus, HwidMatchRank, ParsedHwid,
};
use pulse_drivers::pnp_inventory::{
    classify_device, compare_driver_versions, normalize_hwid, DeviceCategory,
};
use pulse_drivers::system_identity::{
    classify_oem_vendor, detect_system_identity, parse_os_arch, OemVendor, OsArch,
};
use std::cmp::Ordering;

#[test]
fn compares_semantic_driver_versions_correctly() {
    assert_eq!(
        compare_driver_versions("32.0.15.6636", "32.0.15.5186"),
        Ordering::Greater
    );
    assert_eq!(
        compare_driver_versions("10.0.19041.1", "10.0.22621.0"),
        Ordering::Less
    );
    assert_eq!(
        compare_driver_versions("1.2.3.4", "1.2.3.4"),
        Ordering::Equal
    );
}

#[test]
fn classifies_and_normalizes_hardware_ids() {
    assert_eq!(
        normalize_hwid("  pci\\ven_10de&dev_25a2 "),
        "PCI\\VEN_10DE&DEV_25A2"
    );
    assert_eq!(
        classify_device("Display", "NVIDIA GeForce RTX 3050"),
        DeviceCategory::Gpu
    );
    assert_eq!(
        classify_device("Net", "Intel(R) Wi-Fi 6 AX201"),
        DeviceCategory::Network
    );
    assert_eq!(
        classify_device("MEDIA", "Realtek(R) Audio"),
        DeviceCategory::Audio
    );
}

#[test]
fn parses_structured_pci_usb_acpi_and_hdaudio_ids() {
    let pci = parse_hwid("pci\\ven_8086&dev_51f0&subsys_00748086&rev_01").unwrap();
    assert_eq!(pci.bus, HwidBus::Pci);
    assert_eq!(pci.vendor_id.as_deref(), Some("8086"));
    assert_eq!(pci.device_id.as_deref(), Some("51F0"));
    assert_eq!(pci.subsys.as_deref(), Some("00748086"));
    assert_eq!(pci.rev.as_deref(), Some("01"));

    let usb = ParsedHwid::parse("USB\\VID_0BDA&PID_8153&REV_3000").unwrap();
    assert_eq!(usb.bus, HwidBus::Usb);
    assert_eq!(usb.vendor_id.as_deref(), Some("0BDA"));
    assert_eq!(usb.device_id.as_deref(), Some("8153"));
    assert_eq!(usb.rev.as_deref(), Some("3000"));

    let acpi = parse_hwid("ACPI\\VEN_INT&DEV_3400").unwrap();
    assert_eq!(acpi.bus, HwidBus::Acpi);
    assert_eq!(acpi.vendor_id.as_deref(), Some("INT"));
    assert_eq!(acpi.device_id.as_deref(), Some("3400"));

    let hda = parse_hwid("hdaudio\\func_01&ven_10ec&dev_0295&subsys_10280991&rev_1000").unwrap();
    assert_eq!(hda.bus, HwidBus::Hdaudio);
    assert_eq!(hda.func.as_deref(), Some("01"));
    assert_eq!(hda.vendor_id.as_deref(), Some("10EC"));
    assert_eq!(hda.device_id.as_deref(), Some("0295"));
    assert_eq!(hda.subsys.as_deref(), Some("10280991"));
    assert_eq!(hda.rev.as_deref(), Some("1000"));
}

#[test]
fn ranks_hwid_specificity_and_breaks_ties_correctly() {
    let device_hwids = vec![
        "PCI\\VEN_10DE&DEV_2684&SUBSYS_51101462&REV_A1".to_string(),
        "PCI\\VEN_10DE&DEV_2684&SUBSYS_51101462".to_string(),
        "PCI\\VEN_10DE&DEV_2684&CC_030000".to_string(),
        "PCI\\VEN_10DE&DEV_2684".to_string(),
    ];
    let device_compat = vec![
        "PCI\\VEN_10DE&CC_030000".to_string(),
        "PCI\\CC_030000".to_string(),
    ];

    let exact = rank_hwid_match(
        &device_hwids,
        &device_compat,
        "PCI\\VEN_10DE&DEV_2684&SUBSYS_51101462&REV_A1",
    );
    let subsys = rank_hwid_match(
        &device_hwids,
        &device_compat,
        "PCI\\VEN_10DE&DEV_2684&SUBSYS_51101462",
    );
    let ven_dev = rank_hwid_match(&device_hwids, &device_compat, "PCI\\VEN_10DE&DEV_2684");
    let compat = rank_hwid_match(&device_hwids, &device_compat, "PCI\\CC_030000");
    let wrong_subsys = rank_hwid_match(
        &device_hwids,
        &device_compat,
        "PCI\\VEN_10DE&DEV_2684&SUBSYS_00001043",
    );
    let wrong_vendor = rank_hwid_match(&device_hwids, &device_compat, "PCI\\VEN_1002&DEV_744C");

    assert_eq!(exact, HwidMatchRank::ExactSubsysRev);
    assert_eq!(subsys, HwidMatchRank::Subsys);
    assert_eq!(ven_dev, HwidMatchRank::VendorDevice);
    assert_eq!(compat, HwidMatchRank::CompatibleId);
    assert_eq!(wrong_subsys, HwidMatchRank::NoMatch);
    assert_eq!(wrong_vendor, HwidMatchRank::NoMatch);
    assert!(exact > subsys && subsys > ven_dev && ven_dev > compat && compat > wrong_vendor);

    // USB specificity: VID+PID+REV outranks VID+PID, and mismatched MI_ is rejected
    let usb_hwids = vec![
        "USB\\VID_046D&PID_C52B&REV_1211&MI_00".to_string(),
        "USB\\VID_046D&PID_C52B&MI_00".to_string(),
    ];
    assert_eq!(
        rank_hwid_match(&usb_hwids, &[], "USB\\VID_046D&PID_C52B&REV_1211&MI_00"),
        HwidMatchRank::ExactSubsysRev
    );
    assert_eq!(
        rank_hwid_match(&usb_hwids, &[], "USB\\VID_046D&PID_C52B&MI_00"),
        HwidMatchRank::VendorDevice
    );
    assert_eq!(
        rank_hwid_match(&usb_hwids, &[], "USB\\VID_046D&PID_C52B&MI_02"),
        HwidMatchRank::NoMatch
    );
}

#[test]
fn normalizes_driver_dates_and_evaluates_candidates() {
    assert_eq!(
        normalize_driver_date("08-21-2025"),
        Some("2025-08-21".to_string())
    );
    assert_eq!(
        normalize_driver_date("8/21/2025"),
        Some("2025-08-21".to_string())
    );
    assert_eq!(
        normalize_driver_date("2025-08-21"),
        Some("2025-08-21".to_string())
    );
    assert_eq!(normalize_driver_date("02/29/2025"), None);

    // Higher version upgrades
    assert_eq!(
        evaluate_candidate(
            "23.60.1.2",
            "05-10-2024",
            OsArch::X64,
            "23.80.0.7",
            "09/15/2024",
            OsArch::X64,
        ),
        DriverCandidateVerdict::Upgrade
    );

    // Same version, newer date (mixed formats) upgrades
    assert_eq!(
        evaluate_candidate(
            "23.80.0.7",
            "09-15-2024",
            OsArch::X64,
            "23.80.0.7",
            "2024-11-02",
            OsArch::X64,
        ),
        DriverCandidateVerdict::Upgrade
    );

    // Same version, older date is Older
    assert_eq!(
        evaluate_candidate(
            "23.80.0.7",
            "11/02/2024",
            OsArch::X64,
            "23.80.0.7",
            "09-15-2024",
            OsArch::X64,
        ),
        DriverCandidateVerdict::Older
    );

    // Same version, equivalent date across formats is Same
    assert_eq!(
        evaluate_candidate(
            "23.80.0.7",
            "11/02/2024",
            OsArch::X64,
            "23.80.0.7",
            "2024-11-02",
            OsArch::X64,
        ),
        DriverCandidateVerdict::Same
    );

    // Strict architecture rejection
    assert_eq!(
        evaluate_candidate(
            "10.0.1.1",
            "2023-01-01",
            OsArch::X64,
            "12.0.0.0",
            "2026-01-01",
            OsArch::Arm64,
        ),
        DriverCandidateVerdict::IncompatibleArch
    );
    assert_eq!(
        evaluate_candidate(
            "10.0.1.1",
            "2023-01-01",
            OsArch::Arm64,
            "12.0.0.0",
            "2026-01-01",
            OsArch::X64,
        ),
        DriverCandidateVerdict::IncompatibleArch
    );
    assert_eq!(
        evaluate_candidate(
            "10.0.1.1",
            "2023-01-01",
            OsArch::X64,
            "12.0.0.0",
            "2026-01-01",
            OsArch::X86,
        ),
        DriverCandidateVerdict::IncompatibleArch
    );
}

#[test]
fn classifies_oem_vendors_and_parses_os_arch() {
    assert_eq!(classify_oem_vendor("Dell Inc."), OemVendor::Dell);
    assert_eq!(classify_oem_vendor("LENOVO"), OemVendor::Lenovo);
    assert_eq!(classify_oem_vendor("Hewlett-Packard"), OemVendor::Hp);
    assert_eq!(classify_oem_vendor("HP Inc."), OemVendor::Hp);
    assert_eq!(
        classify_oem_vendor("ASUSTeK COMPUTER INC."),
        OemVendor::Asus
    );
    assert_eq!(
        classify_oem_vendor("Micro-Star International Co., Ltd."),
        OemVendor::Msi
    );
    assert_eq!(classify_oem_vendor("Acer Incorporated"), OemVendor::Acer);
    assert_eq!(
        classify_oem_vendor("Microsoft Corporation"),
        OemVendor::Microsoft
    );
    assert_eq!(
        classify_oem_vendor("Custom OEM Builder"),
        OemVendor::Other("Custom OEM Builder".to_string())
    );

    assert_eq!(parse_os_arch("AMD64"), Some(OsArch::X64));
    assert_eq!(parse_os_arch("ARM64"), Some(OsArch::Arm64));
    assert_eq!(parse_os_arch("x86"), Some(OsArch::X86));
    assert_eq!(parse_os_arch("riscv64"), None);

    let identity = detect_system_identity();
    assert!(identity.os_build > 0);
}
