use crate::models::{DnsBenchmarkResult, NetworkTelemetry, PingSample};
use chrono::Utc;
use pulse_common::{hidden_command, is_elevated, SafeHKey};
use pulse_safety::snapshot::{DnsBackup, MmcssBackup, SnapshotManager};
use std::collections::VecDeque;
use std::net::IpAddr;
use std::str::FromStr;
use std::time::{Duration, Instant};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::timeout;
use windows::core::w;
use windows::Win32::System::Registry::{
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE,
    REG_DWORD,
};

pub fn build_dns_query_packet(tx_id: u16) -> [u8; 32] {
    let mut pkt = [0u8; 32];
    pkt[0] = (tx_id >> 8) as u8;
    pkt[1] = (tx_id & 0xff) as u8;
    pkt[2] = 0x01;
    pkt[5] = 0x01;
    pkt[12] = 10;
    pkt[13..23].copy_from_slice(b"cloudflare");
    pkt[23] = 3;
    pkt[24..27].copy_from_slice(b"com");
    pkt[27] = 0;
    pkt[29] = 1;
    pkt[31] = 1;
    pkt
}

pub fn compute_jitter(samples: &[f64]) -> f64 {
    if samples.len() < 2 {
        return 0.0;
    }
    let mut sum = 0.0;
    for pair in samples.windows(2) {
        sum += (pair[1] - pair[0]).abs();
    }
    sum / (samples.len() - 1) as f64
}

pub async fn probe_latency_ms(ip: &str, timeout_ms: u64) -> Option<f64> {
    let tx_id: u16 = ((Utc::now().timestamp_subsec_nanos() & 0xffff) as u16) ^ 0x4750;
    let pkt = build_dns_query_packet(tx_id);
    let target_udp = format!("{ip}:53");

    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await {
        let start = Instant::now();
        if sock.send_to(&pkt, &target_udp).await.is_ok() {
            let mut buf = [0u8; 256];
            if let Ok(Ok((len, _))) =
                timeout(Duration::from_millis(timeout_ms), sock.recv_from(&mut buf)).await
            {
                if len >= 2 && buf[0] == pkt[0] && buf[1] == pkt[1] {
                    return Some(start.elapsed().as_secs_f64() * 1000.0);
                }
            }
        }
    }

    let target_tcp = format!("{ip}:443");
    let start = Instant::now();
    if let Ok(Ok(_stream)) = timeout(
        Duration::from_millis(timeout_ms),
        TcpStream::connect(&target_tcp),
    )
    .await
    {
        return Some(start.elapsed().as_secs_f64() * 1000.0);
    }

    None
}

pub struct NetworkMonitor {
    samples: VecDeque<PingSample>,
    pub qos_active: bool,
    pub updates_paused: bool,
    pub mmcss_active: bool,
    pub wifi_scan_suppressed: bool,
    pub active_dns: Vec<String>,
}

impl Default for NetworkMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkMonitor {
    pub fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(30),
            qos_active: false,
            updates_paused: false,
            mmcss_active: false,
            wifi_scan_suppressed: false,
            active_dns: Vec::new(),
        }
    }

    pub fn push_probe(&mut self, ping_ms: Option<f64>) {
        if self.samples.len() >= 30 {
            self.samples.pop_front();
        }
        let valid: Vec<f64> = self
            .samples
            .iter()
            .filter_map(|s| s.ping_ms)
            .chain(ping_ms)
            .collect();
        let jitter_ms = compute_jitter(&valid);
        self.samples.push_back(PingSample {
            timestamp: Utc::now().format("%H:%M:%S").to_string(),
            ping_ms,
            jitter_ms,
        });
    }

    pub fn telemetry(&self) -> NetworkTelemetry {
        let valid: Vec<f64> = self.samples.iter().filter_map(|s| s.ping_ms).collect();
        let current_ping_ms = self.samples.back().and_then(|s| s.ping_ms);
        let avg_ping_ms = if valid.is_empty() {
            None
        } else {
            Some(valid.iter().sum::<f64>() / valid.len() as f64)
        };
        let jitter_ms = compute_jitter(&valid);
        let packet_loss_pct = if self.samples.is_empty() {
            0.0
        } else {
            let lost = self.samples.iter().filter(|s| s.ping_ms.is_none()).count();
            (lost as f32 / self.samples.len() as f32) * 100.0
        };

        NetworkTelemetry {
            current_ping_ms,
            avg_ping_ms,
            jitter_ms,
            packet_loss_pct,
            samples: self.samples.iter().cloned().collect(),
            qos_active: self.qos_active,
            updates_paused: self.updates_paused,
            mmcss_active: self.mmcss_active,
            wifi_scan_suppressed: self.wifi_scan_suppressed,
            active_dns: self.active_dns.clone(),
        }
    }
}

pub async fn benchmark_dns_providers() -> Vec<DnsBenchmarkResult> {
    let providers = [
        ("Cloudflare", "1.1.1.1", "1.0.0.1"),
        ("Google", "8.8.8.8", "8.8.4.4"),
        ("Quad9", "9.9.9.9", "149.112.112.112"),
        ("OpenDNS", "208.67.222.222", "208.67.220.220"),
    ];

    let mut handles = Vec::new();
    for (name, primary, secondary) in providers {
        handles.push(tokio::spawn(async move {
            let mut rtts = Vec::new();
            let probes = 5usize;
            for _ in 0..probes {
                if let Some(ms) = probe_latency_ms(primary, 900).await {
                    rtts.push(ms);
                }
                tokio::time::sleep(Duration::from_millis(60)).await;
            }
            let loss_pct = ((probes - rtts.len()) as f32 / probes as f32) * 100.0;
            let avg_ms = if rtts.is_empty() {
                None
            } else {
                Some(rtts.iter().sum::<f64>() / rtts.len() as f64)
            };
            let min_ms = rtts.iter().copied().reduce(f64::min);
            let jitter_ms = if rtts.len() >= 2 {
                Some(compute_jitter(&rtts))
            } else {
                None
            };
            DnsBenchmarkResult {
                provider: name.to_string(),
                primary: primary.to_string(),
                secondary: secondary.to_string(),
                avg_ms,
                min_ms,
                jitter_ms,
                loss_pct,
            }
        }));
    }

    let mut results = Vec::new();
    for h in handles {
        if let Ok(r) = h.await {
            results.push(r);
        }
    }
    results.sort_by(|a, b| {
        let a_val = a.avg_ms.unwrap_or(9999.0);
        let b_val = b.avg_ms.unwrap_or(9999.0);
        a_val
            .partial_cmp(&b_val)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results
}

fn require_admin(feature: &str) -> Result<(), String> {
    if !is_elevated() {
        Err(format!(
            "'{feature}' requer privilégios de Administrador. Clique em 'Elevar Admin'."
        ))
    } else {
        Ok(())
    }
}

pub fn apply_game_qos(game_exe_name: &str, snapshot: &mut SnapshotManager) -> Result<(), String> {
    require_admin("Policy QoS DSCP 46")?;
    let exe = game_exe_name.trim();
    if exe.is_empty() || !exe.to_ascii_lowercase().ends_with(".exe") {
        return Ok(());
    }
    let policy_name = "SystemPulse_ActiveGame";
    const APPLY_QOS_SCRIPT: &str = "Remove-NetQosPolicy -Name $env:SYSTEMPULSE_QOS_NAME -Confirm:$false -ErrorAction SilentlyContinue; New-NetQosPolicy -Name $env:SYSTEMPULSE_QOS_NAME -AppPathNameMatchCondition $env:SYSTEMPULSE_QOS_EXE -DSCPAction 46 -NetworkProfile All -ErrorAction Stop | Out-Null";
    let out = hidden_command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            APPLY_QOS_SCRIPT,
        ])
        .env("SYSTEMPULSE_QOS_NAME", policy_name)
        .env("SYSTEMPULSE_QOS_EXE", exe)
        .output()
        .map_err(|e| format!("Falha ao executar PowerShell QoS: {e}"))?;
    if out.status.success() {
        snapshot.record_qos_policy(policy_name.to_string());
        Ok(())
    } else {
        Err(format!(
            "Erro ao criar política QoS: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

pub fn remove_game_qos(snapshot: &mut SnapshotManager) {
    if let Some(policy_name) = snapshot.state.active_qos_policy_name.clone() {
        const REMOVE_QOS_SCRIPT: &str =
            "Remove-NetQosPolicy -Name $env:SYSTEMPULSE_QOS_NAME -Confirm:$false -ErrorAction SilentlyContinue";
        let _ = hidden_command("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                REMOVE_QOS_SCRIPT,
            ])
            .env("SYSTEMPULSE_QOS_NAME", &policy_name)
            .output();
        snapshot.clear_qos_policy();
    }
}

pub fn pause_update_services(snapshot: &mut SnapshotManager) -> Result<Vec<String>, String> {
    require_admin("Pausar Updates em Segundo Plano")?;
    let targets = ["BITS", "DoSvc"];
    let mut paused = Vec::new();
    for svc in targets {
        let check = hidden_command("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!("(Get-Service -Name '{svc}' -ErrorAction SilentlyContinue).Status"),
            ])
            .output();
        if let Ok(o) = check {
            let status = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if status.eq_ignore_ascii_case("Running") {
                let stop = hidden_command("net").args(["stop", svc, "/y"]).output();
                if matches!(stop, Ok(res) if res.status.success()) {
                    snapshot.record_paused_service(svc.to_string());
                    paused.push(svc.to_string());
                }
            }
        }
    }
    Ok(paused)
}

pub fn restore_update_services(snapshot: &mut SnapshotManager) {
    let services = snapshot.state.paused_services.clone();
    if services.is_empty() {
        return;
    }
    for svc in services {
        let _ = hidden_command("net").args(["start", &svc]).output();
    }
    snapshot.clear_paused_services();
}

pub fn is_mmcss_unthrottled() -> bool {
    let subkey = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey, 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let _guard = SafeHKey(hkey);
        let mut val: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        if RegQueryValueExW(
            hkey,
            w!("NetworkThrottlingIndex"),
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            return val == 0xffff_ffff;
        }
    }
    false
}

pub fn apply_mmcss_tuning(snapshot: &mut SnapshotManager) -> Result<(), String> {
    require_admin("MMCSS Network Unthrottle")?;
    let subkey = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile");
    unsafe {
        let mut hkey = HKEY::default();
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey,
            0,
            KEY_READ | KEY_WRITE,
            &mut hkey,
        )
        .ok()
        .map_err(|e| format!("Falha ao abrir chave MMCSS: {e}"))?;
        let _guard = SafeHKey(hkey);

        let read_dword = |name: windows::core::PCWSTR| -> Option<u32> {
            let mut val: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            if RegQueryValueExW(
                hkey,
                name,
                None,
                None,
                Some(&mut val as *mut u32 as *mut u8),
                Some(&mut size),
            )
            .is_ok()
            {
                Some(val)
            } else {
                None
            }
        };

        let backup = MmcssBackup {
            network_throttling_index: read_dword(w!("NetworkThrottlingIndex")),
            system_responsiveness: read_dword(w!("SystemResponsiveness")),
        };
        snapshot.record_mmcss_if_unset(backup);

        let throttle_off: u32 = 0xffff_ffff;
        let resp_gaming: u32 = 10;
        let b1 = std::slice::from_raw_parts(&throttle_off as *const u32 as *const u8, 4);
        let b2 = std::slice::from_raw_parts(&resp_gaming as *const u32 as *const u8, 4);
        RegSetValueExW(hkey, w!("NetworkThrottlingIndex"), 0, REG_DWORD, Some(b1))
            .ok()
            .map_err(|e| format!("Erro ao gravar NetworkThrottlingIndex: {e}"))?;
        RegSetValueExW(hkey, w!("SystemResponsiveness"), 0, REG_DWORD, Some(b2))
            .ok()
            .map_err(|e| format!("Erro ao gravar SystemResponsiveness: {e}"))?;
    }
    Ok(())
}

pub fn restore_mmcss_tuning(snapshot: &mut SnapshotManager) {
    let Some(backup) = snapshot.state.original_mmcss.clone() else {
        return;
    };
    let subkey = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey, 0, KEY_WRITE, &mut hkey).is_ok() {
            let _guard = SafeHKey(hkey);
            let throttle = backup.network_throttling_index.unwrap_or(10);
            let resp = backup.system_responsiveness.unwrap_or(20);
            let b1 = std::slice::from_raw_parts(&throttle as *const u32 as *const u8, 4);
            let b2 = std::slice::from_raw_parts(&resp as *const u32 as *const u8, 4);
            let _ = RegSetValueExW(hkey, w!("NetworkThrottlingIndex"), 0, REG_DWORD, Some(b1));
            let _ = RegSetValueExW(hkey, w!("SystemResponsiveness"), 0, REG_DWORD, Some(b2));
        }
    }
    snapshot.clear_mmcss();
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveDnsInfo {
    pub interface_alias: String,
    pub is_dhcp: bool,
    pub servers: Vec<String>,
}

pub fn parse_active_dns_output(output: &str) -> Option<ActiveDnsInfo> {
    let line = output.lines().map(str::trim).find(|l| !l.is_empty())?;
    let mut parts = line.splitn(3, '|');
    let alias = parts.next()?.trim();
    if alias.is_empty() {
        return None;
    }
    let second = parts.next()?;
    let (dhcp_token, servers_str) = match parts.next() {
        Some(third) => (Some(second.trim()), third),
        None => (None, second),
    };
    let servers: Vec<String> = servers_str
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let is_dhcp = match dhcp_token.map(|t| t.to_ascii_lowercase()).as_deref() {
        Some("dhcp" | "true" | "enabled" | "1") => true,
        Some("static" | "false" | "disabled" | "0") => false,
        _ => servers.is_empty(),
    };
    Some(ActiveDnsInfo {
        interface_alias: alias.to_string(),
        is_dhcp,
        servers,
    })
}

pub fn read_active_dns_info() -> Option<ActiveDnsInfo> {
    let script = r#"
$route = Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Sort-Object RouteMetric | Select-Object -First 1
if ($route) {
  $alias = $route.InterfaceAlias
  $dns = (Get-DnsClientServerAddress -InterfaceIndex $route.InterfaceIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses
  $adapter = Get-NetAdapter -InterfaceIndex $route.InterfaceIndex -ErrorAction SilentlyContinue
  $dhcpDns = 'unknown'
  if ($adapter -and $adapter.InterfaceGuid) {
    $regPath = "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$($adapter.InterfaceGuid)"
    $reg = Get-ItemProperty -Path $regPath -ErrorAction SilentlyContinue
    if ($null -ne $reg) {
      if ([string]::IsNullOrWhiteSpace($reg.NameServer)) { $dhcpDns = 'dhcp' } else { $dhcpDns = 'static' }
    }
  }
  if ($dhcpDns -eq 'unknown') {
    $ipif = Get-NetIPInterface -InterfaceIndex $route.InterfaceIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue
    if ($ipif -and $ipif.Dhcp -eq 'Enabled') { $dhcpDns = 'dhcp' } else { $dhcpDns = 'static' }
  }
  Write-Output "$alias|$dhcpDns|$($dns -join ',')"
}
"#;
    if let Ok(out) = hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
    {
        let txt = String::from_utf8_lossy(&out.stdout);
        return parse_active_dns_output(&txt);
    }
    None
}

pub fn read_active_dns_servers() -> (Option<String>, Vec<String>) {
    match read_active_dns_info() {
        Some(info) => (Some(info.interface_alias), info.servers),
        None => (None, Vec::new()),
    }
}

pub fn validate_dns_ip(raw: &str) -> Result<IpAddr, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Endereço IP de DNS não pode ser vazio.".to_string());
    }
    IpAddr::from_str(trimmed).map_err(|_| {
        format!(
            "Endereço IP de DNS inválido: '{trimmed}'. Informe um endereço IPv4 ou IPv6 válido."
        )
    })
}

pub fn apply_dns_provider(
    primary: &str,
    secondary: &str,
    snapshot: &mut SnapshotManager,
) -> Result<(), String> {
    let primary_ip = validate_dns_ip(primary)?;
    let secondary_ip = validate_dns_ip(secondary)?;

    require_admin("Aplicar DNS no Adaptador")?;
    let dns_info = read_active_dns_info()
        .ok_or_else(|| "Nenhuma interface de rede padrão detectada.".to_string())?;
    let iface = dns_info.interface_alias;

    snapshot.record_dns_if_unset(DnsBackup {
        interface_alias: iface.clone(),
        was_dhcp: dns_info.is_dhcp,
        servers: dns_info.servers,
    });

    const APPLY_DNS_SCRIPT: &str = "Set-DnsClientServerAddress -InterfaceAlias $env:SYSTEMPULSE_DNS_IFACE -ServerAddresses @($env:SYSTEMPULSE_DNS_PRIMARY, $env:SYSTEMPULSE_DNS_SECONDARY) -ErrorAction Stop";
    let out = hidden_command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            APPLY_DNS_SCRIPT,
        ])
        .env("SYSTEMPULSE_DNS_IFACE", &iface)
        .env("SYSTEMPULSE_DNS_PRIMARY", primary_ip.to_string())
        .env("SYSTEMPULSE_DNS_SECONDARY", secondary_ip.to_string())
        .output()
        .map_err(|e| format!("Falha ao aplicar DNS: {e}"))?;
    if out.status.success() {
        let _ = hidden_command("ipconfig").arg("/flushdns").output();
        Ok(())
    } else {
        Err(format!(
            "Erro ao definir DNS: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

pub fn restore_dns(snapshot: &mut SnapshotManager) {
    const RESET_DNS_SCRIPT: &str = "Set-DnsClientServerAddress -InterfaceAlias $env:SYSTEMPULSE_DNS_IFACE -ResetServerAddresses -ErrorAction SilentlyContinue";
    const RESTORE_DNS_SCRIPT: &str = "$addrs = $env:SYSTEMPULSE_DNS_SERVERS -split ','; Set-DnsClientServerAddress -InterfaceAlias $env:SYSTEMPULSE_DNS_IFACE -ServerAddresses $addrs -ErrorAction SilentlyContinue";

    if let Some(backup) = snapshot.state.original_dns.clone() {
        let valid_servers: Vec<String> = backup
            .servers
            .iter()
            .filter_map(|s| validate_dns_ip(s).ok().map(|ip| ip.to_string()))
            .collect();
        if backup.was_dhcp || valid_servers.is_empty() {
            let _ = hidden_command("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    RESET_DNS_SCRIPT,
                ])
                .env("SYSTEMPULSE_DNS_IFACE", &backup.interface_alias)
                .output();
        } else {
            let _ = hidden_command("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    RESTORE_DNS_SCRIPT,
                ])
                .env("SYSTEMPULSE_DNS_IFACE", &backup.interface_alias)
                .env("SYSTEMPULSE_DNS_SERVERS", valid_servers.join(","))
                .output();
        }
        snapshot.clear_dns();
    } else if let (Some(iface), _) = read_active_dns_servers() {
        let _ = hidden_command("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                RESET_DNS_SCRIPT,
            ])
            .env("SYSTEMPULSE_DNS_IFACE", &iface)
            .output();
    }
}

pub fn build_netsh_wifi_autoconfig_args(iface: &str, enabled: bool) -> [String; 5] {
    let clean_iface = iface.trim().trim_matches('"');
    [
        "wlan".to_string(),
        "set".to_string(),
        "autoconfig".to_string(),
        if enabled {
            "enabled=yes".to_string()
        } else {
            "enabled=no".to_string()
        },
        format!("interface={clean_iface}"),
    ]
}

pub fn set_wifi_scan_suppression(
    enable: bool,
    snapshot: &mut SnapshotManager,
) -> Result<(), String> {
    if !enable {
        restore_wifi_scan(snapshot);
        return Ok(());
    }
    require_admin("Anti-Lag Spike Wi-Fi")?;
    let out = hidden_command("netsh")
        .args(["wlan", "show", "interfaces"])
        .output()
        .map_err(|e| format!("Falha ao consultar interfaces Wi-Fi: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let iface = text
        .lines()
        .find_map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with("Name") || trimmed.starts_with("Nome") {
                trimmed.split_once(':').map(|(_, v)| v.trim().to_string())
            } else {
                None
            }
        })
        .ok_or_else(|| "Nenhum adaptador Wi-Fi ativo encontrado.".to_string())?;

    let args = build_netsh_wifi_autoconfig_args(&iface, false);
    let res = hidden_command("netsh")
        .args(args)
        .output()
        .map_err(|e| format!("Falha ao configurar netsh wlan: {e}"))?;
    if res.status.success() {
        snapshot.record_wifi_autoconfig(iface);
        Ok(())
    } else {
        Err(format!(
            "Erro ao pausar scan Wi-Fi: {}",
            String::from_utf8_lossy(&res.stdout).trim()
        ))
    }
}

pub fn restore_wifi_scan(snapshot: &mut SnapshotManager) {
    if let Some(iface) = snapshot.state.wifi_autoconfig_disabled_iface.clone() {
        let args = build_netsh_wifi_autoconfig_args(&iface, true);
        let _ = hidden_command("netsh").args(args).output();
        snapshot.clear_wifi_autoconfig();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_dns_provider, build_dns_query_packet, build_netsh_wifi_autoconfig_args,
        compute_jitter, parse_active_dns_output, validate_dns_ip, ActiveDnsInfo,
    };
    use pulse_safety::snapshot::SnapshotManager;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    #[test]
    fn builds_valid_rfc1035_dns_query() {
        let pkt = build_dns_query_packet(0x1234);
        assert_eq!(pkt.len(), 32);
        assert_eq!(pkt[0], 0x12);
        assert_eq!(pkt[1], 0x34);
        assert_eq!(compute_jitter(&[10.0, 14.0, 12.0]), 3.0);
    }

    #[test]
    fn validate_dns_ip_accepts_valid_ipv4_and_ipv6() {
        assert_eq!(
            validate_dns_ip("1.1.1.1").unwrap(),
            IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))
        );
        assert_eq!(
            validate_dns_ip("  8.8.8.8  ").unwrap(),
            IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))
        );
        assert_eq!(
            validate_dns_ip("2606:4700:4700::1111").unwrap(),
            IpAddr::V6("2606:4700:4700::1111".parse::<Ipv6Addr>().unwrap())
        );
        assert_eq!(
            validate_dns_ip("  2001:4860:4860::8888 ").unwrap(),
            IpAddr::V6("2001:4860:4860::8888".parse::<Ipv6Addr>().unwrap())
        );
    }

    #[test]
    fn validate_dns_ip_rejects_empty_non_ip_and_injection_payloads() {
        let bad_inputs = [
            "",
            "   ",
            "abc",
            "999.999.999.999",
            "1.1.1.1'); calc.exe; #",
            "8.8.8.8; Start-Process calc.exe",
            "1.1.1.1\nwhoami",
            "$(calc.exe)",
        ];
        for payload in bad_inputs {
            assert!(
                validate_dns_ip(payload).is_err(),
                "expected payload to be rejected: {payload:?}"
            );
        }
    }

    #[test]
    fn apply_dns_provider_rejects_malicious_payloads_before_execution() {
        let mut snap =
            SnapshotManager::new_at(std::env::temp_dir().join("systempulse_test_dns_validation"));

        let err_primary =
            apply_dns_provider("1.1.1.1'); calc.exe; #", "8.8.8.8", &mut snap).unwrap_err();
        assert!(
            err_primary.contains("inválido"),
            "unexpected error: {err_primary}"
        );

        let err_secondary =
            apply_dns_provider("1.1.1.1", "8.8.8.8'); calc.exe; #", &mut snap).unwrap_err();
        assert!(
            err_secondary.contains("inválido"),
            "unexpected error: {err_secondary}"
        );

        let err_empty = apply_dns_provider("", "8.8.8.8", &mut snap).unwrap_err();
        assert!(err_empty.contains("vazio"), "unexpected error: {err_empty}");

        let err_non_ip = apply_dns_provider("1.1.1.1", "abc", &mut snap).unwrap_err();
        assert!(
            err_non_ip.contains("inválido"),
            "unexpected error: {err_non_ip}"
        );
    }

    #[test]
    fn netsh_wifi_autoconfig_args_avoid_embedded_quotes_for_spaced_adapters() {
        let disable_args = build_netsh_wifi_autoconfig_args("Wi-Fi 2", false);
        assert_eq!(
            disable_args,
            [
                "wlan",
                "set",
                "autoconfig",
                "enabled=no",
                "interface=Wi-Fi 2",
            ]
        );
        assert!(!disable_args[4].contains('"'));

        let enable_args = build_netsh_wifi_autoconfig_args("Local Area Connection", true);
        assert_eq!(
            enable_args,
            [
                "wlan",
                "set",
                "autoconfig",
                "enabled=yes",
                "interface=Local Area Connection",
            ]
        );
        assert!(!enable_args[4].contains('"'));

        let pre_quoted = build_netsh_wifi_autoconfig_args("\"Wi-Fi 2\"", false);
        assert_eq!(pre_quoted[4], "interface=Wi-Fi 2");
    }

    #[test]
    fn parse_active_dns_output_detects_dhcp_even_when_router_dns_present() {
        let parsed = parse_active_dns_output("Wi-Fi 2|dhcp|192.168.1.1,192.168.1.2\r\n").unwrap();
        assert_eq!(
            parsed,
            ActiveDnsInfo {
                interface_alias: "Wi-Fi 2".to_string(),
                is_dhcp: true,
                servers: vec!["192.168.1.1".to_string(), "192.168.1.2".to_string()],
            }
        );

        let static_parsed =
            parse_active_dns_output("Local Area Connection|static|1.1.1.1, 1.0.0.1").unwrap();
        assert_eq!(
            static_parsed,
            ActiveDnsInfo {
                interface_alias: "Local Area Connection".to_string(),
                is_dhcp: false,
                servers: vec!["1.1.1.1".to_string(), "1.0.0.1".to_string()],
            }
        );

        let dhcp_empty = parse_active_dns_output("Ethernet|dhcp|").unwrap();
        assert!(dhcp_empty.is_dhcp);
        assert!(dhcp_empty.servers.is_empty());

        let legacy_non_empty = parse_active_dns_output("Ethernet|8.8.8.8").unwrap();
        assert!(!legacy_non_empty.is_dhcp);
        assert_eq!(legacy_non_empty.servers, vec!["8.8.8.8".to_string()]);

        assert!(parse_active_dns_output("").is_none());
        assert!(parse_active_dns_output("   \n  ").is_none());
    }
}
