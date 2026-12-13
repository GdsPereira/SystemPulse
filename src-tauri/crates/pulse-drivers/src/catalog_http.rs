use reqwest::redirect::Policy;
use reqwest::{Client, Url};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_CATALOG_TIMEOUT: Duration = Duration::from_secs(15);
pub const DEFAULT_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);
pub const DEFAULT_MAX_CATALOG_BYTES: u64 = 16 * 1024 * 1024; // 16 MiB
pub const DEFAULT_MAX_PACKAGE_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB
pub const MAX_REDIRECT_HOPS: usize = 5;

const USER_AGENT: &str = "SystemPulse-DriverEngine/1.0 (Windows NT 10.0; Win64; x64)";

/// Strict exact host allowlist — official primary vendor and Microsoft sources only.
const OFFICIAL_EXACT_HOSTS: &[&str] = &[
    // Microsoft Update Catalog & Windows Update delivery
    "catalog.update.microsoft.com",
    "www.catalog.update.microsoft.com",
    "download.windowsupdate.com",
    // Dell
    "downloads.dell.com",
    "dl.dell.com",
    "www.dell.com",
    // Lenovo
    "download.lenovo.com",
    "pcsupport.lenovo.com",
    "support.lenovo.com",
    // HP
    "ftp.hp.com",
    "support.hp.com",
    "whp-aus1.cold.extweb.hp.com",
    "whp-aus2.cold.extweb.hp.com",
    "whp-hou4.cold.extweb.hp.com",
    "whp-hou9.cold.extweb.hp.com",
    // NVIDIA
    "www.nvidia.com",
    "us.download.nvidia.com",
    "international.download.nvidia.com",
    "gfwsl.geforce.com",
    // AMD
    "drivers.amd.com",
    "download.amd.com",
    "www.amd.com",
    // Intel
    "downloadmirror.intel.com",
    "dsadata.intel.com",
    "downloadcenter.intel.com",
    "www.intel.com",
];

/// Strict dot-prefixed subdomain suffixes for official CDN edge hosts.
const OFFICIAL_SUFFIX_HOSTS: &[&str] = &[
    ".windowsupdate.com",
    ".update.microsoft.com",
    ".dl.delivery.mp.microsoft.com",
    ".cold.extweb.hp.com",
    ".download.nvidia.com",
];

/// Checks whether a normalized domain host is in the strict official allowlist.
pub fn is_official_domain(host: &str) -> bool {
    let normalized = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }

    if OFFICIAL_EXACT_HOSTS.contains(&normalized.as_str()) {
        return true;
    }

    OFFICIAL_SUFFIX_HOSTS
        .iter()
        .any(|suffix| normalized.len() > suffix.len() && normalized.ends_with(suffix))
}

/// Validates a parsed URL against strict HTTPS-only, no-IP-literal, no-userinfo,
/// and official primary domain allowlist rules.
pub fn validate_official_parsed_url(url: &Url) -> Result<(), String> {
    if url.scheme() != "https" {
        return Err(format!(
            "Protocolo não permitido '{}': apenas HTTPS é aceito para catálogos e downloads de drivers.",
            url.scheme()
        ));
    }

    if !url.username().is_empty() || url.password().is_some() {
        return Err("URLs com credenciais embutidas (userinfo) são bloqueadas.".to_string());
    }

    match url.domain() {
        Some(domain) => {
            if !is_official_domain(domain) {
                return Err(format!(
                    "Domínio '{}' bloqueado pela política de fontes oficiais.",
                    domain
                ));
            }
            Ok(())
        }
        None => match url.host_str() {
            Some(raw_host) => Err(format!(
                "Endereços IP literais ou hosts não-DNS ({raw_host}) são bloqueados pela política de fontes oficiais."
            )),
            None => Err("URL inválida: host ausente.".to_string()),
        },
    }
}

/// Parses and validates a raw URL string against the official domain allowlist.
pub fn validate_official_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL vazia.".to_string());
    }
    let parsed = Url::parse(trimmed).map_err(|e| format!("URL inválida '{trimmed}': {e}"))?;
    validate_official_parsed_url(&parsed)?;
    Ok(parsed)
}

/// Validates a single redirect hop against hop count and official domain allowlist.
pub fn validate_redirect_hop(target_url: &Url, previous_hops: usize) -> Result<(), String> {
    if previous_hops >= MAX_REDIRECT_HOPS {
        return Err(format!(
            "Limite de redirecionamentos ({MAX_REDIRECT_HOPS}) excedido."
        ));
    }
    validate_official_parsed_url(target_url)
}

/// HTTPS-only HTTP client enforcing official domain allowlist on initial request
/// and on every redirect hop, plus timeout and max payload size guards.
#[derive(Clone)]
pub struct CatalogHttpClient {
    client: Client,
    max_payload_bytes: u64,
}

impl CatalogHttpClient {
    pub fn new(timeout: Duration, max_payload_bytes: u64) -> Result<Self, String> {
        let redirect_policy = Policy::custom(|attempt| {
            let previous = attempt.previous().len();
            match validate_redirect_hop(attempt.url(), previous) {
                Ok(()) => attempt.follow(),
                Err(reason) => attempt.error(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    reason,
                )),
            }
        });

        let client = Client::builder()
            .https_only(true)
            .user_agent(USER_AGENT)
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(10))
            .redirect(redirect_policy)
            .build()
            .map_err(|e| format!("Falha ao inicializar cliente HTTPS de catálogos: {e}"))?;

        Ok(Self {
            client,
            max_payload_bytes,
        })
    }

    pub fn default_catalog() -> Result<Self, String> {
        Self::new(DEFAULT_CATALOG_TIMEOUT, DEFAULT_MAX_CATALOG_BYTES)
    }

    pub fn default_download() -> Result<Self, String> {
        Self::new(DEFAULT_DOWNLOAD_TIMEOUT, DEFAULT_MAX_PACKAGE_BYTES)
    }

    /// Performs an HTTPS GET to an allowlisted URL and reads UTF-8 text within `max_payload_bytes`.
    pub async fn get_text(&self, url: &str) -> Result<String, String> {
        let validated = validate_official_url(url)?;
        let mut resp = self
            .client
            .get(validated)
            .send()
            .await
            .map_err(|e| format!("Erro na requisição HTTPS para '{url}': {e}"))?;

        if !resp.status().is_success() {
            return Err(format!(
                "Resposta HTTP {} ao consultar '{}'.",
                resp.status().as_u16(),
                url
            ));
        }

        // Re-validate final URL after any redirects as defense-in-depth.
        validate_official_parsed_url(resp.url())?;

        if let Some(len) = resp.content_length() {
            if len > self.max_payload_bytes {
                return Err(format!(
                    "Payload de '{}' excede o limite de {} bytes (anunciado: {} bytes).",
                    url, self.max_payload_bytes, len
                ));
            }
        }

        let mut buf = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("Erro ao ler resposta de '{url}': {e}"))?
        {
            if (buf.len() as u64).saturating_add(chunk.len() as u64) > self.max_payload_bytes {
                return Err(format!(
                    "Payload de '{}' excedeu o limite máximo de {} bytes durante a leitura.",
                    url, self.max_payload_bytes
                ));
            }
            buf.extend_from_slice(&chunk);
        }

        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    /// Performs an HTTPS POST with form fields to an allowlisted URL and reads UTF-8 text.
    pub async fn post_form_text(
        &self,
        url: &str,
        form: &[(&str, &str)],
    ) -> Result<String, String> {
        let validated = validate_official_url(url)?;
        let mut resp = self
            .client
            .post(validated)
            .form(form)
            .send()
            .await
            .map_err(|e| format!("Erro na requisição POST HTTPS para '{url}': {e}"))?;

        if !resp.status().is_success() {
            return Err(format!(
                "Resposta HTTP {} ao consultar '{}'.",
                resp.status().as_u16(),
                url
            ));
        }

        validate_official_parsed_url(resp.url())?;

        if let Some(len) = resp.content_length() {
            if len > self.max_payload_bytes {
                return Err(format!(
                    "Payload POST de '{}' excede o limite de {} bytes.",
                    url, self.max_payload_bytes
                ));
            }
        }

        let mut buf = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("Erro ao ler resposta POST de '{url}': {e}"))?
        {
            if (buf.len() as u64).saturating_add(chunk.len() as u64) > self.max_payload_bytes {
                return Err(format!(
                    "Payload POST de '{}' excedeu o limite máximo de {} bytes.",
                    url, self.max_payload_bytes
                ));
            }
            buf.extend_from_slice(&chunk);
        }

        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    /// Streams an HTTPS download from an allowlisted URL to `dest_path`, enforcing `max_bytes`.
    pub async fn download_to_file(
        &self,
        url: &str,
        dest_path: &Path,
        max_bytes: Option<u64>,
    ) -> Result<u64, String> {
        let validated = validate_official_url(url)?;
        let limit = max_bytes.unwrap_or(self.max_payload_bytes);

        let mut resp = self
            .client
            .get(validated)
            .send()
            .await
            .map_err(|e| format!("Falha ao iniciar download de '{url}': {e}"))?;

        if !resp.status().is_success() {
            return Err(format!(
                "Download falhou com HTTP {} para '{}'.",
                resp.status().as_u16(),
                url
            ));
        }

        validate_official_parsed_url(resp.url())?;

        if let Some(len) = resp.content_length() {
            if len > limit {
                return Err(format!(
                    "Arquivo em '{}' ({len} bytes) excede o limite permitido de {limit} bytes.",
                    url
                ));
            }
        }

        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Falha ao criar diretório de destino: {e}"))?;
        }

        let mut file = fs::File::create(dest_path)
            .map_err(|e| format!("Falha ao criar arquivo '{}': {e}", dest_path.display()))?;

        let mut total_written = 0u64;
        loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    let next_total = total_written.saturating_add(chunk.len() as u64);
                    if next_total > limit {
                        drop(file);
                        let _ = fs::remove_file(dest_path);
                        return Err(format!(
                            "Download de '{}' excedeu o limite máximo de {limit} bytes.",
                            url
                        ));
                    }
                    if let Err(e) = file.write_all(&chunk) {
                        drop(file);
                        let _ = fs::remove_file(dest_path);
                        return Err(format!("Erro ao gravar arquivo baixado: {e}"));
                    }
                    total_written = next_total;
                }
                Ok(None) => break,
                Err(e) => {
                    drop(file);
                    let _ = fs::remove_file(dest_path);
                    return Err(format!("Download interrompido para '{url}': {e}"));
                }
            }
        }

        file.flush()
            .map_err(|e| format!("Erro ao finalizar escrita do arquivo baixado: {e}"))?;
        Ok(total_written)
    }
}

/// Local JSON cache with TTL stored under `<app_dir>/cache/drivers/`.
#[derive(Debug, Clone)]
pub struct CatalogCache {
    cache_dir: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
struct CacheEnvelope<T> {
    cached_at_epoch_secs: u64,
    payload: T,
}

impl CatalogCache {
    pub fn new(app_dir: &Path) -> Self {
        let cache_dir = app_dir.join("cache").join("drivers");
        let _ = fs::create_dir_all(&cache_dir);
        Self { cache_dir }
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    fn key_path(&self, key: &str) -> PathBuf {
        let safe_key: String = key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(96)
            .collect();
        let file_name = if safe_key.is_empty() {
            "default.json".to_string()
        } else {
            format!("{safe_key}.json")
        };
        self.cache_dir.join(file_name)
    }

    fn now_epoch_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str, ttl: Duration) -> Option<T> {
        let path = self.key_path(key);
        let raw = fs::read_to_string(&path).ok()?;
        let envelope: CacheEnvelope<T> = serde_json::from_str(&raw).ok()?;
        let now = Self::now_epoch_secs();
        if now.saturating_sub(envelope.cached_at_epoch_secs) <= ttl.as_secs() {
            Some(envelope.payload)
        } else {
            None
        }
    }

    pub fn set<T: Serialize>(&self, key: &str, payload: &T) -> Result<(), String> {
        fs::create_dir_all(&self.cache_dir)
            .map_err(|e| format!("Falha ao criar diretório de cache de drivers: {e}"))?;
        let envelope = CacheEnvelope {
            cached_at_epoch_secs: Self::now_epoch_secs(),
            payload,
        };
        let json = serde_json::to_string_pretty(&envelope)
            .map_err(|e| format!("Falha ao serializar cache de catálogo: {e}"))?;
        let path = self.key_path(key);
        fs::write(&path, json).map_err(|e| format!("Falha ao gravar cache de catálogo: {e}"))
    }

    pub fn clear_key(&self, key: &str) {
        let _ = fs::remove_file(self.key_path(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_official_https_urls() {
        let valid_urls = [
            "https://catalog.update.microsoft.com/Search.aspx?q=PCI%5CVEN_10DE",
            "https://www.catalog.update.microsoft.com/DownloadDialog.aspx",
            "https://catalog.s.download.windowsupdate.com/d/msdownload/update/driver/drvs/2025/01/test.cab",
            "https://downloads.dell.com/catalog/CatalogPC.cab",
            "https://dl.dell.com/FOLDER12345M/1/driver.exe",
            "https://download.lenovo.com/catalog/20XW_Win11.xml",
            "https://ftp.hp.com/pub/softpaq/sp150001-150500/sp150123.exe",
            "https://whp-aus1.cold.extweb.hp.com/pub/softpaq/sp150123.exe",
            "https://www.nvidia.com/Download/index.aspx",
            "https://us.download.nvidia.com/Windows/566.36/566.36-desktop-win10-win11-64bit.exe",
            "https://drivers.amd.com/drivers/whql-amd-software-adrenalin.exe",
            "https://downloadmirror.intel.com/834512/gfx_win_101.6078.exe",
            "https://dsadata.intel.com/dsa/api/v1/drivers",
            "https://www.intel.com/content/www/us/en/support/detect.html",
        ];

        for u in valid_urls {
            assert!(
                validate_official_url(u).is_ok(),
                "expected official HTTPS URL to be allowed: {u}"
            );
        }
    }

    #[test]
    fn blocks_http_ip_literals_userinfo_and_untrusted_domains() {
        let blocked_urls = [
            // HTTP downgrade on official domain
            "http://catalog.update.microsoft.com/Search.aspx?q=test",
            "http://download.windowsupdate.com/driver.cab",
            "http://downloads.dell.com/catalog/CatalogPC.cab",
            // Third-party / mirror / spoofed domains
            "https://driverpack.io/driver.exe",
            "https://catalog.update.microsoft.com.evil.com/driver.cab",
            "https://evil-nvidia.com/driver.exe",
            "https://notwindowsupdate.com/driver.cab",
            "https://dl.evil.example/driver.cab",
            // IP literals
            "https://13.107.4.50/driver.cab",
            "https://[::1]/driver.cab",
            // Userinfo
            "https://user:pass@catalog.update.microsoft.com/Search.aspx",
            // Non-HTTP schemes
            "file:///C:/Windows/System32/cmd.exe",
            "ftp://ftp.hp.com/pub/softpaq/sp123.exe",
        ];

        for u in blocked_urls {
            assert!(
                validate_official_url(u).is_err(),
                "expected URL to be blocked: {u}"
            );
        }
    }

    #[test]
    fn blocks_redirects_to_non_allowlisted_domains_or_http() {
        let ok_hop = Url::parse("https://catalog.s.download.windowsupdate.com/driver.cab").unwrap();
        assert!(validate_redirect_hop(&ok_hop, 0).is_ok());
        assert!(validate_redirect_hop(&ok_hop, MAX_REDIRECT_HOPS - 1).is_ok());
        assert!(validate_redirect_hop(&ok_hop, MAX_REDIRECT_HOPS).is_err());

        let evil_hop = Url::parse("https://cdn.thirdparty-mirror.example/driver.cab").unwrap();
        assert!(validate_redirect_hop(&evil_hop, 0).is_err());

        let http_hop = Url::parse("http://download.windowsupdate.com/driver.cab").unwrap();
        assert!(validate_redirect_hop(&http_hop, 0).is_err());
    }

    #[test]
    fn catalog_cache_roundtrip_and_ttl_expiry() {
        let tmp = std::env::temp_dir().join(format!(
            "systempulse_cache_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let cache = CatalogCache::new(&tmp);

        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        struct Dummy {
            name: String,
        }

        let item = Dummy {
            name: "test_driver".into(),
        };
        cache.set("ms_catalog/PCI\\VEN_10DE", &item).unwrap();

        let hit: Option<Dummy> = cache.get("ms_catalog/PCI\\VEN_10DE", Duration::from_secs(60));
        assert_eq!(hit, Some(item));

        // Manually backdate the cache envelope to simulate expiry.
        let path = cache.key_path("ms_catalog/PCI\\VEN_10DE");
        let expired = r#"{"cached_at_epoch_secs":1,"payload":{"name":"old"}}"#;
        fs::write(&path, expired).unwrap();
        let miss: Option<Dummy> = cache.get("ms_catalog/PCI\\VEN_10DE", Duration::from_secs(60));
        assert_eq!(miss, None);

        let _ = fs::remove_dir_all(&tmp);
    }
}
