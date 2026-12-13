use pulse_common::process::run_powershell_script;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const SECURITY_QUERY_TIMEOUT: Duration = Duration::from_secs(20);
const DEFENDER_UPDATE_TIMEOUT: Duration = Duration::from_secs(90);
const DEFENDER_QUICK_SCAN_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtectionOverview {
    pub available: bool,
    pub antivirus_enabled: Option<bool>,
    pub realtime_enabled: Option<bool>,
    pub signatures_updated: Option<String>,
    pub firewall_profiles_enabled: Vec<String>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TcpConnectionItem {
    pub pid: u32,
    pub process_name: String,
    pub local_address: String,
    pub local_port: u16,
    pub remote_address: String,
    pub remote_port: u16,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UdpEndpointItem {
    pub pid: u32,
    pub process_name: String,
    pub local_address: String,
    pub local_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkCommunications {
    pub tcp: Vec<TcpConnectionItem>,
    pub udp: Vec<UdpEndpointItem>,
}

fn run_powershell(script: &str, timeout: Duration) -> Result<String, String> {
    let output = run_powershell_script(script, &[], timeout)
        .map_err(|e| format!("Não foi possível consultar o Windows: {e}"))?;
    if output.timed_out {
        return Err("Tempo limite excedido ao consultar o Windows.".into());
    }
    if !output.success {
        let err = output.stderr.trim();
        let msg = if err.is_empty() {
            output.stdout.trim()
        } else {
            err
        };
        return Err(msg.to_owned());
    }
    Ok(output.stdout.trim().to_owned())
}

fn parse_protection_overview(raw: &str) -> Result<ProtectionOverview, String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    if !value.is_object() {
        return Err("Resposta de proteção não é um objeto JSON.".into());
    }
    Ok(ProtectionOverview {
        available: true,
        antivirus_enabled: value.get("antivirus").and_then(|v| v.as_bool()),
        realtime_enabled: value.get("realtime").and_then(|v| v.as_bool()),
        signatures_updated: value
            .get("signatures")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        firewall_profiles_enabled: value
            .get("firewall")
            .map(|v| {
                if let Some(items) = v.as_array() {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_owned))
                        .collect()
                } else {
                    v.as_str()
                        .map(|item| vec![item.to_owned()])
                        .unwrap_or_default()
                }
            })
            .unwrap_or_default(),
        warning: None,
    })
}

fn unavailable_protection_overview(error: &str) -> ProtectionOverview {
    ProtectionOverview {
        available: false,
        antivirus_enabled: None,
        realtime_enabled: None,
        signatures_updated: None,
        firewall_profiles_enabled: Vec::new(),
        warning: Some(format!(
            "O estado do Defender não pôde ser lido (outro antivírus pode ser o provedor ativo): {error}"
        )),
    }
}

fn parse_json_list_field<T>(value: &serde_json::Value, key: &str) -> Result<Vec<T>, String>
where
    T: serde::de::DeserializeOwned,
{
    match value.get(key) {
        None | Some(serde_json::Value::Null) => Ok(Vec::new()),
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .cloned()
            .map(serde_json::from_value)
            .collect::<Result<Vec<T>, _>>()
            .map_err(|e| e.to_string()),
        Some(obj @ serde_json::Value::Object(_)) => serde_json::from_value::<T>(obj.clone())
            .map(|item| vec![item])
            .map_err(|e| e.to_string()),
        Some(_) => Err(format!("campo '{key}' com formato inesperado")),
    }
}

fn parse_network_communications(raw: &str) -> Result<NetworkCommunications, String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|error| {
        format!("Não foi possível interpretar a tabela de conexões do Windows: {error}")
    })?;
    if !value.is_object() {
        return Err(
            "Não foi possível interpretar a tabela de conexões do Windows: objeto JSON esperado."
                .into(),
        );
    }
    let tcp = parse_json_list_field(&value, "tcp").map_err(|error| {
        format!("Não foi possível interpretar a tabela de conexões do Windows: {error}")
    })?;
    let udp = parse_json_list_field(&value, "udp").map_err(|error| {
        format!("Não foi possível interpretar a tabela de conexões do Windows: {error}")
    })?;
    Ok(NetworkCommunications { tcp, udp })
}

fn defender_maintenance_spec(quick_scan: bool) -> (&'static str, Duration) {
    if quick_scan {
        (
            "Update-MpSignature; Start-MpScan -ScanType QuickScan; 'Atualização de assinaturas e verificação rápida solicitadas.'",
            DEFENDER_QUICK_SCAN_TIMEOUT,
        )
    } else {
        (
            "Update-MpSignature; 'Atualização de assinaturas solicitada.'",
            DEFENDER_UPDATE_TIMEOUT,
        )
    }
}

pub fn get_protection_overview() -> ProtectionOverview {
    let script = "$ErrorActionPreference='Stop'; $mp=Get-MpComputerStatus; $fw=@(Get-NetFirewallProfile | Where-Object {$_.Enabled} | ForEach-Object {$_.Name}); $sig=$mp.AntivirusSignatureLastUpdated; $sigText=if($sig){$sig.ToString('o')}else{$null}; [pscustomobject]@{antivirus=$mp.AntivirusEnabled;realtime=$mp.RealTimeProtectionEnabled;signatures=$sigText;firewall=$fw} | ConvertTo-Json -Compress";
    match run_powershell(script, SECURITY_QUERY_TIMEOUT).and_then(|s| parse_protection_overview(&s))
    {
        Ok(overview) => overview,
        Err(error) => unavailable_protection_overview(&error),
    }
}

pub fn get_network_communications() -> Result<NetworkCommunications, String> {
    let script = r#"
$ErrorActionPreference='Stop'
$processNames=@{}
Get-Process -ErrorAction SilentlyContinue | ForEach-Object { $processNames[[int]$_.Id]=$_.ProcessName }
$activeStates=@('Established','SynSent','SynReceived','FinWait1','FinWait2','CloseWait','Closing','LastAck')
$tcp=@(Get-NetTCPConnection -ErrorAction Stop | Where-Object { $activeStates -contains $_.State.ToString() } | ForEach-Object {
  $ownerPid=[int]$_.OwningProcess
  $name=if($processNames.ContainsKey($ownerPid)){$processNames[$ownerPid]}else{'Processo não identificado'}
  [pscustomobject]@{pid=$ownerPid;process_name=$name;local_address=[string]$_.LocalAddress;local_port=[int]$_.LocalPort;remote_address=[string]$_.RemoteAddress;remote_port=[int]$_.RemotePort;state=$_.State.ToString()}
})
$udp=@(Get-NetUDPEndpoint -ErrorAction SilentlyContinue | ForEach-Object {
  $ownerPid=[int]$_.OwningProcess
  $name=if($processNames.ContainsKey($ownerPid)){$processNames[$ownerPid]}else{'Processo não identificado'}
  [pscustomobject]@{pid=$ownerPid;process_name=$name;local_address=[string]$_.LocalAddress;local_port=[int]$_.LocalPort}
})
[pscustomobject]@{tcp=$tcp;udp=$udp} | ConvertTo-Json -Depth 4 -Compress
"#;
    let output = run_powershell(script, SECURITY_QUERY_TIMEOUT)?;
    parse_network_communications(&output)
}

pub fn run_defender_maintenance(quick_scan: bool) -> Result<String, String> {
    let (script, timeout) = defender_maintenance_spec(quick_scan);
    run_powershell(script, timeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_protection_overview_handles_full_payload_with_firewall_array() {
        let raw = r#"{"antivirus":true,"realtime":true,"signatures":"2026-03-01T12:00:00.0000000-03:00","firewall":["Domain","Private","Public"]}"#;
        let overview = parse_protection_overview(raw).expect("valid protection JSON should parse");
        assert!(overview.available);
        assert_eq!(overview.antivirus_enabled, Some(true));
        assert_eq!(overview.realtime_enabled, Some(true));
        assert_eq!(
            overview.signatures_updated.as_deref(),
            Some("2026-03-01T12:00:00.0000000-03:00")
        );
        assert_eq!(
            overview.firewall_profiles_enabled,
            vec!["Domain", "Private", "Public"]
        );
        assert!(overview.warning.is_none());
    }

    #[test]
    fn parse_protection_overview_handles_single_firewall_string_and_null_fields() {
        let raw = r#"{"antivirus":true,"realtime":false,"signatures":null,"firewall":"Private"}"#;
        let overview = parse_protection_overview(raw)
            .expect("single-string firewall PowerShell quirk should parse");
        assert!(overview.available);
        assert_eq!(overview.antivirus_enabled, Some(true));
        assert_eq!(overview.realtime_enabled, Some(false));
        assert!(overview.signatures_updated.is_none());
        assert_eq!(overview.firewall_profiles_enabled, vec!["Private"]);

        let raw_null_fw = r#"{"antivirus":false,"realtime":false,"firewall":null}"#;
        let overview_null = parse_protection_overview(raw_null_fw).unwrap();
        assert!(overview_null.firewall_profiles_enabled.is_empty());
    }

    #[test]
    fn parse_protection_overview_rejects_malformed_json_and_builds_pt_br_warning() {
        assert!(parse_protection_overview("not json").is_err());
        assert!(parse_protection_overview("[]").is_err());

        let fallback = unavailable_protection_overview("Acesso negado ao provedor WMI");
        assert!(!fallback.available);
        assert!(fallback.antivirus_enabled.is_none());
        assert!(fallback.realtime_enabled.is_none());
        assert!(fallback.signatures_updated.is_none());
        assert!(fallback.firewall_profiles_enabled.is_empty());
        let warning = fallback.warning.expect("warning must be populated");
        assert!(warning.contains("O estado do Defender não pôde ser lido"));
        assert!(warning.contains("Acesso negado ao provedor WMI"));
    }

    #[test]
    fn parse_network_communications_handles_arrays_and_pt_br_process_names() {
        let raw = r#"{
            "tcp":[
                {"pid":4242,"process_name":"chrome","local_address":"192.168.1.10","local_port":51234,"remote_address":"142.250.79.46","remote_port":443,"state":"Established"},
                {"pid":9999,"process_name":"Processo não identificado","local_address":"::1","local_port":8080,"remote_address":"::1","remote_port":54321,"state":"CloseWait"}
            ],
            "udp":[
                {"pid":1234,"process_name":"svchost","local_address":"0.0.0.0","local_port":5353}
            ]
        }"#;
        let comms = parse_network_communications(raw).expect("valid network JSON should parse");
        assert_eq!(comms.tcp.len(), 2);
        assert_eq!(comms.tcp[0].process_name, "chrome");
        assert_eq!(comms.tcp[0].remote_port, 443);
        assert_eq!(comms.tcp[1].process_name, "Processo não identificado");
        assert_eq!(comms.tcp[1].local_address, "::1");
        assert_eq!(comms.udp.len(), 1);
        assert_eq!(comms.udp[0].local_port, 5353);
    }

    #[test]
    fn parse_network_communications_handles_single_object_powershell_quirk() {
        let raw = r#"{
            "tcp":{"pid":100,"process_name":"msedge","local_address":"10.0.0.5","local_port":50000,"remote_address":"1.1.1.1","remote_port":443,"state":"Established"},
            "udp":{"pid":200,"process_name":"dns","local_address":"0.0.0.0","local_port":53}
        }"#;
        let comms = parse_network_communications(raw)
            .expect("single-object tcp/udp PowerShell quirk should parse");
        assert_eq!(comms.tcp.len(), 1);
        assert_eq!(comms.tcp[0].pid, 100);
        assert_eq!(comms.udp.len(), 1);
        assert_eq!(comms.udp[0].pid, 200);
    }

    #[test]
    fn parse_network_communications_handles_null_and_empty_fields() {
        let comms = parse_network_communications(r#"{"tcp":null,"udp":[]}"#).unwrap();
        assert!(comms.tcp.is_empty());
        assert!(comms.udp.is_empty());

        let comms_empty = parse_network_communications("{}").unwrap();
        assert!(comms_empty.tcp.is_empty());
        assert!(comms_empty.udp.is_empty());
    }

    #[test]
    fn parse_network_communications_rejects_malformed_or_out_of_range_port() {
        let err = parse_network_communications("{broken").expect_err("broken JSON must fail");
        assert!(err.contains("Não foi possível interpretar a tabela de conexões do Windows"));

        let err_port = parse_network_communications(
            r#"{"tcp":[{"pid":1,"process_name":"a","local_address":"0.0.0.0","local_port":70000,"remote_address":"1.1.1.1","remote_port":80,"state":"Established"}],"udp":[]}"#,
        )
        .expect_err("port > u16::MAX must fail");
        assert!(err_port.contains("Não foi possível interpretar a tabela de conexões do Windows"));
    }

    #[test]
    fn defender_maintenance_spec_selects_expected_script_and_timeout() {
        let (sig_script, sig_timeout) = defender_maintenance_spec(false);
        assert!(sig_script.contains("Update-MpSignature"));
        assert!(!sig_script.contains("Start-MpScan"));
        assert_eq!(sig_timeout, DEFENDER_UPDATE_TIMEOUT);

        let (scan_script, scan_timeout) = defender_maintenance_spec(true);
        assert!(scan_script.contains("Update-MpSignature"));
        assert!(scan_script.contains("Start-MpScan -ScanType QuickScan"));
        assert_eq!(scan_timeout, DEFENDER_QUICK_SCAN_TIMEOUT);
    }
}
