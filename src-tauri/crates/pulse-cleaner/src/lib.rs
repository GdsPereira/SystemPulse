pub mod browsers;
pub mod disk_walk;
pub mod recycle_bin;
pub mod registry_safe;

use browsers::{clean_browser_target, scan_browser_caches};
use disk_walk::{clean_directory_safe, scan_directory_safe};
use pulse_common::is_elevated;
use pulse_safety::reg_backup::RegBackupManager;
use registry_safe::{delete_findings_with_backup, scan_safe_registry, SafeRegistryFinding};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CleanRiskLevel {
    Safe,
    Browser,
    OptionalShader,
    RegistrySafe,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanCategoryItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub risk_level: CleanRiskLevel,
    pub bytes: u64,
    pub item_count: u64,
    pub requires_admin: bool,
    pub browser_running: bool,
    pub selected_by_default: bool,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanPreview {
    pub categories: Vec<CleanCategoryItem>,
    pub registry_findings: Vec<SafeRegistryFinding>,
    pub total_reclaimable_bytes: u64,
    pub total_files: u64,
    pub total_registry_issues: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanReport {
    pub bytes_freed: u64,
    pub files_deleted: u64,
    pub files_skipped_locked: u64,
    pub registry_removed: usize,
    pub registry_skipped: usize,
    pub reg_backup_id: Option<String>,
    pub messages: Vec<String>,
}

struct DiskTargetDef {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    risk_level: CleanRiskLevel,
    requires_admin: bool,
    selected_by_default: bool,
    min_age: Duration,
    paths: Vec<PathBuf>,
}

fn build_disk_targets_with_env(
    local_app_env: Option<&str>,
    user_temp: PathBuf,
    win_dir_env: Option<&str>,
) -> Vec<DiskTargetDef> {
    let local_app: Option<PathBuf> = local_app_env
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let win_dir: PathBuf = win_dir_env
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));

    let mut windows_temp_paths = vec![win_dir.join("Temp"), win_dir.join("Minidump")];
    if let Some(ref local) = local_app {
        windows_temp_paths.push(local.join("CrashDumps"));
    }
    windows_temp_paths.push(PathBuf::from(
        r"C:\ProgramData\Microsoft\Windows\WER\ReportArchive",
    ));

    let mut targets = vec![
        DiskTargetDef {
            id: "user_temp",
            name: "Arquivos Temporários do Usuário",
            description:
                "Limpa arquivos antigos (>24h) em %TEMP% sem afetar instalações em andamento.",
            risk_level: CleanRiskLevel::Safe,
            requires_admin: false,
            selected_by_default: true,
            min_age: Duration::from_secs(24 * 3600),
            paths: vec![user_temp],
        },
        DiskTargetDef {
            id: "windows_temp",
            name: "Temporários e Logs do Windows",
            description: "Arquivos antigos em C:\\Windows\\Temp, Logs e relatórios WER de falhas.",
            risk_level: CleanRiskLevel::Safe,
            requires_admin: true,
            selected_by_default: true,
            min_age: Duration::from_secs(24 * 3600),
            paths: windows_temp_paths,
        },
        DiskTargetDef {
            id: "windows_update_cache",
            name: "Cache de Downloads do Windows Update",
            description: "Instaladores antigos já aplicados em SoftwareDistribution\\Download.",
            risk_level: CleanRiskLevel::Safe,
            requires_admin: true,
            selected_by_default: false,
            min_age: Duration::from_secs(48 * 3600),
            paths: vec![win_dir.join("SoftwareDistribution").join("Download")],
        },
    ];

    if let Some(ref local) = local_app {
        targets.push(DiskTargetDef {
            id: "gpu_shader_cache",
            name: "Caches de Shaders DirectX / GPU",
            description:
                "Opcional: libera espaço, mas jogos podem recompilar shaders na próxima abertura.",
            risk_level: CleanRiskLevel::OptionalShader,
            requires_admin: false,
            selected_by_default: false,
            min_age: Duration::ZERO,
            paths: vec![
                local.join("D3DSCache"),
                local.join("NVIDIA").join("DXCache"),
                local.join("NVIDIA").join("GLCache"),
                local.join("AMD").join("DxCache"),
            ],
        });
    }

    targets
}

fn build_disk_targets() -> Vec<DiskTargetDef> {
    let local_app = std::env::var("LOCALAPPDATA").ok();
    let win_dir = std::env::var("WINDIR").ok();
    build_disk_targets_with_env(
        local_app.as_deref(),
        std::env::temp_dir(),
        win_dir.as_deref(),
    )
}

pub fn scan_cleaner() -> CleanPreview {
    let mut categories = Vec::new();
    let mut total_reclaimable_bytes = 0u64;
    let mut total_files = 0u64;

    for def in build_disk_targets() {
        let mut bytes = 0u64;
        let mut files = 0u64;
        let mut valid_paths = Vec::new();
        for p in &def.paths {
            if p.exists() {
                let st = scan_directory_safe(p, def.min_age, 0);
                bytes = bytes.saturating_add(st.bytes);
                files = files.saturating_add(st.files);
                valid_paths.push(p.to_string_lossy().to_string());
            }
        }
        total_reclaimable_bytes = total_reclaimable_bytes.saturating_add(bytes);
        total_files = total_files.saturating_add(files);
        categories.push(CleanCategoryItem {
            id: def.id.to_string(),
            name: def.name.to_string(),
            description: def.description.to_string(),
            risk_level: def.risk_level,
            bytes,
            item_count: files,
            requires_admin: def.requires_admin,
            browser_running: false,
            selected_by_default: def.selected_by_default,
            paths: valid_paths,
        });
    }

    for b in scan_browser_caches() {
        total_reclaimable_bytes = total_reclaimable_bytes.saturating_add(b.bytes);
        total_files = total_files.saturating_add(b.files);
        categories.push(CleanCategoryItem {
            id: b.id,
            name: b.browser_name,
            description: if b.is_running {
                format!(
                    "{} está aberto — cookies/senhas intactos, arquivos em uso serão pulados.",
                    b.exe_name
                )
            } else {
                "Limpa somente cache web/GPU. Cookies, senhas e histórico permanecem intactos."
                    .into()
            },
            risk_level: CleanRiskLevel::Browser,
            bytes: b.bytes,
            item_count: b.files,
            requires_admin: false,
            browser_running: b.is_running,
            selected_by_default: true,
            paths: b
                .cache_dirs
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect(),
        });
    }

    let (rb_bytes, rb_items) = recycle_bin::query_recycle_bin();
    total_reclaimable_bytes = total_reclaimable_bytes.saturating_add(rb_bytes);
    total_files = total_files.saturating_add(rb_items);
    categories.push(CleanCategoryItem {
        id: "recycle_bin".into(),
        name: "Lixeira do Windows".into(),
        description: "Esvazia itens já enviados para a Lixeira.".into(),
        risk_level: CleanRiskLevel::Safe,
        bytes: rb_bytes,
        item_count: rb_items,
        requires_admin: false,
        browser_running: false,
        selected_by_default: false,
        paths: Vec::new(),
    });

    let registry_findings = scan_safe_registry();
    let total_registry_issues = registry_findings.len();
    if total_registry_issues > 0 {
        categories.push(CleanCategoryItem {
            id: "safe_registry".into(),
            name: "Registro Seguro (Entradas Órfãs)".into(),
            description: "Atalhos/App Paths/Run/MuiCache apontando para executáveis removidos (com backup .reg automático).".into(),
            risk_level: CleanRiskLevel::RegistrySafe,
            bytes: 0,
            item_count: total_registry_issues as u64,
            requires_admin: registry_findings.iter().any(|f| f.requires_admin),
            browser_running: false,
            selected_by_default: false,
            paths: Vec::new(),
        });
    }

    CleanPreview {
        categories,
        registry_findings,
        total_reclaimable_bytes,
        total_files,
        total_registry_issues,
    }
}

pub fn execute_cleaner(selected_category_ids: &[String], app_data_dir: &Path) -> CleanReport {
    let mut report = CleanReport {
        bytes_freed: 0,
        files_deleted: 0,
        files_skipped_locked: 0,
        registry_removed: 0,
        registry_skipped: 0,
        reg_backup_id: None,
        messages: Vec::new(),
    };

    let elevated = is_elevated();
    let disk_defs = build_disk_targets();
    for def in disk_defs {
        if !selected_category_ids.iter().any(|id| id == def.id) {
            continue;
        }
        if def.requires_admin && !elevated {
            report.messages.push(format!(
                "'{}' ignorado (requer privilégios de Administrador).",
                def.name
            ));
            continue;
        }
        for p in &def.paths {
            let st = clean_directory_safe(p, def.min_age);
            report.bytes_freed = report.bytes_freed.saturating_add(st.bytes_freed);
            report.files_deleted = report.files_deleted.saturating_add(st.files_deleted);
            report.files_skipped_locked = report
                .files_skipped_locked
                .saturating_add(st.files_skipped_locked);
        }
    }

    let browser_targets = scan_browser_caches();
    for bt in browser_targets {
        if selected_category_ids.iter().any(|id| id == &bt.id) {
            let (freed, del, skip) = clean_browser_target(&bt);
            report.bytes_freed = report.bytes_freed.saturating_add(freed);
            report.files_deleted = report.files_deleted.saturating_add(del);
            report.files_skipped_locked = report.files_skipped_locked.saturating_add(skip);
        }
    }

    if selected_category_ids.iter().any(|id| id == "recycle_bin") {
        let (rb_bytes, rb_items) = recycle_bin::query_recycle_bin();
        if rb_items > 0 {
            match recycle_bin::empty_recycle_bin() {
                Ok(()) => {
                    report.bytes_freed = report.bytes_freed.saturating_add(rb_bytes);
                    report.files_deleted = report.files_deleted.saturating_add(rb_items);
                }
                Err(e) => report.messages.push(e),
            }
        }
    }

    if selected_category_ids.iter().any(|id| id == "safe_registry") {
        let findings = scan_safe_registry();
        let eligible: Vec<_> = findings
            .into_iter()
            .filter(|f| !f.requires_admin || elevated)
            .collect();
        let reg_mgr = RegBackupManager::new(app_data_dir);
        let outcome = delete_findings_with_backup(&eligible, &reg_mgr);
        report.registry_removed = outcome.removed;
        report.registry_skipped = outcome.skipped;
        report.reg_backup_id = outcome.last_backup_id;
        report.messages.extend(outcome.errors);
    }

    report
}

/// Monthly unattended maintenance is intentionally restricted to the current
/// user's temporary directory and files older than seven days.
pub fn run_scheduled_user_temp_cleanup() -> CleanReport {
    let stats = clean_directory_safe(&std::env::temp_dir(), Duration::from_secs(7 * 24 * 60 * 60));
    CleanReport {
        bytes_freed: stats.bytes_freed,
        files_deleted: stats.files_deleted,
        files_skipped_locked: stats.files_skipped_locked,
        registry_removed: 0,
        registry_skipped: 0,
        reg_backup_id: None,
        messages: vec![
            "Manutenção mensal limitada a arquivos temporários do usuário com mais de sete dias."
                .into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::build_disk_targets_with_env;
    use std::path::PathBuf;

    #[test]
    fn missing_or_empty_localappdata_produces_no_relative_targets() {
        for local_app in [None, Some(""), Some("   "), Some("relative\\dir")] {
            let targets = build_disk_targets_with_env(
                local_app,
                PathBuf::from(r"C:\Users\Test\AppData\Local\Temp"),
                Some(r"C:\Windows"),
            );
            assert!(
                !targets.iter().any(|t| t.id == "gpu_shader_cache"),
                "gpu_shader_cache must be skipped when LOCALAPPDATA is {local_app:?}"
            );
            for target in &targets {
                for p in &target.paths {
                    assert!(
                        p.is_absolute(),
                        "target '{}' produced relative path {:?} for LOCALAPPDATA={local_app:?}",
                        target.id,
                        p
                    );
                    assert!(
                        !p.ends_with("CrashDumps"),
                        "CrashDumps must be skipped when LOCALAPPDATA is {local_app:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn valid_localappdata_includes_absolute_shader_and_crashdump_targets() {
        let targets = build_disk_targets_with_env(
            Some(r"C:\Users\Test\AppData\Local"),
            PathBuf::from(r"C:\Users\Test\AppData\Local\Temp"),
            Some(r"C:\Windows"),
        );
        let shader = targets
            .iter()
            .find(|t| t.id == "gpu_shader_cache")
            .expect("gpu_shader_cache should be present");
        assert!(!shader.paths.is_empty());
        assert!(shader.paths.iter().all(|p| p.is_absolute()));

        let win_temp = targets
            .iter()
            .find(|t| t.id == "windows_temp")
            .expect("windows_temp should be present");
        assert!(win_temp
            .paths
            .contains(&PathBuf::from(r"C:\Users\Test\AppData\Local\CrashDumps")));
    }
}
