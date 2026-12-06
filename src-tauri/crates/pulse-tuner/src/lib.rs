pub mod startup;
pub mod tweaks;

use serde::{Deserialize, Serialize};
use startup::{list_startup_items, StartupItem};
use tweaks::{list_system_tweaks, SystemTweakItem};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunerOverview {
    pub startup_items: Vec<StartupItem>,
    pub tweaks: Vec<SystemTweakItem>,
}

pub fn get_tuner_overview() -> TunerOverview {
    TunerOverview {
        startup_items: list_startup_items(),
        tweaks: list_system_tweaks(),
    }
}
