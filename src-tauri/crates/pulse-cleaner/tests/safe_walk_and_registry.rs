use pulse_cleaner::disk_walk::{clean_directory_safe, scan_directory_safe};
use pulse_cleaner::registry_safe::extract_executable_path;
use std::path::PathBuf;
use std::time::Duration;

fn temp_sandbox(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("systempulse_clean_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn disk_walk_respects_min_age_and_ignores_reparse_points() {
    let root = temp_sandbox("age_and_junction");
    let recent_file = root.join("fresh.tmp");
    std::fs::write(&recent_file, vec![b'a'; 128]).unwrap();

    // With min_age = 1 hour, brand-new file must NOT be selected or deleted
    let scan_old = scan_directory_safe(&root, Duration::from_secs(3600), 10);
    assert_eq!(scan_old.files, 0);
    assert_eq!(scan_old.bytes, 0);

    // With min_age = 0, file IS selected and cleaned
    let scan_all = scan_directory_safe(&root, Duration::ZERO, 10);
    assert_eq!(scan_all.files, 1);
    assert_eq!(scan_all.bytes, 128);

    let outside = temp_sandbox("outside_target");
    let sacred_file = outside.join("keep_me.txt");
    std::fs::write(&sacred_file, b"do not delete").unwrap();

    // Create directory junction inside `root` pointing to `outside` (mklink /J works without admin)
    let junction = root.join("junction_out");
    let _ = std::process::Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &junction.to_string_lossy(),
            &outside.to_string_lossy(),
        ])
        .output();

    let clean_stats = clean_directory_safe(&root, Duration::ZERO);
    assert_eq!(clean_stats.files_deleted, 1);
    assert!(
        sacred_file.exists(),
        "Junction target must NEVER be deleted!"
    );

    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn extracts_quoted_and_unquoted_registry_executable_paths() {
    assert_eq!(
        extract_executable_path("\"C:\\Program Files\\MyApp\\app.exe\" --minimized"),
        Some("C:\\Program Files\\MyApp\\app.exe".into())
    );
    assert_eq!(
        extract_executable_path("C:\\Tools\\helper.exe /silent"),
        Some("C:\\Tools\\helper.exe".into())
    );
    assert_eq!(extract_executable_path("rundll32.exe shell32.dll"), None);
}
