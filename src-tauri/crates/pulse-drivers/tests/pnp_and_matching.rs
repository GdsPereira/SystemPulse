use pulse_drivers::pnp_inventory::{
    classify_device, compare_driver_versions, normalize_hwid, DeviceCategory,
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
