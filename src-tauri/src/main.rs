#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        match systempulse_lib::run_self_test() {
            Ok(json) => {
                println!("{json}");
                if let Ok(exe) = std::env::current_exe() {
                    if let Some(dir) = exe.parent() {
                        let _ = std::fs::write(dir.join("self_test_report.json"), &json);
                    }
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
