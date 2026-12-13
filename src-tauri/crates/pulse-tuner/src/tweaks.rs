use pulse_common::{decode_windows_output, hidden_command, is_elevated, to_wide_null};
use pulse_safety::reg_backup::RegBackupManager;
use serde::{Deserialize, Serialize};
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
};

struct SafeHKey(HKEY);
impl Drop for SafeHKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemTweakItem {
    pub id: String,
    pub category: String,
    pub title: String,
    pub description: String,
    pub enabled: bool,
    pub requires_admin: bool,
    pub requires_reboot: bool,
    pub detail_badge: Option<String>,
}

fn read_dword(root: HKEY, subkey: &str, name: &str) -> Option<u32> {
    let wsub = to_wide_null(subkey);
    let wname = to_wide_null(name);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, PCWSTR(wsub.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let _guard = SafeHKey(hkey);
        let mut val = 0u32;
        let mut size = 4u32;
        if RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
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
    }
}

fn write_dword(root: HKEY, subkey: &str, name: &str, value: u32) -> Result<(), String> {
    let wsub = to_wide_null(subkey);
    let wname = to_wide_null(name);
    unsafe {
        let mut hkey = HKEY::default();
        RegCreateKeyExW(
            root,
            PCWSTR(wsub.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .map_err(|e| format!("Falha ao abrir chave '{subkey}': {e}"))?;
        let _guard = SafeHKey(hkey);
        let bytes = std::slice::from_raw_parts(&value as *const u32 as *const u8, 4);
        RegSetValueExW(hkey, PCWSTR(wname.as_ptr()), 0, REG_DWORD, Some(bytes))
            .ok()
            .map_err(|e| format!("Falha ao gravar valor '{name}': {e}"))?;
    }
    Ok(())
}

const POWER_GUID_BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
const POWER_GUID_HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const POWER_GUID_ULTIMATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

const ULTIMATE_NAME_HINTS: &[&str] = &[
    "ultimate performance",
    "desempenho máximo",
    "desempenho maximo",
];
const HIGH_NAME_HINTS: &[&str] = &["high performance", "alto desempenho"];

fn is_guid(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() == 36
        && [8, 13, 18, 23].iter().all(|&i| bytes[i] == b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| [8, 13, 18, 23].contains(&i) || b.is_ascii_hexdigit())
}

fn extract_guid(text: &str) -> Option<String> {
    for token in text.split(|c: char| !c.is_ascii_hexdigit() && c != '-') {
        if is_guid(token) {
            return Some(token.to_ascii_lowercase());
        }
    }
    None
}

fn find_scheme_guid_in_list(
    list_output: &str,
    template_guid: &str,
    name_hints: &[&str],
) -> Option<String> {
    let mut name_match: Option<String> = None;
    for line in list_output.lines() {
        let Some(guid) = extract_guid(line) else {
            continue;
        };
        if guid.eq_ignore_ascii_case(template_guid) {
            return Some(guid);
        }
        if name_match.is_none() {
            let lower = line.to_ascii_lowercase();
            if name_hints.iter().any(|hint| lower.contains(hint)) {
                name_match = Some(guid);
            }
        }
    }
    name_match
}

fn parse_duplicatescheme_guid(stdout: &str) -> Option<String> {
    stdout.lines().find_map(extract_guid)
}

fn ensure_and_activate_power_scheme(
    template_guid: &str,
    name_hints: &[&str],
) -> Result<String, String> {
    let existing = hidden_command("powercfg")
        .arg("/list")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let text = decode_windows_output(&o.stdout);
            find_scheme_guid_in_list(&text, template_guid, name_hints)
        });

    let target_guid = if let Some(guid) = existing {
        guid
    } else {
        let dup = hidden_command("powercfg")
            .args(["-duplicatescheme", template_guid])
            .output()
            .map_err(|e| format!("Falha ao executar powercfg -duplicatescheme: {e}"))?;
        if !dup.status.success() {
            let err = decode_windows_output(&dup.stderr);
            let out = decode_windows_output(&dup.stdout);
            return Err(format!(
                "powercfg -duplicatescheme falhou: {} {}",
                out.trim(),
                err.trim()
            ));
        }
        let stdout = decode_windows_output(&dup.stdout);
        parse_duplicatescheme_guid(&stdout).ok_or_else(|| {
            format!(
                "Não foi possível extrair o novo GUID de powercfg -duplicatescheme: {}",
                stdout.trim()
            )
        })?
    };

    let act = hidden_command("powercfg")
        .args(["/setactive", &target_guid])
        .output()
        .map_err(|e| format!("Falha ao executar powercfg /setactive: {e}"))?;
    if act.status.success() {
        Ok(target_guid)
    } else {
        let err = decode_windows_output(&act.stderr);
        let out = decode_windows_output(&act.stdout);
        Err(format!(
            "powercfg /setactive {target_guid} falhou: {} {}",
            out.trim(),
            err.trim()
        ))
    }
}

fn is_high_or_ultimate_power_plan() -> (bool, String) {
    let Ok(out) = hidden_command("powercfg").arg("/getactivescheme").output() else {
        return (false, "Desconhecido".into());
    };
    let text = decode_windows_output(&out.stdout);
    let lower = text.to_ascii_lowercase();
    let is_high = lower.contains(POWER_GUID_HIGH)
        || lower.contains(POWER_GUID_ULTIMATE)
        || ULTIMATE_NAME_HINTS.iter().any(|h| lower.contains(h))
        || HIGH_NAME_HINTS.iter().any(|h| lower.contains(h));
    let label = text.trim().to_string();
    (is_high, label)
}

fn is_net_already_stopped(exit_code: Option<i32>, combined_output: &str) -> bool {
    let lower = combined_output.to_ascii_lowercase();
    exit_code == Some(2)
        && (lower.contains("3521")
            || lower.contains("not started")
            || lower.contains("não foi iniciado")
            || lower.contains("nao foi iniciado"))
}

fn is_net_already_started(exit_code: Option<i32>, combined_output: &str) -> bool {
    let lower = combined_output.to_ascii_lowercase();
    exit_code == Some(2)
        && (lower.contains("2182")
            || lower.contains("already been started")
            || lower.contains("já foi iniciado")
            || lower.contains("ja foi iniciado"))
}

fn format_cmd_error(cmd: &str, out: &std::process::Output) -> String {
    let stdout = decode_windows_output(&out.stdout);
    let stderr = decode_windows_output(&out.stderr);
    let code = out
        .status
        .code()
        .map(|c| c.to_string())
        .unwrap_or_else(|| "desconhecido".into());
    format!(
        "Comando '{cmd}' falhou (código {code}): {} {}",
        stdout.trim(),
        stderr.trim()
    )
    .trim()
    .to_string()
}

fn is_service_disabled_or_stopped(svc: &str) -> bool {
    let Ok(out) = hidden_command("sc").args(["qc", svc]).output() else {
        return false;
    };
    let text = decode_windows_output(&out.stdout).to_ascii_uppercase();
    text.contains("DISABLED") || text.contains("4   DISABLED")
}

pub fn list_system_tweaks() -> Vec<SystemTweakItem> {
    let (power_high, _) = is_high_or_ultimate_power_plan();

    let hags = read_dword(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
        "HwSchMode",
    ) == Some(2);

    let game_mode = read_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\GameBar",
        "AllowAutoGameMode",
    )
    .map(|v| v != 0)
    .unwrap_or(true);

    let adv_off = read_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo",
        "Enabled",
    ) == Some(0);

    let hiber_exists = Path::new(r"C:\hiberfil.sys").exists();
    let hiber_gb = std::fs::metadata(r"C:\hiberfil.sys")
        .map(|m| m.len() as f64 / 1_073_741_824.0)
        .unwrap_or(0.0);

    let sysmain_disabled = is_service_disabled_or_stopped("SysMain");

    let mmcss_unthrottled = read_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile",
        "NetworkThrottlingIndex",
    ) == Some(0xffff_ffff);

    vec![
        SystemTweakItem {
            id: "power_plan_high".into(),
            category: "Energia & CPU".into(),
            title: "Plano de Energia Alto Desempenho / Ultimate".into(),
            description: "Evita parking agressivo de núcleos e reduz latência de clock em jogos/carga pesada.".into(),
            enabled: power_high,
            requires_admin: false,
            requires_reboot: false,
            detail_badge: Some(if power_high { "Alto/Ultimate".into() } else { "Equilibrado".into() }),
        },
        SystemTweakItem {
            id: "hags".into(),
            category: "GPU & Latência".into(),
            title: "Agendamento de GPU Acelerado por Hardware (HAGS)".into(),
            description: "Delega filas de renderização para o processador da GPU (necessário para DLSS 3 Frame Gen).".into(),
            enabled: hags,
            requires_admin: true,
            requires_reboot: true,
            detail_badge: None,
        },
        SystemTweakItem {
            id: "windows_game_mode".into(),
            category: "GPU & Latência".into(),
            title: "Modo de Jogo Nativo do Windows".into(),
            description: "Prioriza entrega de frames e suprime notificações/updates durante jogos em tela cheia.".into(),
            enabled: game_mode,
            requires_admin: false,
            requires_reboot: false,
            detail_badge: None,
        },
        SystemTweakItem {
            id: "privacy_telemetry_safe".into(),
            category: "Privacidade Segura".into(),
            title: "Reduzir ID de Anúncios e Sugestões do Menu Iniciar".into(),
            description: "Desativa rastreamento de publicidade e anúncios na UI do Windows sem quebrar Update ou Store.".into(),
            enabled: adv_off,
            requires_admin: false,
            requires_reboot: false,
            detail_badge: None,
        },
        SystemTweakItem {
            id: "hibernation_off".into(),
            category: "SSD & Espaço".into(),
            title: "Desativar Hibernação (Liberar hiberfil.sys)".into(),
            description: "Remove o arquivo de hibernação do SSD (atenção: também desativa Fast Startup no boot).".into(),
            enabled: !hiber_exists,
            requires_admin: true,
            requires_reboot: false,
            detail_badge: if hiber_exists && hiber_gb > 0.1 {
                Some(format!("{hiber_gb:.1} GB ocupados"))
            } else {
                Some("Liberado".into())
            },
        },
        SystemTweakItem {
            id: "sysmain_off".into(),
            category: "SSD & Espaço".into(),
            title: "Desativar SysMain (Superfetch) em SSD NVMe".into(),
            description: "Útil se o SysMain causar picos de leitura em segundo plano; mantenha desmarcado em HDDs mecânicos.".into(),
            enabled: sysmain_disabled,
            requires_admin: true,
            requires_reboot: false,
            detail_badge: None,
        },
        SystemTweakItem {
            id: "mmcss_unthrottle".into(),
            category: "Rede".into(),
            title: "MMCSS Network Unthrottle (Sem Limite Multimídia)".into(),
            description: "Remove o limite padrão de 10 pacotes/ms quando há áudio/vídeo multimídia ativo.".into(),
            enabled: mmcss_unthrottled,
            requires_admin: true,
            requires_reboot: false,
            detail_badge: None,
        },
    ]
}

pub fn apply_system_tweak(
    id: &str,
    enable: bool,
    app_data_dir: &Path,
) -> Result<String, String> {
    let reg_mgr = RegBackupManager::new(app_data_dir);
    match id {
        "power_plan_high" => {
            if enable {
                if ensure_and_activate_power_scheme(POWER_GUID_ULTIMATE, ULTIMATE_NAME_HINTS)
                    .is_ok()
                {
                    Ok("Plano Ultimate Performance ativado.".into())
                } else {
                    ensure_and_activate_power_scheme(POWER_GUID_HIGH, HIGH_NAME_HINTS)?;
                    Ok("Plano Alto Desempenho ativado.".into())
                }
            } else {
                let out = hidden_command("powercfg")
                    .args(["/setactive", POWER_GUID_BALANCED])
                    .output()
                    .map_err(|e| format!("Falha ao executar powercfg /setactive: {e}"))?;
                if out.status.success() {
                    Ok("Plano de energia restaurado para Equilibrado.".into())
                } else {
                    Err(format_cmd_error("powercfg /setactive", &out))
                }
            }
        }
        "hags" => {
            if !is_elevated() {
                return Err("Alterar HAGS requer privilégios de Administrador.".into());
            }
            let key = r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
            let _ = reg_mgr.export_key(key, "HAGS_Backup");
            write_dword(
                HKEY_LOCAL_MACHINE,
                r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
                "HwSchMode",
                if enable { 2 } else { 1 },
            )?;
            Ok(format!(
                "HAGS {} (reinicie o PC para aplicar no driver de vídeo).",
                if enable { "ativado" } else { "desativado" }
            ))
        }
        "windows_game_mode" => {
            write_dword(
                HKEY_CURRENT_USER,
                r"Software\Microsoft\GameBar",
                "AllowAutoGameMode",
                if enable { 1 } else { 0 },
            )?;
            Ok(format!(
                "Modo de Jogo do Windows {}.",
                if enable { "ativado" } else { "desativado" }
            ))
        }
        "privacy_telemetry_safe" => {
            let _ = reg_mgr.export_key(
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo",
                "Privacy_Ads",
            );
            write_dword(
                HKEY_CURRENT_USER,
                r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo",
                "Enabled",
                if enable { 0 } else { 1 },
            )?;
            let _ = write_dword(
                HKEY_CURRENT_USER,
                r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                "SubscribedContent-338388Enabled",
                if enable { 0 } else { 1 },
            );
            Ok(if enable {
                "ID de anúncios e sugestões no Menu Iniciar desativados."
            } else {
                "Preferências de privacidade restauradas ao padrão Windows."
            }
            .into())
        }
        "hibernation_off" => {
            if !is_elevated() {
                return Err("Gerenciar Hibernação requer privilégios de Administrador.".into());
            }
            let arg = if enable { "off" } else { "on" };
            let out = hidden_command("powercfg")
                .args(["/h", arg])
                .output()
                .map_err(|e| format!("Falha ao executar powercfg /h: {e}"))?;
            if out.status.success() {
                Ok(if enable {
                    "Hibernação desativada e hiberfil.sys removido."
                } else {
                    "Hibernação reativada."
                }
                .into())
            } else {
                Err(decode_windows_output(&out.stderr))
            }
        }
        "sysmain_off" => {
            if !is_elevated() {
                return Err("Alterar serviço SysMain requer privilégios de Administrador.".into());
            }
            if enable {
                let stop_out = hidden_command("net")
                    .args(["stop", "SysMain", "/y"])
                    .output()
                    .map_err(|e| format!("Falha ao executar net stop SysMain: {e}"))?;
                if !stop_out.status.success() {
                    let combined = format!(
                        "{} {}",
                        decode_windows_output(&stop_out.stdout),
                        decode_windows_output(&stop_out.stderr)
                    );
                    if !is_net_already_stopped(stop_out.status.code(), &combined) {
                        return Err(format_cmd_error("net stop SysMain", &stop_out));
                    }
                }

                let sc_out = hidden_command("sc")
                    .args(["config", "SysMain", "start=", "disabled"])
                    .output()
                    .map_err(|e| format!("Falha ao executar sc config SysMain: {e}"))?;
                if !sc_out.status.success() {
                    return Err(format_cmd_error("sc config SysMain start= disabled", &sc_out));
                }
                Ok("Serviço SysMain parado e desativado.".into())
            } else {
                let sc_out = hidden_command("sc")
                    .args(["config", "SysMain", "start=", "auto"])
                    .output()
                    .map_err(|e| format!("Falha ao executar sc config SysMain: {e}"))?;
                if !sc_out.status.success() {
                    return Err(format_cmd_error("sc config SysMain start= auto", &sc_out));
                }

                let start_out = hidden_command("net")
                    .args(["start", "SysMain"])
                    .output()
                    .map_err(|e| format!("Falha ao executar net start SysMain: {e}"))?;
                if !start_out.status.success() {
                    let combined = format!(
                        "{} {}",
                        decode_windows_output(&start_out.stdout),
                        decode_windows_output(&start_out.stderr)
                    );
                    if !is_net_already_started(start_out.status.code(), &combined) {
                        return Err(format_cmd_error("net start SysMain", &start_out));
                    }
                }
                Ok("Serviço SysMain restaurado para Inicialização Automática.".into())
            }
        }
        "mmcss_unthrottle" => {
            if !is_elevated() {
                return Err("Alterar MMCSS requer privilégios de Administrador.".into());
            }
            let sub = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
            let _ = reg_mgr.export_key(&format!(r"HKLM\{sub}"), "MMCSS_Backup");
            write_dword(
                HKEY_LOCAL_MACHINE,
                sub,
                "NetworkThrottlingIndex",
                if enable { 0xffff_ffff } else { 10 },
            )?;
            write_dword(
                HKEY_LOCAL_MACHINE,
                sub,
                "SystemResponsiveness",
                if enable { 10 } else { 20 },
            )?;
            Ok(if enable {
                "MMCSS Network Unthrottle aplicado."
            } else {
                "MMCSS restaurado ao padrão Windows (10 / 20%)."
            }
            .into())
        }
        _ => Err(format!("Tweak desconhecido: {id}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_existing_ultimate_scheme_in_powercfg_list_en_and_pt() {
        let list_en = "\
Existing Power Schemes (* Active)
-----------------------------------
Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced) *
Power Scheme GUID: a1b2c3d4-e5f6-7890-abcd-ef1234567890  (Ultimate Performance)
";
        assert_eq!(
            find_scheme_guid_in_list(list_en, POWER_GUID_ULTIMATE, ULTIMATE_NAME_HINTS).as_deref(),
            Some("a1b2c3d4-e5f6-7890-abcd-ef1234567890")
        );

        let list_pt = "\
Esquemas de Energia Existentes (* Ativo)
-----------------------------------
GUID do Esquema de Energia: 381b4222-f694-41f0-9685-ff5bb260df2e  (Equilibrado) *
GUID do Esquema de Energia: deadbeef-1111-2222-3333-444455556666  (Desempenho Máximo)
";
        assert_eq!(
            find_scheme_guid_in_list(list_pt, POWER_GUID_ULTIMATE, ULTIMATE_NAME_HINTS).as_deref(),
            Some("deadbeef-1111-2222-3333-444455556666")
        );
    }

    #[test]
    fn find_existing_scheme_prefers_template_guid_and_handles_absent() {
        let list_with_template = "\
Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced) *
Power Scheme GUID: e9a42b02-d5df-448d-aa00-03f14749eb61  (Custom Name)
";
        assert_eq!(
            find_scheme_guid_in_list(list_with_template, POWER_GUID_ULTIMATE, ULTIMATE_NAME_HINTS)
                .as_deref(),
            Some(POWER_GUID_ULTIMATE)
        );

        let list_balanced_only = "\
Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced) *
";
        assert_eq!(
            find_scheme_guid_in_list(list_balanced_only, POWER_GUID_ULTIMATE, ULTIMATE_NAME_HINTS),
            None
        );
    }

    #[test]
    fn parse_duplicatescheme_guid_extracts_new_guid() {
        let out_en =
            "Power Scheme GUID: 12345678-90ab-cdef-1234-567890abcdef  (Ultimate Performance)\r\n";
        assert_eq!(
            parse_duplicatescheme_guid(out_en).as_deref(),
            Some("12345678-90ab-cdef-1234-567890abcdef")
        );

        let out_pt =
            "GUID do Esquema de Energia: ABCDEF01-2345-6789-ABCD-EF0123456789  (Desempenho Máximo)\n";
        assert_eq!(
            parse_duplicatescheme_guid(out_pt).as_deref(),
            Some("abcdef01-2345-6789-abcd-ef0123456789")
        );

        assert_eq!(
            parse_duplicatescheme_guid("Unable to create a new power scheme"),
            None
        );
    }

    #[test]
    fn net_service_already_stopped_and_started_detection() {
        assert!(is_net_already_stopped(
            Some(2),
            "The SysMain service is not started.\nMore help is available by typing NET HELPMSG 3521."
        ));
        assert!(!is_net_already_stopped(Some(5), "System error 5 has occurred. Access is denied."));

        assert!(is_net_already_started(
            Some(2),
            "The requested service has already been started.\nNET HELPMSG 2182."
        ));
        assert!(!is_net_already_started(Some(2), "The service name is invalid."));
    }
}
