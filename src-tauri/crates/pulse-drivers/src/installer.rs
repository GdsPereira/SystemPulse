use crate::catalog_http::{validate_official_url, CatalogHttpClient};
use crate::pnp_inventory::{enumerate_pnp_devices, normalize_hwid, PnpDeviceInfo};
use crate::providers::{DriverCandidate, InstallKind};
use crate::trust::{
    compute_sha256, verify_authenticode_winverifytrust, verify_sha256, TrustVerificationReport,
};
use crate::wua_search::{search_wua_driver_updates, DriverMatchKind, WuaSearchOutcome};
use chrono::Utc;
use pulse_common::process::run_command_with_timeout;
use pulse_common::{decode_windows_output, hidden_command, is_elevated};
use pulse_safety::driver_backup::DriverBackupManager;
use pulse_safety::restore_point::create_restore_point;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

const CAB_EXPAND_TIMEOUT: Duration = Duration::from_secs(120);
const PNPUTIL_INSTALL_TIMEOUT: Duration = Duration::from_secs(180);
const VERIFIED_INSTALLER_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInstallResult {
    pub restore_point_created: bool,
    pub restore_point_message: String,
    pub backups_exported: usize,
    pub installed_count: usize,
    pub reboot_required: bool,
    pub messages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateDownloadResult {
    pub candidate_id: String,
    pub file_path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub trust_report: TrustVerificationReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateInstallResult {
    pub candidate_id: String,
    pub installed: bool,
    pub reboot_required: bool,
    pub restore_point_created: bool,
    pub restore_point_message: String,
    pub backup_exported: bool,
    pub backup_id: Option<String>,
    pub trust_report: TrustVerificationReport,
    pub staging_cleaned: bool,
    pub exit_code: Option<i32>,
    pub messages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DriverTransactionRecord {
    tx_id: String,
    candidate_id: String,
    device_name: String,
    device_hwid: String,
    candidate_version: String,
    download_url: String,
    sha256: String,
    signer: Option<String>,
    backup_id: Option<String>,
    restore_point_created: bool,
    recorded_at: String,
}

struct StagingGuard {
    dir: PathBuf,
}

impl StagingGuard {
    fn new(dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&dir).map_err(|e| {
            format!(
                "Falha ao criar diretório de staging '{}': {e}",
                dir.display()
            )
        })?;
        Ok(Self { dir })
    }

    fn path(&self) -> &Path {
        &self.dir
    }

    fn cleanup_now(&self) -> bool {
        if self.dir.exists() {
            fs::remove_dir_all(&self.dir).is_ok()
        } else {
            true
        }
    }
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = self.cleanup_now();
    }
}

pub fn install_wua_drivers_safely(
    update_ids: &[String],
    local_devices: &[PnpDeviceInfo],
    matched_inf_names: &[String],
    app_data_dir: &Path,
) -> Result<DriverInstallResult, String> {
    if !is_elevated() {
        return Err(
            "Instalar drivers requer privilégios de Administrador. Clique em 'Elevar Admin'."
                .into(),
        );
    }
    if update_ids.is_empty() {
        return Err("Nenhum driver selecionado para instalação.".into());
    }

    if update_ids.iter().any(|id| !is_windows_update_id(id)) {
        return Err("A seleção contém um identificador de atualização inválido.".into());
    }
    let current_scan = search_wua_driver_updates(local_devices);
    let available = match current_scan {
        WuaSearchOutcome::Ok { updates } => updates,
        WuaSearchOutcome::Unavailable { reason } => {
            return Err(format!(
                "Não foi possível revalidar a oferta no Windows Update: {reason}"
            ));
        }
    };
    for id in update_ids {
        let update = available
            .iter()
            .find(|u| u.update_id.eq_ignore_ascii_case(id));
        match update {
            Some(u) if u.match_kind != DriverMatchKind::Unmatched => {}
            Some(_) => {
                return Err(format!(
                    "A oferta {id} não corresponde a um dispositivo local."
                ))
            }
            None => {
                return Err(format!(
                    "A oferta {id} não está mais disponível no Windows Update."
                ))
            }
        }
    }

    // 1. Create Windows Restore Point
    let rp = create_restore_point("SystemPulse — Antes de Atualizar Drivers");
    let mut messages = vec![rp.message.clone()];

    // 2. Export local OEM drivers before updating
    let drv_backup_mgr = DriverBackupManager::new(app_data_dir);
    let mut backups_exported = 0usize;
    for inf in matched_inf_names {
        if inf.to_ascii_lowercase().starts_with("oem") {
            if let Some(dev) = local_devices
                .iter()
                .find(|d| d.inf_name.eq_ignore_ascii_case(inf))
            {
                let hwid = dev.hardware_ids.first().cloned().unwrap_or_default();
                match drv_backup_mgr.export_driver(
                    &dev.name,
                    &hwid,
                    &dev.inf_name,
                    &dev.driver_version,
                    &dev.driver_date,
                ) {
                    Ok(m) => {
                        backups_exported += 1;
                        messages.push(format!(
                            "Backup exportado: {} ({})",
                            m.device_name, m.inf_name
                        ));
                    }
                    Err(e) => {
                        messages.push(format!("Aviso de backup ({}): {e}", dev.inf_name));
                    }
                }
            }
        }
    }

    // 3. Download & Install matching WUA Updates via COM
    let ids_joined = update_ids
        .iter()
        .map(|id| format!("'{}'", id.replace('\'', "")))
        .collect::<Vec<_>>()
        .join(",");

    let script = format!(
        r#"
$targetIds = @({ids_joined})
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$res = $searcher.Search("IsInstalled=0 and Type='Driver'")
$toInstall = New-Object -ComObject Microsoft.Update.UpdateColl
foreach ($u in $res.Updates) {{
  if ($targetIds -contains $u.Identity.UpdateID) {{
    if (-not $u.EulaAccepted) {{ $u.AcceptEula() }}
    [void]$toInstall.Add($u)
  }}
}}
if ($toInstall.Count -eq 0) {{
  Write-Output '{{"installed":0,"reboot":false,"msg":"Nenhuma atualização pendente encontrada."}}'
  exit 0
}}
$downloader = $session.CreateUpdateDownloader()
$downloader.Updates = $toInstall
$dlRes = $downloader.Download()
$dlCode = [int]$dlRes.ResultCode
if ($dlCode -ne 2 -and $dlCode -ne 3) {{
  $obj = [PSCustomObject]@{{
    installed = 0
    dlResultCode = $dlCode
    resultCode = $null
    reboot = $false
    msg = "Falha no download do Windows Update (DownloadResultCode=$dlCode, HResult=$($dlRes.HResult))."
  }}
  $obj | ConvertTo-Json -Compress
  exit 0
}}
$installer = $session.CreateUpdateInstaller()
$installer.Updates = $toInstall
$instRes = $installer.Install()
$instCode = [int]$instRes.ResultCode
$succeededCount = 0
try {{
  for ($i = 0; $i -lt $toInstall.Count; $i++) {{
    $uRes = $instRes.GetUpdateResult($i)
    $uCode = [int]$uRes.ResultCode
    if ($uCode -eq 2 -or $uCode -eq 3) {{
      $succeededCount++
    }}
  }}
}} catch {{
  if ($instCode -eq 2) {{
    $succeededCount = $toInstall.Count
  }}
}}
$obj = [PSCustomObject]@{{
  installed = $succeededCount
  dlResultCode = $dlCode
  resultCode = $instCode
  reboot = [bool]$instRes.RebootRequired
  msg = "Instalação concluída (DownloadResultCode=$dlCode, InstallResultCode=$instCode, Instalados=$succeededCount/$($toInstall.Count))."
}}
$obj | ConvertTo-Json -Compress
"#
    );

    let out = hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| format!("Falha ao executar instalador WUA: {e}"))?;

    if !out.status.success() {
        return Err(format!(
            "Erro no Windows Update Installer: {}",
            decode_windows_output(&out.stderr).trim()
        ));
    }

    let raw = decode_windows_output(&out.stdout).trim().to_string();
    let parsed = parse_wua_install_response(&raw)?;

    if let Some(m) = parsed.message {
        messages.push(m);
    }

    Ok(DriverInstallResult {
        restore_point_created: rp.created,
        restore_point_message: rp.message,
        backups_exported,
        installed_count: parsed.installed_count,
        reboot_required: parsed.reboot_required,
        messages,
    })
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedWuaInstall {
    installed_count: usize,
    reboot_required: bool,
    message: Option<String>,
}

fn wua_operation_result_label(code: i32) -> &'static str {
    match code {
        0 => "NotStarted",
        1 => "InProgress",
        2 => "Succeeded",
        3 => "SucceededWithErrors",
        4 => "Failed",
        5 => "Aborted",
        _ => "Unknown",
    }
}

fn parse_wua_install_response(raw: &str) -> Result<ParsedWuaInstall, String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawInst {
        installed: Option<usize>,
        dl_result_code: Option<i32>,
        result_code: Option<i32>,
        reboot: Option<bool>,
        msg: Option<String>,
    }

    let trimmed = raw.trim();
    let parsed: RawInst = serde_json::from_str(trimmed).map_err(|e| {
        format!("Falha ao interpretar resposta JSON do instalador WUA: {e} (saída: {trimmed})")
    })?;

    let installed_count = parsed.installed.unwrap_or(0);
    let reboot_required = parsed.reboot.unwrap_or(false);
    let detail = parsed.msg.clone().unwrap_or_default();

    if let Some(dl_code) = parsed.dl_result_code {
        if dl_code != 2 && dl_code != 3 {
            let label = wua_operation_result_label(dl_code);
            return Err(format!(
                "Download do Windows Update falhou (ResultCode={dl_code} {label}): {detail}"
            ));
        }
    }

    match parsed.result_code {
        None if parsed.dl_result_code.is_none() => Ok(ParsedWuaInstall {
            installed_count,
            reboot_required,
            message: parsed.msg,
        }),
        None => Err(format!(
            "Instalador WUA não retornou ResultCode após o download: {detail}"
        )),
        Some(2) => Ok(ParsedWuaInstall {
            installed_count,
            reboot_required,
            message: parsed.msg,
        }),
        Some(3) => {
            if installed_count > 0 {
                let msg = if detail.is_empty() {
                    format!(
                        "Instalação concluída com erros parciais (ResultCode=3 SucceededWithErrors, instalados={installed_count})."
                    )
                } else {
                    detail
                };
                Ok(ParsedWuaInstall {
                    installed_count,
                    reboot_required,
                    message: Some(msg),
                })
            } else {
                Err(format!(
                    "Instalação do Windows Update concluiu com erros e nenhum driver foi instalado (ResultCode=3 SucceededWithErrors): {detail}"
                ))
            }
        }
        Some(code) => {
            let label = wua_operation_result_label(code);
            Err(format!(
                "Instalação do Windows Update falhou (ResultCode={code} {label}, instalados={installed_count}): {detail}"
            ))
        }
    }
}

fn is_windows_update_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && [8, 13, 18, 23].iter().all(|&i| bytes[i] == b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| [8, 13, 18, 23].contains(&i) || b.is_ascii_hexdigit())
}

fn safe_package_filename(candidate: &DriverCandidate) -> String {
    let from_url = reqwest::Url::parse(&candidate.download_url)
        .ok()
        .and_then(|u| {
            u.path_segments()
                .and_then(|mut segs| segs.next_back().map(str::to_string))
        })
        .unwrap_or_default();

    let sanitized: String = from_url
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(96)
        .collect();

    let trimmed = sanitized.trim_matches('.');
    if !trimmed.is_empty() && trimmed.contains('.') {
        trimmed.to_string()
    } else {
        match candidate.install_kind {
            InstallKind::InfCab => format!("{}.cab", candidate.id),
            _ => format!("{}.exe", candidate.id),
        }
    }
}

/// Validates a relative archive entry path against path traversal (`..`), absolute/rooted
/// paths, drive prefixes, UNC paths, and NUL bytes, ensuring the resolved path stays strictly
/// inside `staging_root`.
pub fn validate_safe_archive_entry(
    staging_root: &Path,
    entry_rel_path: &str,
) -> Result<PathBuf, String> {
    let trimmed = entry_rel_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Entrada de arquivo vazia ou contendo caractere NUL.".to_string());
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return Err(format!(
            "Path traversal bloqueado (caminho absoluto/UNC): '{trimmed}'"
        ));
    }

    let normalized = trimmed.replace('\\', "/");
    let mut resolved = staging_root.to_path_buf();
    let mut pushed_normal = false;

    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return Err(format!(
                "Path traversal bloqueado em entrada de arquivo: '{trimmed}'"
            ));
        }
        resolved.push(part);
        pushed_normal = true;
    }

    if !pushed_normal {
        return Err(format!("Entrada de arquivo inválida: '{trimmed}'"));
    }

    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Prefix(_) | Component::RootDir | Component::ParentDir => {
                return Err(format!(
                    "Path traversal bloqueado (componente inválido) em '{trimmed}'"
                ));
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }

    if !resolved.starts_with(staging_root) {
        return Err(format!(
            "Path traversal bloqueado: '{trimmed}' escapa do diretório de staging."
        ));
    }

    Ok(resolved)
}

/// Recursively verifies that every extracted entry under `extracted_dir` is a normal file/dir
/// (no symlinks/reparse points) whose canonical path stays strictly inside `extracted_dir`.
fn validate_extracted_tree(extracted_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let canonical_root = fs::canonicalize(extracted_dir)
        .map_err(|e| format!("Falha ao canonicalizar diretório extraído: {e}"))?;
    let mut inf_files = Vec::new();
    let mut stack = vec![extracted_dir.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir)
            .map_err(|e| format!("Falha ao inspecionar diretório extraído: {e}"))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("Erro ao ler entrada extraída: {e}"))?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| format!("Falha ao ler metadados de '{}': {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "Link simbólico bloqueado durante extração de driver: '{}'",
                    path.display()
                ));
            }
            let canonical = fs::canonicalize(&path)
                .map_err(|e| format!("Falha ao resolver caminho de '{}': {e}", path.display()))?;
            if !canonical.starts_with(&canonical_root) {
                return Err(format!(
                    "Path traversal detectado após extração: '{}' escapa de '{}'",
                    canonical.display(),
                    canonical_root.display()
                ));
            }
            if meta.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("inf"))
                .unwrap_or(false)
            {
                inf_files.push(path);
            }
        }
    }

    Ok(inf_files)
}

/// Maps an installer or `pnputil` exit code to `Ok(reboot_required)` or `Err(reason)`.
/// Exit code `0` => `Ok(false)`, exit code `3010` => `Ok(true)`, anything else => `Err`.
pub fn map_installer_exit_code(
    status_code: Option<i32>,
    timed_out: bool,
    detail: &str,
) -> Result<bool, String> {
    if timed_out {
        return Err(
            "Tempo limite excedido durante a execução do instalador de driver.".to_string(),
        );
    }
    match status_code {
        Some(0) => Ok(false),
        Some(3010) => Ok(true),
        Some(code) => Err(format!(
            "Instalador de driver falhou com código de saída {code}: {}",
            detail.trim()
        )),
        None => Err(format!(
            "Instalador de driver encerrou sem código de saída: {}",
            detail.trim()
        )),
    }
}

/// Runs mandatory SHA-256 (when `expected_sha256` is present) and `WinVerifyTrust` Authenticode
/// verification on a staged package. Fails closed on any mismatch or untrusted/unsigned binary.
pub fn verify_staged_package_before_install(
    staged_path: &Path,
    expected_sha256: Option<&str>,
) -> Result<(String, TrustVerificationReport), String> {
    let sha256 = if let Some(expected) = expected_sha256 {
        verify_sha256(staged_path, expected)?
    } else {
        compute_sha256(staged_path)?
    };

    let trust_report = verify_authenticode_winverifytrust(staged_path);
    if !trust_report.is_trusted() {
        return Err(format!(
            "Verificação de confiança WinVerifyTrust bloqueou '{}': {} (código 0x{:08X}).",
            staged_path.display(),
            trust_report.detail,
            trust_report.win_status_code as u32
        ));
    }

    Ok((sha256, trust_report))
}

/// Executes verification followed by an injectable installer callback, guaranteeing that the
/// installer (`pnputil` or vendor executable) is NEVER invoked if trust/hash verification fails
/// and that the staging directory is cleaned up.
fn verify_and_run_staged_install<F>(
    staged_path: &Path,
    expected_sha256: Option<&str>,
    staging_guard: &StagingGuard,
    run_installer: F,
) -> Result<(String, TrustVerificationReport, bool), String>
where
    F: FnOnce(&Path, &str, &TrustVerificationReport) -> Result<bool, String>,
{
    let (sha256, trust_report) =
        match verify_staged_package_before_install(staged_path, expected_sha256) {
            Ok(v) => v,
            Err(e) => {
                let _ = staging_guard.cleanup_now();
                return Err(e);
            }
        };

    let reboot_required = run_installer(staged_path, &sha256, &trust_report)?;
    Ok((sha256, trust_report, reboot_required))
}

fn extract_cab_safely(cab_path: &Path, extracted_dir: &Path) -> Result<Vec<PathBuf>, String> {
    fs::create_dir_all(extracted_dir)
        .map_err(|e| format!("Falha ao criar diretório de extração CAB: {e}"))?;

    // 1. Inspect CAB entries before extraction and reject any path-traversal member names.
    let list_out = run_command_with_timeout(
        "expand.exe",
        &["-D", &cab_path.to_string_lossy()],
        CAB_EXPAND_TIMEOUT,
    )?;
    if list_out.timed_out || !list_out.success {
        return Err(format!(
            "Falha ao listar conteúdo do pacote .cab: {}",
            list_out.stderr.trim()
        ));
    }
    for line in list_out.stdout.lines() {
        let trimmed = line.trim();
        // `expand -D` lists entries like `filename.inf` or `sub\file.sys`; reject traversal tokens.
        if trimmed.contains("..") || trimmed.starts_with("\\\\") {
            validate_safe_archive_entry(extracted_dir, trimmed)?;
        }
    }

    // 2. Extract CAB contents into isolated staging directory.
    let expand_out = run_command_with_timeout(
        "expand.exe",
        &[
            &cab_path.to_string_lossy(),
            "-F:*",
            &extracted_dir.to_string_lossy(),
        ],
        CAB_EXPAND_TIMEOUT,
    )?;
    if expand_out.timed_out || !expand_out.success {
        return Err(format!(
            "Falha ao extrair pacote .cab com expand.exe: {} {}",
            expand_out.stdout.trim(),
            expand_out.stderr.trim()
        ));
    }

    // 3. Post-extraction recursive canonicalization & symlink check.
    let infs = validate_extracted_tree(extracted_dir)?;
    if infs.is_empty() {
        return Err("Nenhum arquivo .inf encontrado dentro do pacote .cab extraído.".to_string());
    }
    Ok(infs)
}

/// Downloads a driver candidate from an allowlisted official HTTPS URL into `dest_dir`,
/// enforcing SHA-256 (when available) and native `WinVerifyTrust` Authenticode verification.
/// Untrusted or corrupted files are immediately deleted.
pub async fn download_driver_candidate(
    candidate: &DriverCandidate,
    dest_dir: &Path,
) -> Result<CandidateDownloadResult, String> {
    if candidate.install_kind == InstallKind::OfficialPortal {
        return Err(
            "Este item aponta para um portal oficial do fabricante; abra no navegador em vez de baixar diretamente."
                .to_string(),
        );
    }

    validate_official_url(&candidate.download_url)?;
    fs::create_dir_all(dest_dir).map_err(|e| {
        format!(
            "Falha ao criar diretório de download '{}': {e}",
            dest_dir.display()
        )
    })?;

    let filename = safe_package_filename(candidate);
    let dest_path = dest_dir.join(filename);
    let client = CatalogHttpClient::default_download()?;
    let size_bytes = client
        .download_to_file(&candidate.download_url, &dest_path, None)
        .await?;

    let (sha256, trust_report) = match verify_staged_package_before_install(
        &dest_path,
        candidate.expected_sha256.as_deref(),
    ) {
        Ok(res) => res,
        Err(e) => {
            let _ = fs::remove_file(&dest_path);
            return Err(e);
        }
    };

    Ok(CandidateDownloadResult {
        candidate_id: candidate.id.clone(),
        file_path: dest_path.to_string_lossy().to_string(),
        size_bytes,
        sha256,
        trust_report,
    })
}

/// Safely installs a verified driver candidate using a transactional staging pipeline:
/// 1. Official allowlist HTTPS validation & isolated staging directory (`staging/drivers/<tx_id>/`).
/// 2. Mandatory SHA-256 + `WinVerifyTrust` verification (aborts & cleans staging before any install).
/// 3. Safe `.cab` extraction with anti-path-traversal validation (for `InfCab`).
/// 4. Mandatory pre-install safety net (OEM `.inf` backup + Restore Point + rollback transaction record).
/// 5. Execution via `pnputil /add-driver <inf> /install` or verified installer with timeout,
///    mapping exit code `0` -> success and `3010` -> `reboot_required: true`.
pub async fn install_driver_candidate(
    candidate: &DriverCandidate,
    app_dir: &Path,
    staging_root: &Path,
) -> Result<CandidateInstallResult, String> {
    let devices = enumerate_pnp_devices();
    install_driver_candidate_with_devices(candidate, &devices, app_dir, staging_root).await
}

pub async fn install_driver_candidate_with_devices(
    candidate: &DriverCandidate,
    local_devices: &[PnpDeviceInfo],
    app_dir: &Path,
    staging_root: &Path,
) -> Result<CandidateInstallResult, String> {
    if candidate.install_kind == InstallKind::OfficialPortal {
        return Err(
            "Candidato do tipo portal oficial não pode ser instalado automaticamente.".to_string(),
        );
    }
    if !is_elevated() {
        return Err(
            "Instalar drivers requer privilégios de Administrador. Clique em 'Elevar Admin'."
                .to_string(),
        );
    }

    validate_official_url(&candidate.download_url)?;

    let tx_id = format!(
        "tx_{}_{}",
        Utc::now().format("%Y%m%d_%H%M%S_%3f"),
        std::process::id()
    );
    let staging_dir = staging_root.join("drivers").join(&tx_id);
    let staging_guard = StagingGuard::new(staging_dir)?;

    let pkg_path = staging_guard.path().join(safe_package_filename(candidate));
    let client = CatalogHttpClient::default_download()?;
    client
        .download_to_file(&candidate.download_url, &pkg_path, None)
        .await?;

    // Mandatory SHA-256 + WinVerifyTrust check BEFORE touching system state or calling pnputil.
    let mut messages = Vec::new();
    let mut backup_exported = false;
    let mut backup_id: Option<String> = None;
    let mut restore_point_created = false;
    let mut restore_point_message = String::new();
    let mut exit_code: Option<i32> = None;

    let (_sha256, trust_report, reboot_required) = verify_and_run_staged_install(
        &pkg_path,
        candidate.expected_sha256.as_deref(),
        &staging_guard,
        |verified_pkg, sha256, trust_report| {
            messages.push(format!(
                "Pacote verificado via WinVerifyTrust (assinante: {}, SHA-256: {}…).",
                trust_report.signer.as_deref().unwrap_or("Verificado"),
                &sha256[..12]
            ));

            // Extract .cab safely if InfCab
            let inf_to_install = if candidate.install_kind == InstallKind::InfCab {
                let extracted_dir = staging_guard.path().join("extracted");
                let infs = extract_cab_safely(verified_pkg, &extracted_dir)?;
                messages.push(format!(
                    "Pacote .cab extraído com validação anti-traversal ({} arquivo(s) .inf).",
                    infs.len()
                ));
                Some(infs[0].clone())
            } else {
                None
            };

            // Mandatory pre-install safety net: export current OEM .inf + create Restore Point + record rollback metadata
            let target_hwid_norm = normalize_hwid(&candidate.device_hwid);
            if let Some(dev) = local_devices.iter().find(|d| {
                d.is_oem_inf
                    && d.hardware_ids
                        .iter()
                        .any(|h| normalize_hwid(h) == target_hwid_norm)
            }) {
                let mgr = DriverBackupManager::new(app_dir);
                match mgr.export_driver(
                    &dev.name,
                    &candidate.device_hwid,
                    &dev.inf_name,
                    &dev.driver_version,
                    &dev.driver_date,
                ) {
                    Ok(manifest) => {
                        backup_exported = true;
                        backup_id = Some(manifest.id.clone());
                        messages.push(format!(
                            "Backup OEM exportado antes da instalação: {} ({})",
                            manifest.device_name, manifest.inf_name
                        ));
                    }
                    Err(e) => {
                        messages.push(format!(
                            "Aviso ao exportar backup OEM ({}): {e}",
                            dev.inf_name
                        ));
                    }
                }
            }

            let rp =
                create_restore_point(&format!("SystemPulse — Driver {}", candidate.device_name));
            restore_point_created = rp.created;
            restore_point_message = rp.message.clone();
            messages.push(rp.message.clone());

            // Persist transaction rollback metadata
            let tx_dir = app_dir.join("logs").join("driver_transactions");
            if fs::create_dir_all(&tx_dir).is_ok() {
                let record = DriverTransactionRecord {
                    tx_id: tx_id.clone(),
                    candidate_id: candidate.id.clone(),
                    device_name: candidate.device_name.clone(),
                    device_hwid: candidate.device_hwid.clone(),
                    candidate_version: candidate.candidate_version.clone(),
                    download_url: candidate.download_url.clone(),
                    sha256: sha256.to_string(),
                    signer: trust_report.signer.clone(),
                    backup_id: backup_id.clone(),
                    restore_point_created: rp.created,
                    recorded_at: Utc::now().to_rfc3339(),
                };
                if let Ok(json) = serde_json::to_string_pretty(&record) {
                    let _ = fs::write(tx_dir.join(format!("{tx_id}.json")), json);
                }
            }

            // Execute pnputil or verified vendor installer with strict timeout
            let cmd_out = match (&candidate.install_kind, inf_to_install) {
                (InstallKind::InfCab, Some(inf_path)) => run_command_with_timeout(
                    "pnputil.exe",
                    &["/add-driver", &inf_path.to_string_lossy(), "/install"],
                    PNPUTIL_INSTALL_TIMEOUT,
                )?,
                (InstallKind::VerifiedInstaller, _) => run_command_with_timeout(
                    &verified_pkg.to_string_lossy(),
                    &[],
                    VERIFIED_INSTALLER_TIMEOUT,
                )?,
                _ => {
                    return Err(
                        "Configuração de instalação inválida para este candidato.".to_string()
                    );
                }
            };

            exit_code = cmd_out.status_code;
            let detail = format!("{} {}", cmd_out.stdout.trim(), cmd_out.stderr.trim());
            let reboot_required =
                map_installer_exit_code(cmd_out.status_code, cmd_out.timed_out, &detail)?;
            if reboot_required {
                messages.push(
                    "Driver instalado com sucesso (código 3010 — reinicialização recomendada)."
                        .to_string(),
                );
            } else {
                messages.push("Driver instalado com sucesso (código 0).".to_string());
            }

            Ok(reboot_required)
        },
    )?;

    let staging_cleaned = staging_guard.cleanup_now();

    Ok(CandidateInstallResult {
        candidate_id: candidate.id.clone(),
        installed: true,
        reboot_required,
        restore_point_created,
        restore_point_message,
        backup_exported,
        backup_id,
        trust_report,
        staging_cleaned,
        exit_code,
        messages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_wua_install_succeeded_code_2() {
        let raw = r#"{"installed":2,"dlResultCode":2,"resultCode":2,"reboot":true,"msg":"OK"}"#;
        let res = parse_wua_install_response(raw).expect("code 2 should succeed");
        assert_eq!(res.installed_count, 2);
        assert!(res.reboot_required);
        assert_eq!(res.message.as_deref(), Some("OK"));
    }

    #[test]
    fn parse_wua_install_succeeded_with_errors_partial_and_zero() {
        let partial = r#"{"installed":1,"dlResultCode":2,"resultCode":3,"reboot":false,"msg":"1/2 instalados"}"#;
        let res = parse_wua_install_response(partial)
            .expect("partial install with code 3 should report actual count");
        assert_eq!(res.installed_count, 1);

        let none_installed = r#"{"installed":0,"dlResultCode":2,"resultCode":3,"reboot":false,"msg":"0/2 instalados"}"#;
        let err = parse_wua_install_response(none_installed)
            .expect_err("0 installed on code 3 must fail");
        assert!(err.contains("ResultCode=3"));
    }

    #[test]
    fn parse_wua_install_download_failed_or_aborted() {
        let dl_failed = r#"{"installed":0,"dlResultCode":4,"resultCode":null,"reboot":false,"msg":"Download failed"}"#;
        let err = parse_wua_install_response(dl_failed).expect_err("dlResultCode 4 must fail");
        assert!(err.contains("ResultCode=4"));
        assert!(err.contains("Failed"));

        let dl_aborted = r#"{"installed":0,"dlResultCode":5,"resultCode":null,"reboot":false,"msg":"Download aborted"}"#;
        let err = parse_wua_install_response(dl_aborted).expect_err("dlResultCode 5 must fail");
        assert!(err.contains("ResultCode=5"));
        assert!(err.contains("Aborted"));
    }

    #[test]
    fn parse_wua_install_failed_or_aborted() {
        let failed = r#"{"installed":0,"dlResultCode":2,"resultCode":4,"reboot":false,"msg":"Install failed"}"#;
        let err = parse_wua_install_response(failed).expect_err("resultCode 4 must fail");
        assert!(err.contains("ResultCode=4"));
        assert!(err.contains("Failed"));

        let aborted = r#"{"installed":0,"dlResultCode":2,"resultCode":5,"reboot":false,"msg":"Install aborted"}"#;
        let err = parse_wua_install_response(aborted).expect_err("resultCode 5 must fail");
        assert!(err.contains("ResultCode=5"));
        assert!(err.contains("Aborted"));
    }

    #[test]
    fn parse_wua_install_no_pending_updates() {
        let raw =
            r#"{"installed":0,"reboot":false,"msg":"Nenhuma atualização pendente encontrada."}"#;
        let res = parse_wua_install_response(raw).expect("0 pending updates should succeed");
        assert_eq!(res.installed_count, 0);
        assert!(!res.reboot_required);
    }

    #[test]
    fn parse_wua_install_malformed_json_returns_err() {
        let err = parse_wua_install_response("not valid json {")
            .expect_err("malformed JSON must return Err");
        assert!(err.contains("JSON"));
    }

    #[test]
    fn rejects_cab_path_traversal_entries_and_accepts_safe_relative_paths() {
        let root = std::env::temp_dir().join("sp_staging_traversal_test");
        assert!(validate_safe_archive_entry(&root, "driver.inf").is_ok());
        assert!(validate_safe_archive_entry(&root, r"x64\netwtw6e.inf").is_ok());
        assert!(validate_safe_archive_entry(&root, "x64/audio/hd.sys").is_ok());

        for bad in [
            "../evil.inf",
            r"..\evil.inf",
            r"sub\..\..\escape.inf",
            r"C:\Windows\System32\evil.dll",
            r"\\attacker\share\evil.inf",
            "/etc/passwd",
            "",
            "bad\0name.inf",
        ] {
            assert!(
                validate_safe_archive_entry(&root, bad).is_err(),
                "expected path traversal entry to be rejected: {bad}"
            );
        }
    }

    #[test]
    fn aborts_and_cleans_staging_before_pnputil_when_trust_fails() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let staging_dir =
            std::env::temp_dir().join(format!("sp_staging_trust_abort_{}", std::process::id()));
        let guard = StagingGuard::new(staging_dir.clone()).unwrap();
        let fake_cab = guard.path().join("untrusted.cab");
        fs::write(&fake_cab, b"unsigned fake cab bytes").unwrap();

        let pnputil_called = AtomicBool::new(false);
        let res = verify_and_run_staged_install(&fake_cab, None, &guard, |_path, _sha, _rep| {
            pnputil_called.store(true, Ordering::SeqCst);
            Ok(false)
        });

        assert!(res.is_err(), "unsigned staged file must abort installation");
        assert!(
            !pnputil_called.load(Ordering::SeqCst),
            "pnputil MUST NEVER be invoked when WinVerifyTrust fails"
        );
        assert!(
            !staging_dir.exists(),
            "staging directory must be cleaned up on trust failure"
        );
    }

    #[test]
    fn maps_installer_exit_codes_0_and_3010_correctly() {
        assert!(!map_installer_exit_code(Some(0), false, "").unwrap());
        assert!(map_installer_exit_code(Some(3010), false, "").unwrap());
        assert!(map_installer_exit_code(Some(1603), false, "fatal").is_err());
        assert!(map_installer_exit_code(Some(5), false, "access denied").is_err());
        assert!(map_installer_exit_code(Some(0), true, "").is_err());
        assert!(map_installer_exit_code(None, false, "").is_err());
    }
}
