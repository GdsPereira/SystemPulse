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

fn is_high_or_ultimate_power_plan() -> (bool, String) {
    let high = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
    let ult = "e9a42b02-d5df-448d-aa00-03f14749eb61";
    let Ok(out) = hidden_command("powercfg").arg("/getactivescheme").output() else {
        return (false, "Desconhecido".into());
    };
    let text = decode_windows_output(&out.stdout);
    let lower = text.to_ascii_lowercase();
    let is_high = lower.contains(high) || lower.contains(ult);
    let label = text.trim().to_string();
    (is_high, label)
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
            let balanced = "381b4222-f694-41f0-9685-ff5bb260df2e";
            let high = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
            let ult = "e9a42b02-d5df-448d-aa00-03f14749eb61";
            if enable {
                let _ = hidden_command("powercfg")
                    .args(["-duplicatescheme", ult])
                    .output();
                let res = hidden_command("powercfg").args(["/setactive", ult]).output();
                if matches!(res, Ok(o) if o.status.success()) {
                    Ok("Plano Ultimate Performance ativado.".into())
                } else {
                    let _ = hidden_command("powercfg")
                        .args(["-duplicatescheme", high])
                        .output();
                    let _ = hidden_command("powercfg").args(["/setactive", high]).output();
                    Ok("Plano Alto Desempenho ativado.".into())
                }
            } else {
                let _ = hidden_command("powercfg")
                    .args(["/setactive", balanced])
                    .output();
                Ok("Plano de energia restaurado para Equilibrado.".into())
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
                let _ = hidden_command("net").args(["stop", "SysMain", "/y"]).output();
                let _ = hidden_command("sc")
                    .args(["config", "SysMain", "start=", "disabled"])
                    .output();
                Ok("Serviço SysMain parado e desativado.".into())
            } else {
                let _ = hidden_command("sc")
                    .args(["config", "SysMain", "start=", "auto"])
                    .output();
                let _ = hidden_command("net").args(["start", "SysMain"]).output();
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
