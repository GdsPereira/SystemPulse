use pulse_cleaner::{execute_cleaner, scan_cleaner, CleanPreview, CleanReport};
use pulse_common::{is_elevated, ScanProgressEvent};
use pulse_drivers::{scan_local_drivers_and_runtimes, DriverSuiteSnapshot};
use pulse_gameboost::network;
use pulse_safety::restore_point::create_restore_point;
use pulse_tuner::startup::BootImpact;
use pulse_tuner::tweaks::apply_system_tweak;
use pulse_tuner::{get_tuner_overview, TunerOverview};
use serde::{Deserialize, Serialize};
use std::path::Path;
use sysinfo::Disks;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthScoreBreakdown {
    pub total_score: u8,
    pub drivers_score: u8,
    pub cleaner_score: u8,
    pub boot_perf_score: u8,
    pub network_safety_score: u8,
    pub grade_label: String,
    pub is_partial: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthScoreInput {
    pub problem_devices: usize,
    pub generic_display_devices: usize,
    pub missing_runtimes: usize,
    pub reclaimable_bytes: u64,
    pub registry_issues: usize,
    pub high_impact_startup_active: usize,
    pub hags_or_gamemode_missing: bool,
    pub free_system_drive_pct: Option<f32>,
    pub ping_ms: Option<f64>,
    pub has_restore_point_or_backup: bool,
}

pub fn compute_health_score(input: &HealthScoreInput) -> HealthScoreBreakdown {
    // 1. Drivers & Runtimes (max 30)
    let drv_pen = (input.problem_devices as u32 * 10)
        + (input.generic_display_devices as u32 * 8)
        + (input.missing_runtimes as u32 * 3);
    let drivers_score = 30u8.saturating_sub(drv_pen.min(30) as u8);

    // 2. Cleaner & Hygiene (max 20)
    let mb_250_chunks = (input.reclaimable_bytes / (250 * 1024 * 1024)) as u32;
    let disk_pen = mb_250_chunks.min(15);
    let reg_pen = ((input.registry_issues as u32) / 10).min(5);
    let cleaner_score = 20u8.saturating_sub((disk_pen + reg_pen).min(20) as u8);

    // 3. Boot & Performance (max 25)
    let excess_startup = input.high_impact_startup_active.saturating_sub(3) as u32;
    let boot_pen = (excess_startup * 3).min(15)
        + if input.hags_or_gamemode_missing { 5 } else { 0 }
        + if input.free_system_drive_pct.is_some_and(|pct| pct < 10.0) {
            5
        } else {
            0
        };
    let boot_perf_score = 25u8.saturating_sub(boot_pen.min(25) as u8);

    // 4. Network & Integrity (max 25)
    let ping_pen = match input.ping_ms {
        None => 8,
        Some(ms) if ms > 80.0 => 8,
        Some(ms) if ms > 45.0 => 3,
        Some(_) => 0,
    };
    let backup_pen = if input.has_restore_point_or_backup {
        0
    } else {
        5
    };
    let network_safety_score = 25u8.saturating_sub((ping_pen + backup_pen).min(25) as u8);

    let total_score =
        (drivers_score + cleaner_score + boot_perf_score + network_safety_score).min(100);
    let grade_label = if total_score >= 90 {
        "Excelente".to_string()
    } else if total_score >= 70 {
        "Bom".to_string()
    } else {
        "Atenção Recomendada".to_string()
    };

    HealthScoreBreakdown {
        total_score,
        drivers_score,
        cleaner_score,
        boot_perf_score,
        network_safety_score,
        grade_label,
        is_partial: false,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CareActionSummary {
    pub id: String,
    pub category: String,
    pub title: String,
    pub detail: String,
    pub auto_fixable: bool,
    pub requires_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OneClickScanReport {
    pub score: HealthScoreBreakdown,
    pub cleaner_preview: CleanPreview,
    pub driver_snapshot: DriverSuiteSnapshot,
    pub tuner_overview: TunerOverview,
    pub active_dns: Vec<String>,
    pub ping_ms: Option<f64>,
    pub free_c_pct: Option<f32>,
    pub recommended_actions: Vec<CareActionSummary>,
    pub scan_issues: Vec<String>,
    pub scan_complete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OneClickFixReport {
    pub cleaner_report: Option<CleanReport>,
    pub tweaks_applied: Vec<String>,
    pub restore_point_message: Option<String>,
    pub new_scan: OneClickScanReport,
}

fn system_drive_free_pct() -> Option<f32> {
    let disks = Disks::new_with_refreshed_list();
    for d in disks.list() {
        let mount = d.mount_point().to_string_lossy().to_ascii_uppercase();
        if mount.starts_with("C:") {
            let total = d.total_space().max(1);
            let avail = d.available_space();
            return Some((avail as f64 / total as f64 * 100.0) as f32);
        }
    }
    None
}

pub async fn run_one_click_scan<F>(app_data_dir: &Path, mut on_progress: F) -> OneClickScanReport
where
    F: FnMut(ScanProgressEvent),
{
    on_progress(ScanProgressEvent {
        module: "care".into(),
        step: "Iniciando varredura paralela de saúde do Windows...".into(),
        pct: 10,
    });

    let cleaner_fut = tokio::task::spawn_blocking(scan_cleaner);
    let drivers_fut = tokio::task::spawn_blocking(scan_local_drivers_and_runtimes);
    let tuner_fut = tokio::task::spawn_blocking(get_tuner_overview);
    let ping_fut = network::probe_latency_ms("1.1.1.1", 1000);
    let dns_fut = tokio::task::spawn_blocking(network::read_active_dns_servers);
    let backup_dir = app_data_dir.to_path_buf();
    let disk_and_backups_fut = tokio::task::spawn_blocking(move || {
        let free_c = system_drive_free_pct();
        let reg_backups =
            pulse_safety::reg_backup::RegBackupManager::new(&backup_dir).list_backups();
        let drv_backups =
            pulse_safety::driver_backup::DriverBackupManager::new(&backup_dir).list_backups();
        (free_c, !reg_backups.is_empty() || !drv_backups.is_empty())
    });

    let (cleaner_res, drivers_res, tuner_res, ping_ms, dns_res, disk_and_backups_res) = tokio::join!(
        cleaner_fut,
        drivers_fut,
        tuner_fut,
        ping_fut,
        dns_fut,
        disk_and_backups_fut
    );

    on_progress(ScanProgressEvent {
        module: "care".into(),
        step: "Calculando Health Score e recomendações...".into(),
        pct: 85,
    });

    let mut scan_issues = Vec::new();
    let cleaner_preview = match cleaner_res {
        Ok(preview) => preview,
        Err(error) => {
            scan_issues.push(format!("Limpeza não avaliada: {error}"));
            CleanPreview {
                categories: Vec::new(),
                registry_findings: Vec::new(),
                total_reclaimable_bytes: 0,
                total_files: 0,
                total_registry_issues: 0,
            }
        }
    };
    let driver_snapshot = match drivers_res {
        Ok(snapshot) => snapshot,
        Err(error) => {
            scan_issues.push(format!("Drivers não avaliados: {error}"));
            DriverSuiteSnapshot {
                devices: Vec::new(),
                gpu_summaries: Vec::new(),
                runtimes: Vec::new(),
                wua: pulse_drivers::wua_search::WuaSearchOutcome::Unavailable {
                    reason: format!("Varredura de drivers interrompida: {error}"),
                },
                total_devices: 0,
                problem_devices_count: 0,
                missing_runtimes_count: 0,
            }
        }
    };
    let tuner_overview = match tuner_res {
        Ok(overview) => overview,
        Err(error) => {
            scan_issues.push(format!("Inicialização e ajustes não avaliados: {error}"));
            TunerOverview {
                startup_items: Vec::new(),
                tweaks: Vec::new(),
                performance: pulse_tuner::PerformanceOverview {
                    total_memory_bytes: 0,
                    available_memory_bytes: 0,
                    wsl_installed: false,
                    wsl_running_distros: Vec::new(),
                },
            }
        }
    };
    let (ping_ms, active_dns) = match (ping_ms, dns_res) {
        (ping, Ok((_, dns))) => (ping, dns),
        (ping, Err(error)) => {
            scan_issues.push(format!("DNS não avaliado: {error}"));
            (ping, Vec::new())
        }
    };
    let (free_c_pct, has_backup) = match disk_and_backups_res {
        Ok(vals) => vals,
        Err(error) => {
            scan_issues.push(format!("Disco e backups não avaliados: {error}"));
            (None, false)
        }
    };

    let generic_display = driver_snapshot
        .devices
        .iter()
        .filter(|d| d.status == pulse_drivers::pnp_inventory::DriverStatus::GenericInbox)
        .count();
    let high_impact_startup_active = tuner_overview
        .startup_items
        .iter()
        .filter(|s| s.enabled && !s.is_microsoft && s.impact == BootImpact::High)
        .count();
    let game_mode_missing = tuner_overview
        .tweaks
        .iter()
        .find(|t| t.id == "windows_game_mode")
        .map(|t| !t.enabled)
        .unwrap_or(false);
    if free_c_pct.is_none() {
        scan_issues.push("Espaço livre do volume do Windows não pôde ser lido.".into());
    }

    let mut score = compute_health_score(&HealthScoreInput {
        problem_devices: driver_snapshot.problem_devices_count,
        generic_display_devices: generic_display,
        missing_runtimes: driver_snapshot.missing_runtimes_count,
        reclaimable_bytes: cleaner_preview.total_reclaimable_bytes,
        registry_issues: cleaner_preview.total_registry_issues,
        high_impact_startup_active,
        hags_or_gamemode_missing: game_mode_missing,
        free_system_drive_pct: free_c_pct,
        ping_ms,
        has_restore_point_or_backup: has_backup,
    });
    score.is_partial = !scan_issues.is_empty();
    if score.is_partial {
        score.total_score = score.total_score.min(74);
        score.grade_label = "Incompleto — leitura pendente".into();
    }

    let mut actions = Vec::new();
    if cleaner_preview.total_reclaimable_bytes > 5 * 1024 * 1024 {
        let mb = cleaner_preview.total_reclaimable_bytes as f64 / 1_048_576.0;
        actions.push(CareActionSummary {
            id: "clean_disk".into(),
            category: "Limpeza".into(),
            title: format!("Liberar {mb:.1} MB de temporários e caches seguros"),
            detail: format!(
                "{} arquivos encontrados sem risco a dados pessoais.",
                cleaner_preview.total_files
            ),
            auto_fixable: true,
            requires_admin: false,
        });
    }
    if cleaner_preview.total_registry_issues > 0 {
        actions.push(CareActionSummary {
            id: "clean_registry".into(),
            category: "Registro Seguro".into(),
            title: format!(
                "Limpar {} entradas órfãs de aplicativos removidos",
                cleaner_preview.total_registry_issues
            ),
            detail: "Gera backup .reg automático no Centro de Resgate antes de aplicar.".into(),
            auto_fixable: true,
            requires_admin: false,
        });
    }
    if driver_snapshot.problem_devices_count > 0 {
        actions.push(CareActionSummary {
            id: "driver_problems".into(),
            category: "Drivers".into(),
            title: format!(
                "{} dispositivo(s) com erro no Gerenciador de Dispositivos",
                driver_snapshot.problem_devices_count
            ),
            detail: "Abra a aba Drivers & Runtimes para buscar driver WHQL oficial.".into(),
            auto_fixable: false,
            requires_admin: true,
        });
    }
    if driver_snapshot.missing_runtimes_count > 0 {
        actions.push(CareActionSummary {
            id: "missing_runtimes".into(),
            category: "Runtimes Gamer".into(),
            title: format!(
                "{} runtime(s) ausente(s) (VC++ / DirectX / .NET / WebView2)",
                driver_snapshot.missing_runtimes_count
            ),
            detail: "Instale em 1 clique na aba Drivers & Runtimes via Winget oficial.".into(),
            auto_fixable: false,
            requires_admin: false,
        });
    }
    if high_impact_startup_active > 3 {
        actions.push(CareActionSummary {
            id: "startup_heavy".into(),
            category: "Boot".into(),
            title: format!("{high_impact_startup_active} apps pesados iniciando com o Windows"),
            detail: "Desative itens dispensáveis em Acelerar & Boot sem apagar do sistema.".into(),
            auto_fixable: false,
            requires_admin: false,
        });
    }
    if game_mode_missing {
        actions.push(CareActionSummary {
            id: "enable_game_mode".into(),
            category: "Performance".into(),
            title: "Ativar Modo de Jogo do Windows".into(),
            detail: "Melhora prioridade de entrega de frames em tela cheia.".into(),
            auto_fixable: true,
            requires_admin: false,
        });
    }

    on_progress(ScanProgressEvent {
        module: "care".into(),
        step: "Varredura concluída.".into(),
        pct: 100,
    });

    OneClickScanReport {
        score,
        cleaner_preview,
        driver_snapshot,
        tuner_overview,
        active_dns,
        ping_ms,
        free_c_pct,
        recommended_actions: actions,
        scan_complete: scan_issues.is_empty(),
        scan_issues,
    }
}

pub async fn apply_one_click_care(
    clean_category_ids: Vec<String>,
    enable_safe_tweaks: bool,
    create_rp_if_admin: bool,
    app_data_dir: &Path,
) -> OneClickFixReport {
    let rp_msg = if create_rp_if_admin && is_elevated() {
        let rp = tokio::task::spawn_blocking(|| {
            create_restore_point("SystemPulse — Antes do 1-Click Care")
        })
        .await
        .ok();
        rp.map(|r| r.message)
    } else {
        None
    };

    let cleaner_report = if !clean_category_ids.is_empty() {
        let dir = app_data_dir.to_path_buf();
        let ids = clean_category_ids;
        tokio::task::spawn_blocking(move || execute_cleaner(&ids, &dir))
            .await
            .ok()
    } else {
        None
    };

    let mut tweaks_applied = Vec::new();
    if enable_safe_tweaks {
        let dir = app_data_dir.to_path_buf();
        if let Ok(Ok(msg)) = tokio::task::spawn_blocking({
            let dir = dir.clone();
            move || apply_system_tweak("windows_game_mode", true, &dir)
        })
        .await
        {
            tweaks_applied.push(msg);
        }
        if let Ok(Ok(msg)) = tokio::task::spawn_blocking({
            let dir = dir.clone();
            move || apply_system_tweak("privacy_telemetry_safe", true, &dir)
        })
        .await
        {
            tweaks_applied.push(msg);
        }
    }

    let new_scan = run_one_click_scan(app_data_dir, |_| {}).await;
    let audit_dir = app_data_dir.to_path_buf();
    let cleaner_summary = cleaner_report.as_ref().map(|report| {
        format!(
            "{} arquivos removidos; {} bytes liberados; {} arquivos bloqueados",
            report.files_deleted, report.bytes_freed, report.files_skipped_locked
        )
    });
    let tweaks_for_audit = tweaks_applied.clone();
    let _ = tokio::task::spawn_blocking(move || {
        if let Some(summary) = cleaner_summary {
            let _ = pulse_safety::change_history::record_change(
                &audit_dir,
                "one_click_cleaner",
                &summary,
                true,
                false,
                None,
            );
        }
        for tweak in &tweaks_for_audit {
            let _ = pulse_safety::change_history::record_change(
                &audit_dir,
                "system_tweak",
                tweak,
                true,
                true,
                Some("Desative o mesmo ajuste na página Acelerar & Boot."),
            );
        }
    })
    .await;
    OneClickFixReport {
        cleaner_report,
        tweaks_applied,
        restore_point_message: rp_msg,
        new_scan,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_health_score_excellent_when_clean() {
        let score = compute_health_score(&HealthScoreInput {
            problem_devices: 0,
            generic_display_devices: 0,
            missing_runtimes: 0,
            reclaimable_bytes: 0,
            registry_issues: 0,
            high_impact_startup_active: 1,
            hags_or_gamemode_missing: false,
            free_system_drive_pct: Some(50.0),
            ping_ms: Some(15.0),
            has_restore_point_or_backup: true,
        });
        assert_eq!(score.total_score, 100);
        assert_eq!(score.grade_label, "Excelente");
        assert!(!score.is_partial);
    }
}
