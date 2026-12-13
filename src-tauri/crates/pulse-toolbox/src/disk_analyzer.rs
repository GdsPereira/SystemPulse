use pulse_common::{hidden_command, to_wide_null};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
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

    entries.sort_by_key(|b| std::cmp::Reverse(b.size_bytes));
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

fn normalize_windows_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Caminho inválido ou vazio.".into());
    }
    if trimmed.contains('\0') {
        return Err("Caminho contém caracteres nulos inválidos.".into());
    }

    let stripped = trimmed
        .strip_prefix(r"\\?\")
        .or_else(|| trimmed.strip_prefix(r"//?/"))
        .unwrap_or(trimmed);

    let p = Path::new(stripped);
    if !p.is_absolute() {
        return Err(format!(
            "Caminho relativo não é permitido para exclusão segura: '{raw}'."
        ));
    }

    let mut normalized = PathBuf::new();
    let mut normal_depth = 0usize;

    for comp in p.components() {
        match comp {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                    let letter = (drive as char).to_ascii_uppercase();
                    normalized.push(format!("{letter}:"));
                }
                _ => {
                    return Err(format!(
                        "Tipo de caminho não suportado para exclusão segura: '{raw}'."
                    ));
                }
            },
            Component::RootDir => normalized.push(std::path::MAIN_SEPARATOR_STR),
            Component::CurDir => {}
            Component::ParentDir => {
                if normal_depth == 0 {
                    return Err(format!(
                        "Caminho tenta escapar da raiz da unidade: '{raw}'."
                    ));
                }
                normalized.pop();
                normal_depth -= 1;
            }
            Component::Normal(part) => {
                normalized.push(part);
                normal_depth += 1;
            }
        }
    }

    if normal_depth == 0 {
        return Err(format!(
            "Não é permitido excluir a raiz de uma unidade: '{}'.",
            normalized.display()
        ));
    }

    Ok(normalized)
}

fn protected_system_roots() -> Vec<String> {
    let mut roots = vec![
        r"c:\windows".to_string(),
        r"c:\program files".to_string(),
        r"c:\program files (x86)".to_string(),
        r"c:\programdata".to_string(),
    ];

    for var in [
        "SystemRoot",
        "WINDIR",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ] {
        if let Ok(val) = std::env::var(var) {
            let clean = val
                .trim()
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_ascii_lowercase();
            if !clean.is_empty() && !roots.contains(&clean) {
                roots.push(clean);
            }
        }
    }

    roots
}

/// Validates that a path is safe to send to the Windows Recycle Bin:
/// rejects empty/relative paths, drive roots, and protected Windows system directories.
pub fn validate_recycle_bin_path(path: &str) -> Result<PathBuf, String> {
    let normalized = normalize_windows_path(path)?;
    let norm_lower = normalized
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();

    for prot in protected_system_roots() {
        if norm_lower == prot || norm_lower.starts_with(&format!("{prot}\\")) {
            return Err(format!(
                "Operação bloqueada: '{}' está dentro de um diretório protegido do sistema.",
                normalized.display()
            ));
        }
    }

    Ok(normalized)
}

/// Sends a file safely to the Windows Recycle Bin (`FOF_ALLOWUNDO`), never permanent delete.
pub fn move_to_recycle_bin(path: &str) -> Result<(), String> {
    let validated = validate_recycle_bin_path(path)?;
    if !validated.exists() {
        return Err("Arquivo não encontrado.".into());
    }

    // Re-validate after canonicalizing to block symlinks/junctions targeting protected directories.
    let canonical = fs::canonicalize(&validated)
        .map_err(|e| format!("Falha ao resolver caminho canônico: {e}"))?;
    let safe_canonical = validate_recycle_bin_path(&canonical.to_string_lossy())?;
    let safe_str = safe_canonical.to_string_lossy();

    // SHFileOperationW requires a double-null-terminated UTF-16 string
    let mut wide = to_wide_null(&safe_str);
    wide.push(0);

    unsafe {
        let mut op = SHFILEOPSTRUCTW {
            hwnd: Default::default(),
            wFunc: FO_DELETE,
            pFrom: PCWSTR(wide.as_ptr()),
            pTo: PCWSTR::null(),
            fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0 | FOF_SILENT.0)
                as u16,
            fAnyOperationsAborted: false.into(),
            hNameMappings: std::ptr::null_mut(),
            lpszProgressTitle: PCWSTR::null(),
        };
        let ret = SHFileOperationW(&mut op);
        if ret != 0 || op.fAnyOperationsAborted.as_bool() {
            return Err(format!(
                "Falha ao mover arquivo para a Lixeira (código {ret})."
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_recycle_bin_path;

    #[test]
    fn rejects_windows_system_paths() {
        assert!(validate_recycle_bin_path(r"C:\Windows\System32\cmd.exe").is_err());
        assert!(validate_recycle_bin_path(r"c:\windows").is_err());
        assert!(validate_recycle_bin_path(r"C:\Program Files\App\app.exe").is_err());
        assert!(validate_recycle_bin_path(r"C:\Program Files (x86)\App\app.exe").is_err());
        assert!(validate_recycle_bin_path(r"C:\ProgramData\Microsoft\foo.dat").is_err());
    }

    #[test]
    fn rejects_relative_and_traversal_paths() {
        assert!(validate_recycle_bin_path(r"..\foo").is_err());
        assert!(validate_recycle_bin_path("foo.txt").is_err());
        assert!(validate_recycle_bin_path(r"\Windows\System32\cmd.exe").is_err());
        assert!(validate_recycle_bin_path(r"C:\Users\me\..\..\Windows\System32\cmd.exe").is_err());
    }

    #[test]
    fn rejects_drive_roots() {
        assert!(validate_recycle_bin_path(r"C:\").is_err());
        assert!(validate_recycle_bin_path(r"D:\").is_err());
        assert!(validate_recycle_bin_path(r"\\?\C:\").is_err());
    }

    #[test]
    fn accepts_normal_user_file_path() {
        let res = validate_recycle_bin_path(r"C:\Users\Example\Downloads\archive.zip");
        assert!(
            res.is_ok(),
            "expected user file path to be accepted: {res:?}"
        );
    }
}
