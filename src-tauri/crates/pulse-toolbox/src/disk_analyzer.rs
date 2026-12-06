use pulse_common::{hidden_command, to_wide_null};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::{
    SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
    SHFILEOPSTRUCTW,
};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LargeFileEntry {
    pub path: String,
    pub name: String,
    pub parent_dir: String,
    pub size_bytes: u64,
    pub extension: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskAnalysisReport {
    pub root_path: String,
    pub files_scanned: u64,
    pub total_large_bytes: u64,
    pub cancelled: bool,
    pub top_files: Vec<LargeFileEntry>,
}

pub fn scan_large_files(
    root: &Path,
    min_bytes: u64,
    max_results: usize,
    cancel: &AtomicBool,
) -> DiskAnalysisReport {
    let mut files_scanned = 0u64;
    let mut entries: Vec<LargeFileEntry> = Vec::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let lower_dir = dir.to_string_lossy().to_ascii_lowercase();
        if lower_dir.ends_with(r"\windows\winsxs") || lower_dir.ends_with(r"\$recycle.bin") {
            continue;
        }

        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for item in rd.flatten() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let p = item.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink()
                || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
            {
                continue;
            }
            if meta.is_dir() {
                stack.push(p);
            } else if meta.is_file() {
                files_scanned += 1;
                let len = meta.len();
                if len >= min_bytes {
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_string();
                    let parent_dir = p
                        .parent()
                        .map(|pp| pp.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let extension = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    entries.push(LargeFileEntry {
                        path: p.to_string_lossy().to_string(),
                        name,
                        parent_dir,
                        size_bytes: len,
                        extension,
                    });
                }
            }
        }
    }

    entries.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    entries.truncate(max_results);
    let total_large_bytes = entries.iter().map(|e| e.size_bytes).sum();

    DiskAnalysisReport {
        root_path: root.to_string_lossy().to_string(),
        files_scanned,
        total_large_bytes,
        cancelled: cancel.load(Ordering::Relaxed),
        top_files: entries,
    }
}

pub fn default_analysis_root() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users"))
}

pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err("Arquivo não encontrado no disco.".into());
    }
    hidden_command("explorer.exe")
        .arg(format!("/select,{}", path))
        .spawn()
        .map_err(|e| format!("Falha ao abrir Explorer: {e}"))?;
    Ok(())
}

/// Sends a file safely to the Windows Recycle Bin (`FOF_ALLOWUNDO`), never permanent delete.
pub fn move_to_recycle_bin(path: &str) -> Result<(), String> {
    if !Path::new(path).exists() {
        return Err("Arquivo não encontrado.".into());
    }
    // SHFileOperationW requires a double-null-terminated UTF-16 string
    let mut wide = to_wide_null(path);
    wide.push(0);

    unsafe {
        let mut op = SHFILEOPSTRUCTW {
            hwnd: Default::default(),
            wFunc: FO_DELETE,
            pFrom: PCWSTR(wide.as_ptr()),
            pTo: PCWSTR::null(),
            fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0 | FOF_SILENT.0) as u16,
            fAnyOperationsAborted: false.into(),
            hNameMappings: std::ptr::null_mut(),
            lpszProgressTitle: PCWSTR::null(),
        };
        let ret = SHFileOperationW(&mut op);
        if ret != 0 || op.fAnyOperationsAborted.as_bool() {
            return Err(format!("Falha ao mover arquivo para a Lixeira (código {ret})."));
        }
    }
    Ok(())
}
