use crate::disk_walk::{clean_directory_safe, scan_directory_safe};
use std::path::PathBuf;
use std::time::Duration;
use sysinfo::{ProcessesToUpdate, System};

#[derive(Debug, Clone)]
pub struct BrowserCacheTarget {
    pub id: String,
    pub browser_name: String,
    pub exe_name: &'static str,
    pub cache_dirs: Vec<PathBuf>,
    pub is_running: bool,
    pub bytes: u64,
    pub files: u64,
}

fn collect_chromium_profile_caches(user_data: &PathBuf) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if !user_data.exists() {
        return out;
    }
    let cache_subdirs = [
        "Cache",
        r"Code Cache",
        "GPUCache",
        "DawnGraphiteCache",
        "DawnWebGPUCache",
        r"Service Worker\CacheStorage",
    ];
    let Ok(entries) = std::fs::read_dir(user_data) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name == "default" || name.starts_with("profile ") || name == "guest profile" {
            for sub in cache_subdirs {
                let target = p.join(sub);
                if target.exists() {
                    out.push(target);
                }
            }
        }
    }
    // Also check ShaderCache at User Data root
    let root_shader = user_data.join("ShaderCache");
    if root_shader.exists() {
        out.push(root_shader);
    }
    out
}

fn collect_firefox_caches(local_profiles: &PathBuf) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if !local_profiles.exists() {
        return out;
    }
    let Ok(entries) = std::fs::read_dir(local_profiles) else {
        return out;
    };
    for entry in entries.flatten() {
        let cache2 = entry.path().join("cache2").join("entries");
        if cache2.exists() {
            out.push(cache2);
        }
    }
    out
}

pub fn scan_browser_caches() -> Vec<BrowserCacheTarget> {
    let local_app = dirs::cache_dir().unwrap_or_else(|| {
        std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_default()
    });
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let running_exes: Vec<String> = sys
        .processes()
        .values()
        .map(|p| p.name().to_string_lossy().to_ascii_lowercase())
        .collect();

    let browsers: Vec<(&str, &str, &str, Vec<PathBuf>)> = vec![
        (
            "browser_chrome",
            "Google Chrome (Cache Seguro)",
            "chrome.exe",
            collect_chromium_profile_caches(
                &local_app.join("Google").join("Chrome").join("User Data"),
            ),
        ),
        (
            "browser_edge",
            "Microsoft Edge (Cache Seguro)",
            "msedge.exe",
            collect_chromium_profile_caches(
                &local_app.join("Microsoft").join("Edge").join("User Data"),
            ),
        ),
        (
            "browser_brave",
            "Brave Browser (Cache Seguro)",
            "brave.exe",
            collect_chromium_profile_caches(
                &local_app
                    .join("BraveSoftware")
                    .join("Brave-Browser")
                    .join("User Data"),
            ),
        ),
        (
            "browser_firefox",
            "Mozilla Firefox (Cache2 Seguro)",
            "firefox.exe",
            collect_firefox_caches(&local_app.join("Mozilla").join("Firefox").join("Profiles")),
        ),
    ];

    let mut targets = Vec::new();
    for (id, name, exe, dirs_list) in browsers {
        if dirs_list.is_empty() {
            continue;
        }
        let is_running = running_exes.iter().any(|e| e == exe);
        let mut bytes = 0u64;
        let mut files = 0u64;
        for d in &dirs_list {
            let st = scan_directory_safe(d, Duration::ZERO, 0);
            bytes = bytes.saturating_add(st.bytes);
            files = files.saturating_add(st.files);
        }
        if bytes > 0 || files > 0 {
            targets.push(BrowserCacheTarget {
                id: id.to_string(),
                browser_name: name.to_string(),
                exe_name: exe,
                cache_dirs: dirs_list,
                is_running,
                bytes,
                files,
            });
        }
    }

    targets
}

pub fn clean_browser_target(target: &BrowserCacheTarget) -> (u64, u64, u64) {
    let mut freed = 0u64;
    let mut deleted = 0u64;
    let mut skipped = 0u64;
    for dir in &target.cache_dirs {
        let st = clean_directory_safe(dir, Duration::ZERO);
        freed = freed.saturating_add(st.bytes_freed);
        deleted = deleted.saturating_add(st.files_deleted);
        skipped = skipped.saturating_add(st.files_skipped_locked);
    }
    (freed, deleted, skipped)
}
