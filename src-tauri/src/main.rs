#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

fn parse_output_arg(args: &[String]) -> Option<PathBuf> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--output" {
            return iter.next().map(PathBuf::from);
        }
        if let Some(value) = arg.strip_prefix("--output=") {
            if !value.is_empty() {
                return Some(PathBuf::from(value));
            }
        }
    }
    None
}

fn main() {
    let app_dir = pulse_safety::snapshot::SnapshotManager::default_app_dir();
    systempulse_lib::init_logging(&app_dir);
    systempulse_lib::install_panic_hook(app_dir.clone());

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--scheduled-maintenance") {
        let report = pulse_cleaner::run_scheduled_user_temp_cleanup();
        if let Err(err) = pulse_safety::change_history::record_change(
            &app_dir,
            "scheduled_maintenance",
            &format!(
                "{} arquivos removidos; {} bytes liberados",
                report.files_deleted, report.bytes_freed
            ),
            true,
            false,
            None,
        ) {
            tracing::warn!("Failed to record scheduled maintenance change history: {err}");
        }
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
                let report_path = parse_output_arg(&args)
                    .unwrap_or_else(|| app_dir.join("reports").join("self_test_report.json"));
                if let Some(parent) = report_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        if let Err(err) = std::fs::create_dir_all(parent) {
                            tracing::error!(
                                path = %parent.display(),
                                "Failed to create self-test report directory: {err}"
                            );
                        }
                    }
                }
                if let Err(err) = std::fs::write(&report_path, &json) {
                    tracing::error!(
                        path = %report_path.display(),
                        "Failed to write self-test report: {err}"
                    );
                    eprintln!(
                        "SELF-TEST WARNING: failed to write report to {}: {err}",
                        report_path.display()
                    );
                } else {
                    tracing::info!(
                        path = %report_path.display(),
                        "Wrote self-test report"
                    );
                }
                std::process::exit(0);
            }
            Err(err) => {
                tracing::error!("Self-test failed: {err}");
                eprintln!("SELF-TEST ERROR: {err}");
                std::process::exit(1);
            }
        }
    }

    systempulse_lib::run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_output_arg_supports_space_and_equals_forms() {
        let args_space = vec![
            "systempulse.exe".to_string(),
            "--self-test".to_string(),
            "--output".to_string(),
            r"C:\Temp\report.json".to_string(),
        ];
        assert_eq!(
            parse_output_arg(&args_space),
            Some(PathBuf::from(r"C:\Temp\report.json"))
        );

        let args_eq = vec![
            "systempulse.exe".to_string(),
            "--self-test".to_string(),
            "--output=custom_report.json".to_string(),
        ];
        assert_eq!(
            parse_output_arg(&args_eq),
            Some(PathBuf::from("custom_report.json"))
        );

        let args_none = vec!["systempulse.exe".to_string(), "--self-test".to_string()];
        assert_eq!(parse_output_arg(&args_none), None);
    }
}
