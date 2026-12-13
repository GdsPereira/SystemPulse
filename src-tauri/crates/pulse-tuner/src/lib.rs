pub mod startup;
pub mod tweaks;

use pulse_common::{decode_windows_output, hidden_command};
use serde::{Deserialize, Serialize};
use startup::{list_startup_items, StartupItem};
use sysinfo::System;
use tweaks::{list_system_tweaks, SystemTweakItem};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunerOverview {
    pub startup_items: Vec<StartupItem>,
    pub tweaks: Vec<SystemTweakItem>,
    pub performance: PerformanceOverview,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceOverview {
    pub total_memory_bytes: u64,
    pub available_memory_bytes: u64,
    pub wsl_installed: bool,
    pub wsl_running_distros: Vec<String>,
}

pub fn get_performance_overview() -> PerformanceOverview {
    let mut system = System::new();
    system.refresh_memory();
    let total_memory_bytes = system.total_memory();
    let available_memory_bytes = system.available_memory();
    let output = hidden_command("wsl.exe")
        .args(["--list", "--running", "--quiet"])
        .output();
    let (wsl_installed, wsl_running_distros) = match output {
        Ok(out) if out.status.success() => {
            let distros = decode_windows_output(&out.stdout)
                .lines()
                .map(|line| line.trim().trim_start_matches('\u{feff}').to_string())
                .filter(|line| {
                    !line.is_empty()
                        && !line
                            .to_ascii_lowercase()
                            .contains("no running distributions")
                        && !line.to_ascii_lowercase().contains("nenhuma distribuição")
                })
                .collect();
            (true, distros)
        }
        _ => (false, Vec::new()),
    };
    PerformanceOverview {
        total_memory_bytes,
        available_memory_bytes,
        wsl_installed,
        wsl_running_distros,
    }
}

pub fn shutdown_wsl() -> Result<String, String> {
    let output = hidden_command("wsl.exe")
        .arg("--shutdown")
        .output()
        .map_err(|e| format!("Não foi possível executar o WSL: {e}"))?;
    if output.status.success() {
        Ok("WSL encerrado. As distribuições e contêineres serão iniciados novamente quando usados.".into())
    } else {
        let stderr = decode_windows_output(&output.stderr);
        Err(if stderr.trim().is_empty() {
            "O WSL não pôde ser encerrado.".into()
        } else {
            format!("Falha ao encerrar WSL: {}", stderr.trim())
        })
    }
}

pub fn get_tuner_overview() -> TunerOverview {
    TunerOverview {
        startup_items: list_startup_items(),
        tweaks: list_system_tweaks(),
        performance: get_performance_overview(),
    }
}
