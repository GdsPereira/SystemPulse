use pulse_safety::driver_backup::{DriverBackupManager, DriverBackupManifest};
use pulse_safety::reg_backup::RegBackupManager;
use pulse_safety::snapshot::SnapshotManager;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("systempulse_safety_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn process_snapshot_recording_is_idempotent() {
    let dir = temp_dir("idempotent");
    let mut mgr = SnapshotManager::new_at(dir.clone());
    mgr.record_process_original(4120, "chrome.exe".into(), 0x20, 0b1111);
    mgr.record_process_original(4120, "chrome.exe".into(), 0x4000, 0b1100);

    let saved = mgr.state.throttled_processes.get(&4120).unwrap();
    assert_eq!(saved.original_priority, 0x20);
    assert_eq!(saved.original_affinity, 0b1111);

    let reloaded = SnapshotManager::new_at(dir.clone());
    assert_eq!(
        reloaded
            .state
            .throttled_processes
            .get(&4120)
            .unwrap()
            .original_priority,
        0x20
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn crash_recovery_detects_dirty_os_state() {
    let dir = temp_dir("dirty");
    {
        let mut mgr = SnapshotManager::new_at(dir.clone());
        mgr.record_power_plan_if_unset("381b4222-f694-41f0-9685-ff5bb260df2e".into());
        mgr.record_paused_service("BITS".into());
    }
    let reloaded = SnapshotManager::new_at(dir.clone());
    assert!(reloaded.has_pending_os_changes());
    assert_eq!(reloaded.state.paused_services, vec!["BITS".to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn registry_and_driver_backup_manifests_roundtrip() {
    let dir = temp_dir("manifests");
    let reg_mgr = RegBackupManager::new(&dir);
    let reg_entry = reg_mgr
        .write_custom_reg_backup(
            "Test_Orphan_Run",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run]\r\n\"OldApp\"=\"C:\\\\Missing\\\\old.exe\"",
        )
        .unwrap();
    assert!(std::path::Path::new(&reg_entry.file_path).exists());
    assert_eq!(reg_mgr.list_backups().len(), 1);

    let drv_mgr = DriverBackupManager::new(&dir);
    let manifest = DriverBackupManifest {
        id: "20261206_gpu".into(),
        device_name: "NVIDIA RTX 3050".into(),
        hardware_id: "PCI\\VEN_10DE&DEV_25A2".into(),
        inf_name: "oem12.inf".into(),
        driver_version: "32.0.15.6636".into(),
        driver_date: "2024-12-03".into(),
        export_dir: drv_mgr
            .backup_dir()
            .join("20261206_gpu")
            .to_string_lossy()
            .to_string(),
        exported_inf_path: None,
        created_at: "2026-12-06T15:00:00Z".into(),
    };
    drv_mgr.record_manifest_only(manifest).unwrap();
    let listed = drv_mgr.list_backups();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].inf_name, "oem12.inf");

    let _ = std::fs::remove_dir_all(&dir);
}
