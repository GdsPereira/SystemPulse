use systempulse_lib::care_orchestrator::{compute_health_score, HealthScoreInput};

#[test]
fn health_score_perfect_and_clamped_extremes() {
    let perfect = compute_health_score(&HealthScoreInput {
        problem_devices: 0,
        generic_display_devices: 0,
        missing_runtimes: 0,
        reclaimable_bytes: 0,
        registry_issues: 0,
        high_impact_startup_active: 1,
        hags_or_gamemode_missing: false,
        free_system_drive_pct: Some(45.0),
        ping_ms: Some(14.0),
        has_restore_point_or_backup: true,
    });
    assert_eq!(perfect.total_score, 100);
    assert_eq!(perfect.drivers_score, 30);
    assert_eq!(perfect.cleaner_score, 20);
    assert_eq!(perfect.boot_perf_score, 25);
    assert_eq!(perfect.network_safety_score, 25);
    assert_eq!(perfect.grade_label, "Excelente");

    let worst = compute_health_score(&HealthScoreInput {
        problem_devices: 10,
        generic_display_devices: 4,
        missing_runtimes: 8,
        reclaimable_bytes: 20 * 1024 * 1024 * 1024,
        registry_issues: 200,
        high_impact_startup_active: 20,
        hags_or_gamemode_missing: true,
        free_system_drive_pct: Some(3.0),
        ping_ms: None,
        has_restore_point_or_backup: false,
    });
    assert!(worst.total_score <= 15);
    assert_eq!(worst.drivers_score, 0);
    assert_eq!(worst.cleaner_score, 0);
    assert_eq!(worst.boot_perf_score, 0);
    assert_eq!(worst.grade_label, "Atenção Recomendada");
}
