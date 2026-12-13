#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--scheduled-maintenance") {
        let report = pulse_cleaner::run_scheduled_user_temp_cleanup();
        let app_dir = pulse_safety::snapshot::SnapshotManager::default_app_dir();
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
            "scheduled_maintenance",
            &format!(
                "{} arquivos removidos; {} bytes liberados",
                report.files_deleted, report.bytes_freed
            ),
            true,
            false,
            None,
        );
        println!(
            "{}",
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".into())
        );
        std::process::exit(0);
    }
    if args.iter().any(|a| a == "--check" || a == "--report") {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        match systempulse_lib::run_self_test() {
            Ok(json) => {
                let mut report: serde_json::Value = match serde_json::from_str(&json) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("Não foi possível montar o relatório: {error}");
                        std::process::exit(3);
                    }
                };
                let problem_devices = report
                    .get("pnp_problem_devices")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let reclaimable = report
                    .get("cleaner_reclaimable_bytes")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let needs_attention = problem_devices > 0 || reclaimable >= 2 * 1024 * 1024 * 1024;
                if let Some(object) = report.as_object_mut() {
                    object.insert(
                        "assessment".into(),
                        serde_json::Value::String(
                            if needs_attention { "attention" } else { "ok" }.into(),
                        ),
                    );
                }
                let output = serde_json::to_string_pretty(&report).unwrap_or(json);
                println!("{output}");
                if args.iter().any(|a| a == "--check") && needs_attention {
                    std::process::exit(1);
                }
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("CHECK ERROR: {err}");
                std::process::exit(3);
            }
        }
    }
    if args.iter().any(|a| a == "--self-test") {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        match systempulse_lib::run_self_test() {
            Ok(json) => {
                println!("{json}");
                let written_near_exe = std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(|dir| dir.join("self_test_report.json")))
                    .map(|path| std::fs::write(&path, &json).is_ok())
                    .unwrap_or(false);
                if !written_near_exe {
                    let fallback = pulse_safety::snapshot::SnapshotManager::default_app_dir()
                        .join("self_test_report.json");
                    let _ = std::fs::write(fallback, &json);
                }
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("SELF-TEST ERROR: {err}");
                std::process::exit(1);
            }
        }
    }

    systempulse_lib::run();
}
