use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

pub fn is_reparse_or_symlink(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

#[derive(Debug, Clone, Default)]
pub struct WalkStats {
    pub bytes: u64,
    pub files: u64,
    pub sample_paths: Vec<PathBuf>,
}

pub fn scan_directory_safe(root: &Path, min_age: Duration, max_samples: usize) -> WalkStats {
    let mut stats = WalkStats::default();
    if !root.exists() {
        return stats;
    }
    let Ok(root_meta) = fs::symlink_metadata(root) else {
        return stats;
    };
    if is_reparse_or_symlink(&root_meta) || !root_meta.is_dir() {
        return stats;
    }

    let now = SystemTime::now();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if is_reparse_or_symlink(&meta) {
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() {
                let age_ok = if min_age.is_zero() {
                    true
                } else {
                    meta.modified()
                        .ok()
                        .and_then(|m| now.duration_since(m).ok())
                        .map(|d| d >= min_age)
                        .unwrap_or(false)
                };
                if age_ok {
                    stats.files += 1;
                    stats.bytes = stats.bytes.saturating_add(meta.len());
                    if stats.sample_paths.len() < max_samples {
                        stats.sample_paths.push(path);
                    }
                }
            }
        }
    }

    stats
}

#[derive(Debug, Clone, Default)]
pub struct DeleteStats {
    pub bytes_freed: u64,
    pub files_deleted: u64,
    pub files_skipped_locked: u64,
}

pub fn clean_directory_safe(root: &Path, min_age: Duration) -> DeleteStats {
    let mut stats = DeleteStats::default();
    if !root.exists() {
        return stats;
    }
    let Ok(root_meta) = fs::symlink_metadata(root) else {
        return stats;
    };
    if is_reparse_or_symlink(&root_meta) || !root_meta.is_dir() {
        return stats;
    }

    let now = SystemTime::now();
    let mut dirs_to_prune = Vec::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if is_reparse_or_symlink(&meta) {
                continue;
            }
            if meta.is_dir() {
                dirs_to_prune.push(path.clone());
                stack.push(path);
            } else if meta.is_file() {
                let age_ok = if min_age.is_zero() {
                    true
                } else {
                    meta.modified()
                        .ok()
                        .and_then(|m| now.duration_since(m).ok())
                        .map(|d| d >= min_age)
                        .unwrap_or(false)
                };
                if age_ok {
                    let len = meta.len();
                    if fs::remove_file(&path).is_ok() {
                        stats.files_deleted += 1;
                        stats.bytes_freed = stats.bytes_freed.saturating_add(len);
                    } else {
                        stats.files_skipped_locked += 1;
                    }
                }
            }
        }
    }

    // Attempt to remove now-empty subdirectories bottom-up (never removes `root` itself)
    for d in dirs_to_prune.into_iter().rev() {
        let _ = fs::remove_dir(d);
    }

    stats
}
