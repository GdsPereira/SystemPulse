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

pub fn get_protection_overview() -> ProtectionOverview {
    let script = "$ErrorActionPreference='Stop'; $mp=Get-MpComputerStatus; $fw=@(Get-NetFirewallProfile | Where-Object {$_.Enabled} | ForEach-Object {$_.Name}); $sig=$mp.AntivirusSignatureLastUpdated; $sigText=if($sig){$sig.ToString('o')}else{$null}; [pscustomobject]@{antivirus=$mp.AntivirusEnabled;realtime=$mp.RealTimeProtectionEnabled;signatures=$sigText;firewall=$fw} | ConvertTo-Json -Compress";
    match run_powershell(script, SECURITY_QUERY_TIMEOUT)
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).map_err(|e| e.to_string()))
    {
        Ok(value) => ProtectionOverview {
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
                        v.as_str().map(|item| vec![item.to_owned()]).unwrap_or_default()
                    }
                })
                .unwrap_or_default(),
            warning: None,
        },
        Err(error) => ProtectionOverview {
            available: false,
            antivirus_enabled: None,
            realtime_enabled: None,
            signatures_updated: None,
            firewall_profiles_enabled: Vec::new(),
            warning: Some(format!(
                "O estado do Defender não pôde ser lido (outro antivírus pode ser o provedor ativo): {error}"
            )),
        },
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
    serde_json::from_str::<NetworkCommunications>(&output).map_err(|error| {
        format!("Não foi possível interpretar a tabela de conexões do Windows: {error}")
    })
}

pub fn run_defender_maintenance(quick_scan: bool) -> Result<String, String> {
    let (script, timeout) = if quick_scan {
        (
            "Update-MpSignature; Start-MpScan -ScanType QuickScan; 'Atualização de assinaturas e verificação rápida solicitadas.'",
            DEFENDER_QUICK_SCAN_TIMEOUT,
        )
    } else {
        (
            "Update-MpSignature; 'Atualização de assinaturas solicitada.'",
            DEFENDER_UPDATE_TIMEOUT,
        )
    };
    run_powershell(script, timeout)
}
