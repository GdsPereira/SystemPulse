use pulse_common::to_wide_null;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::fs::File;
use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Security::Cryptography::Catalog::{
    CryptCATAdminAcquireContext2, CryptCATAdminCalcHashFromFileHandle2,
    CryptCATAdminEnumCatalogFromHash, CryptCATAdminReleaseCatalogContext,
    CryptCATAdminReleaseContext, CryptCATCatalogInfoFromContext, CATALOG_INFO,
};
use windows::Win32::Security::Cryptography::{
    CertCloseStore, CertEnumCertificatesInStore, CertFreeCertificateContext, CertGetNameStringW,
    CryptMsgClose, CryptQueryObject, CERT_NAME_SIMPLE_DISPLAY_TYPE,
    CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED, CERT_QUERY_FORMAT_FLAG_BINARY,
    CERT_QUERY_OBJECT_FILE, HCERTSTORE,
};
use windows::Win32::Security::WinTrust::{
    WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_CATALOG_INFO, WINTRUST_DATA,
    WINTRUST_DATA_0, WINTRUST_DATA_UICONTEXT, WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL,
    WTD_CHOICE_CATALOG, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
    WTD_STATEACTION_VERIFY, WTD_UI_NONE,
};

const TRUST_E_NOSIGNATURE_CODE: i32 = 0x800B_0100u32 as i32;
const TRUST_E_SUBJECT_FORM_UNKNOWN_CODE: i32 = 0x800B_0003u32 as i32;
const TRUST_E_EXPLICIT_DISTRUST_CODE: i32 = 0x800B_0111u32 as i32;
const TRUST_E_SUBJECT_NOT_TRUSTED_CODE: i32 = 0x800B_0004u32 as i32;
const TRUST_E_BAD_DIGEST_CODE: i32 = 0x8009_6010u32 as i32;
const CERT_E_UNTRUSTEDROOT_CODE: i32 = 0x800B_0109u32 as i32;
const CERT_E_EXPIRED_CODE: i32 = 0x800B_0101u32 as i32;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrustStatus {
    Verified,
    Untrusted,
    Unsigned,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrustVerificationReport {
    pub status: TrustStatus,
    pub signer: Option<String>,
    pub win_status_code: i32,
    pub detail: String,
}

impl TrustVerificationReport {
    pub fn is_trusted(&self) -> bool {
        self.status == TrustStatus::Verified
    }
}

/// Computes the lowercase hex-encoded SHA-256 digest of a file.
pub fn compute_sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path)
        .map_err(|e| format!("Falha ao abrir '{}' para cálculo SHA-256: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Falha ao ler '{}' para cálculo SHA-256: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

/// Computes the file's SHA-256 hash and verifies it matches `expected_hex` (case-insensitive).
/// Returns the computed lowercase hex digest on match, or an error on mismatch/invalid input.
pub fn verify_sha256(path: &Path, expected_hex: &str) -> Result<String, String> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "Hash SHA-256 esperado inválido ('{expected_hex}'): deve conter 64 dígitos hexadecimais."
        ));
    }

    let actual = compute_sha256(path)?;
    if actual != expected {
        return Err(format!(
            "Falha na verificação SHA-256 de '{}': esperado {expected}, obtido {actual}.",
            path.display()
        ));
    }
    Ok(actual)
}

/// Verifies Authenticode signature of a binary, `.cab`, `.cat`, or catalog-signed system file
/// via native Win32 `WinVerifyTrust` (`WINTRUST_ACTION_GENERIC_VERIFY_V2`).
///
/// Supports both embedded Authenticode signatures and Windows Security Catalog (`.cat`) signatures
/// (such as `kernel32.dll` and WHQL catalog-signed drivers). Any unsigned or invalid signature
/// is rejected.
pub fn verify_authenticode_winverifytrust(path: &Path) -> TrustVerificationReport {
    if !path.is_file() {
        return TrustVerificationReport {
            status: TrustStatus::Error,
            signer: None,
            win_status_code: -1,
            detail: format!("Arquivo não encontrado para verificação de assinatura: {}", path.display()),
        };
    }

    let path_str = path.to_string_lossy();
    let embedded_status = verify_embedded_signature(&path_str);
    if embedded_status == 0 {
        let signer = extract_embedded_signer_name(&path_str);
        return TrustVerificationReport {
            status: TrustStatus::Verified,
            signer,
            win_status_code: 0,
            detail: "Assinatura Authenticode embutida verificada com sucesso via WinVerifyTrust."
                .to_string(),
        };
    }

    // If no embedded signature exists, check Windows Security Catalog (.cat) database
    // (required for catalog-signed Windows binaries like kernel32.dll and WHQL drivers).
    if embedded_status == TRUST_E_NOSIGNATURE_CODE {
        if let Some((cat_status, cat_path)) = verify_catalog_signature(path) {
            if cat_status == 0 {
                let signer = extract_embedded_signer_name(&cat_path);
                return TrustVerificationReport {
                    status: TrustStatus::Verified,
                    signer,
                    win_status_code: 0,
                    detail: format!(
                        "Assinatura verificada via Catálogo de Segurança do Windows ({cat_path})."
                    ),
                };
            }
            return report_from_status_code(cat_status);
        }
    }

    report_from_status_code(embedded_status)
}

fn report_from_status_code(code: i32) -> TrustVerificationReport {
    match code {
        0 => TrustVerificationReport {
            status: TrustStatus::Verified,
            signer: None,
            win_status_code: 0,
            detail: "Assinatura verificada com sucesso.".to_string(),
        },
        TRUST_E_NOSIGNATURE_CODE | TRUST_E_SUBJECT_FORM_UNKNOWN_CODE => TrustVerificationReport {
            status: TrustStatus::Unsigned,
            signer: None,
            win_status_code: code,
            detail: "Arquivo não possui assinatura digital Authenticode ou catálogo confiável."
                .to_string(),
        },
        TRUST_E_BAD_DIGEST_CODE => TrustVerificationReport {
            status: TrustStatus::Untrusted,
            signer: None,
            win_status_code: code,
            detail: "Assinatura digital corrompida ou arquivo adulterado (TRUST_E_BAD_DIGEST)."
                .to_string(),
        },
        TRUST_E_EXPLICIT_DISTRUST_CODE => TrustVerificationReport {
            status: TrustStatus::Untrusted,
            signer: None,
            win_status_code: code,
            detail: "Certificado explicitamente revogado/desconfiado pelo Windows."
                .to_string(),
        },
        TRUST_E_SUBJECT_NOT_TRUSTED_CODE | CERT_E_UNTRUSTEDROOT_CODE => TrustVerificationReport {
            status: TrustStatus::Untrusted,
            signer: None,
            win_status_code: code,
            detail: "Cadeia de certificado não confiável pela raiz do Windows.".to_string(),
        },
        CERT_E_EXPIRED_CODE => TrustVerificationReport {
            status: TrustStatus::Untrusted,
            signer: None,
            win_status_code: code,
            detail: "Certificado de assinatura digital expirado.".to_string(),
        },
        other => TrustVerificationReport {
            status: TrustStatus::Untrusted,
            signer: None,
            win_status_code: other,
            detail: format!(
                "WinVerifyTrust rejeitou o arquivo com código 0x{:08X}.",
                other as u32
            ),
        },
    }
}

fn verify_embedded_signature(file_path: &str) -> i32 {
    let wpath = to_wide_null(file_path);
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wpath.as_ptr()),
        hFile: HANDLE::default(),
        pgKnownSubject: std::ptr::null_mut(),
    };

    let mut trust_data = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        pPolicyCallbackData: std::ptr::null_mut(),
        pSIPClientData: std::ptr::null_mut(),
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &mut file_info,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        hWVTStateData: HANDLE::default(),
        pwszURLReference: PWSTR::null(),
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        dwUIContext: WINTRUST_DATA_UICONTEXT(0),
        pSignatureSettings: std::ptr::null_mut(),
    };

    let mut action_guid = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let status = unsafe {
        WinVerifyTrust(
            HWND::default(),
            &mut action_guid,
            &mut trust_data as *mut WINTRUST_DATA as *mut c_void,
        )
    };

    // Always close WVT state data to avoid handle leaks.
    trust_data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe {
        let _ = WinVerifyTrust(
            HWND::default(),
            &mut action_guid,
            &mut trust_data as *mut WINTRUST_DATA as *mut c_void,
        );
    }

    status
}

fn verify_catalog_signature(path: &Path) -> Option<(i32, String)> {
    let file = File::open(path).ok()?;
    let file_handle = HANDLE(file.as_raw_handle());
    let hash_alg = to_wide_null("SHA256");

    unsafe {
        let mut cat_admin: isize = 0;
        if CryptCATAdminAcquireContext2(
            &mut cat_admin,
            None,
            PCWSTR(hash_alg.as_ptr()),
            None,
            0,
        )
        .is_err()
        {
            return None;
        }

        let result = (|| -> Option<(i32, String)> {
            let mut hash_len = 0u32;
            let _ = CryptCATAdminCalcHashFromFileHandle2(
                cat_admin,
                file_handle,
                &mut hash_len,
                None,
                0,
            );
            if hash_len == 0 {
                return None;
            }

            let mut hash = vec![0u8; hash_len as usize];
            if CryptCATAdminCalcHashFromFileHandle2(
                cat_admin,
                file_handle,
                &mut hash_len,
                Some(hash.as_mut_ptr()),
                0,
            )
            .is_err()
            {
                return None;
            }
            hash.truncate(hash_len as usize);

            let cat_info_handle = CryptCATAdminEnumCatalogFromHash(
                cat_admin,
                &hash,
                0,
                None,
            );
            if cat_info_handle == 0 {
                return None;
            }

            let mut cat_info = CATALOG_INFO {
                cbStruct: std::mem::size_of::<CATALOG_INFO>() as u32,
                wszCatalogFile: [0u16; 260],
            };
            let got_info = CryptCATCatalogInfoFromContext(cat_info_handle, &mut cat_info, 0).is_ok();
            let _ = CryptCATAdminReleaseCatalogContext(cat_admin, cat_info_handle, 0);
            if !got_info {
                return None;
            }

            let end = cat_info
                .wszCatalogFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(cat_info.wszCatalogFile.len());
            let cat_path_str = String::from_utf16_lossy(&cat_info.wszCatalogFile[..end]);
            let w_cat_path = to_wide_null(&cat_path_str);
            let w_member_path = to_wide_null(&path.to_string_lossy());
            let mut member_tag = String::with_capacity(hash.len() * 2);
            for b in &hash {
                use std::fmt::Write as _;
                let _ = write!(&mut member_tag, "{b:02X}");
            }
            let w_member_tag = to_wide_null(&member_tag);

            let mut wci = WINTRUST_CATALOG_INFO {
                cbStruct: std::mem::size_of::<WINTRUST_CATALOG_INFO>() as u32,
                dwCatalogVersion: 0,
                pcwszCatalogFilePath: PCWSTR(w_cat_path.as_ptr()),
                pcwszMemberTag: PCWSTR(w_member_tag.as_ptr()),
                pcwszMemberFilePath: PCWSTR(w_member_path.as_ptr()),
                hMemberFile: file_handle,
                pbCalculatedFileHash: hash.as_mut_ptr(),
                cbCalculatedFileHash: hash.len() as u32,
                pcCatalogContext: std::ptr::null_mut(),
                hCatAdmin: cat_admin,
            };

            let mut trust_data = WINTRUST_DATA {
                cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
                pPolicyCallbackData: std::ptr::null_mut(),
                pSIPClientData: std::ptr::null_mut(),
                dwUIChoice: WTD_UI_NONE,
                fdwRevocationChecks: WTD_REVOKE_NONE,
                dwUnionChoice: WTD_CHOICE_CATALOG,
                Anonymous: WINTRUST_DATA_0 {
                    pCatalog: &mut wci,
                },
                dwStateAction: WTD_STATEACTION_VERIFY,
                hWVTStateData: HANDLE::default(),
                pwszURLReference: PWSTR::null(),
                dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
                dwUIContext: WINTRUST_DATA_UICONTEXT(0),
                pSignatureSettings: std::ptr::null_mut(),
            };

            let mut action_guid = WINTRUST_ACTION_GENERIC_VERIFY_V2;
            let status = WinVerifyTrust(
                HWND::default(),
                &mut action_guid,
                &mut trust_data as *mut WINTRUST_DATA as *mut c_void,
            );

            trust_data.dwStateAction = WTD_STATEACTION_CLOSE;
            let _ = WinVerifyTrust(
                HWND::default(),
                &mut action_guid,
                &mut trust_data as *mut WINTRUST_DATA as *mut c_void,
            );

            Some((status, cat_path_str))
        })();

        let _ = CryptCATAdminReleaseContext(cat_admin, 0);
        result
    }
}

fn extract_embedded_signer_name(file_path: &str) -> Option<String> {
    let wpath = to_wide_null(file_path);
    unsafe {
        let mut store = HCERTSTORE::default();
        let mut msg: *mut c_void = std::ptr::null_mut();
        let ok = CryptQueryObject(
            CERT_QUERY_OBJECT_FILE,
            wpath.as_ptr() as *const c_void,
            CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
            CERT_QUERY_FORMAT_FLAG_BINARY,
            0,
            None,
            None,
            None,
            Some(&mut store),
            Some(&mut msg),
            None,
        )
        .is_ok();

        if !ok {
            return None;
        }

        let mut signer = None;
        if !store.is_invalid() {
            let mut ctx = CertEnumCertificatesInStore(store, None);
            while !ctx.is_null() {
                let mut name_buf = [0u16; 256];
                let len = CertGetNameStringW(
                    ctx,
                    CERT_NAME_SIMPLE_DISPLAY_TYPE,
                    0,
                    None,
                    Some(&mut name_buf),
                );
                if len > 1 {
                    let candidate = String::from_utf16_lossy(&name_buf[..(len as usize - 1)])
                        .trim()
                        .to_string();
                    if !candidate.is_empty()
                        && !candidate.to_ascii_lowercase().contains("timestamp")
                        && !candidate.to_ascii_lowercase().contains("root")
                    {
                        signer = Some(candidate);
                        let _ = CertFreeCertificateContext(Some(ctx));
                        break;
                    }
                    if signer.is_none() && !candidate.is_empty() {
                        signer = Some(candidate);
                    }
                }
                ctx = CertEnumCertificatesInStore(store, Some(ctx));
            }
            let _ = CertCloseStore(store, 0);
        }
        if !msg.is_null() {
            let _ = CryptMsgClose(Some(msg));
        }

        signer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn sha256_verification_passes_on_match_and_fails_on_mismatch() {
        let tmp = std::env::temp_dir().join(format!(
            "systempulse_sha256_test_{}.bin",
            std::process::id()
        ));
        fs::write(&tmp, b"systempulse-driver-payload").unwrap();

        let computed = compute_sha256(&tmp).unwrap();
        assert_eq!(computed.len(), 64);

        let verified = verify_sha256(&tmp, &computed.to_ascii_uppercase())
            .expect("matching SHA-256 should succeed");
        assert_eq!(verified, computed);

        let wrong_hex = "0".repeat(64);
        let err = verify_sha256(&tmp, &wrong_hex).expect_err("mismatched SHA-256 must fail");
        assert!(err.contains("SHA-256"));

        let invalid_hex = "not-a-valid-sha256";
        assert!(verify_sha256(&tmp, invalid_hex).is_err());

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn winverifytrust_rejects_unsigned_temp_file_and_passes_kernel32() {
        // 1. Unsigned temporary file must be rejected (Unsigned / !is_trusted)
        let tmp = std::env::temp_dir().join(format!(
            "systempulse_unsigned_test_{}.bin",
            std::process::id()
        ));
        fs::write(&tmp, b"MZ unsigned fake binary payload").unwrap();

        let unsigned_report = verify_authenticode_winverifytrust(&tmp);
        assert!(
            !unsigned_report.is_trusted(),
            "unsigned file must NOT be trusted: {:?}",
            unsigned_report
        );
        assert_eq!(unsigned_report.status, TrustStatus::Unsigned);
        let _ = fs::remove_file(&tmp);

        // 2. Signed Windows system DLL (kernel32.dll) must pass WinVerifyTrust
        let kernel32 = Path::new(r"C:\Windows\System32\kernel32.dll");
        assert!(kernel32.exists(), "kernel32.dll must exist on Windows");
        let kernel_report = verify_authenticode_winverifytrust(kernel32);
        assert!(
            kernel_report.is_trusted(),
            "kernel32.dll must pass WinVerifyTrust: {:?}",
            kernel_report
        );
        assert_eq!(kernel_report.status, TrustStatus::Verified);
    }
}
