use pulse_toolbox::disk_analyzer::scan_large_files;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn temp_dir(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("systempulse_tb_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn disk_analyzer_filters_by_min_bytes_and_sorts_descending() {
    let dir = temp_dir("sort");
    std::fs::write(dir.join("small.bin"), vec![0u8; 64]).unwrap();
    std::fs::write(dir.join("medium.bin"), vec![0u8; 512]).unwrap();
    std::fs::write(dir.join("large.bin"), vec![0u8; 2048]).unwrap();

    let cancel = AtomicBool::new(false);
    let report = scan_large_files(&dir, 400, 10, &cancel);
    assert_eq!(report.files_scanned, 3);
    assert_eq!(report.top_files.len(), 2);
    assert_eq!(report.top_files[0].name, "large.bin");
    assert_eq!(report.top_files[1].name, "medium.bin");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disk_analyzer_stops_immediately_when_cancelled() {
    let dir = temp_dir("cancel");
    std::fs::write(dir.join("a.bin"), vec![0u8; 1024]).unwrap();
    let cancel = AtomicBool::new(true);
    let report = scan_large_files(&dir, 100, 10, &cancel);
    assert!(report.cancelled);
    assert_eq!(report.files_scanned, 0);
    let _ = std::fs::remove_dir_all(&dir);
}
