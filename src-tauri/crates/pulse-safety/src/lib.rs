pub mod driver_backup;
pub mod change_history;
pub mod reg_backup;
pub mod restore_point;
pub mod snapshot;

use driver_backup::{DriverBackupManager, DriverBackupManifest};
use reg_backup::{RegBackupManager, RegistryBackupEntry};
use restore_point::{list_restore_points, RestorePointEntry};
use serde::{Deserialize, Serialize};
use snapshot::{SnapshotManager, SnapshotState};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RescueOverview {
    pub app_data_dir: String,
    pub snapshot_path: String,
    pub has_pending_runtime_changes: bool,
    pub snapshot_state: SnapshotState,
    pub restore_points: Vec<RestorePointEntry>,
    pub driver_backups: Vec<DriverBackupManifest>,
    pub registry_backups: Vec<RegistryBackupEntry>,
}

pub fn build_rescue_overview(snapshot: &SnapshotManager) -> RescueOverview {
    let base: &Path = snapshot.base_dir();
    let driver_mgr = DriverBackupManager::new(base);
    let reg_mgr = RegBackupManager::new(base);

    RescueOverview {
        app_data_dir: base.to_string_lossy().to_string(),
        snapshot_path: snapshot.snapshot_path().to_string_lossy().to_string(),
        has_pending_runtime_changes: snapshot.has_pending_os_changes(),
        snapshot_state: snapshot.state.clone(),
        restore_points: list_restore_points(),
        driver_backups: driver_mgr.list_backups(),
        registry_backups: reg_mgr.list_backups(),
    }
}
