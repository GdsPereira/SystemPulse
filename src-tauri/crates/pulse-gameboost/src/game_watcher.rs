use crate::whitelist::is_protected_process;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
};

#[derive(Debug, Clone)]
pub struct RawProcInfo {
    pub pid: u32,
    pub exe_name: String,
    pub exe_path: Option<String>,
}

pub const KNOWN_GAME_EXES: &[&str] = &[
    "cs2.exe",
    "csgo.exe",
    "valorant-win64-shipping.exe",
    "valorant.exe",
    "league of legends.exe",
    "dota2.exe",
    "r5apex.exe",
    "r5apex_dx12.exe",
    "fortniteclient-win64-shipping.exe",
    "cod.exe",
    "modernwarfare.exe",
    "blackops6.exe",
    "overwatch.exe",
    "tslgame.exe",
    "rainbowsix.exe",
    "rainbowsix_vulkan.exe",
    "rocketleague.exe",
    "gta5.exe",
    "gta5_enhanced.exe",
    "rdr2.exe",
    "cyberpunk2077.exe",
    "eldenring.exe",
    "bg3.exe",
    "bg3_dx11.exe",
    "helldivers2.exe",
    "rustclient.exe",
    "escapefromtarkov.exe",
    "dayz_x64.exe",
    "deadbydaylight-win64-shipping.exe",
    "marvel-win64-shipping.exe",
    "deadlock.exe",
    "project8.exe",
    "fc24.exe",
    "fc25.exe",
    "fc26.exe",
    "destiny2.exe",
    "warframe.x64.exe",
    "pathofexile.exe",
    "pathofexile_x64.exe",
    "pathofexilesteam.exe",
    "diablo iv.exe",
    "wow.exe",
    "wowclassic.exe",
    "ffxiv_dx11.exe",
    "genshinimpact.exe",
    "starrail.exe",
    "zenlesszonezero.exe",
    "client-win64-shipping.exe",
    "palworld-win64-shipping.exe",
    "valheim.exe",
    "terraria.exe",
    "minecraft.windows.exe",
    "fivem_gtaprocess.exe",
    "bf2042.exe",
    "bfv.exe",
    "bf1.exe",
    "haloinfinite.exe",
    "forzahorizon5.exe",
    "f1_24.exe",
    "assettocorsa.exe",
    "ac2-win64-shipping.exe",
    "iracingsim64dx11.exe",
    "squadgame.exe",
    "hll-win64-shipping.exe",
    "readyornot-win64-shipping.exe",
    "huntgame.exe",
    "thefinals.exe",
    "discovery.exe",
    "deltaforceclient-win64-shipping.exe",
    "arena_breakout_infinite.exe",
    "monsterhunterwilds.exe",
    "witcher3.exe",
    "hogwartslegacy.exe",
    "starfield.exe",
    "stalker2-win64-shipping.exe",
    "b1-win64-shipping.exe",
    "tf_win64.exe",
    "left4dead2.exe",
    "hl2.exe",
    "portal2.exe",
    "gmod.exe",
    "robloxplayerbeta.exe",
    "eurotrucks2.exe",
    "amtrucks.exe",
    "beamng.drive.x64.exe",
    "arma3_x64.exe",
    "worldoftanks.exe",
    "aces.exe",
    "lostark.exe",
    "newworld.exe",
    "blackdesert64.exe",
    "albion-online.exe",
    "brawlhalla.exe",
    "streetfighter6.exe",
    "tekken 8.exe",
    "mk12.exe",
    "nba2k25.exe",
];

const KNOWN_GAME_PATHS: &[&str] = &[
    r"\steamapps\common\",
    r"\epic games\",
    r"\riot games\",
    r"\battle.net\",
    r"\xboxgames\",
    r"\ea games\",
    r"\ubisoft game launcher\games\",
    r"\gog galaxy\games\",
];

const EXCLUDED_LAUNCHER_HELPERS: &[&str] = &[
    "steam.exe",
    "steamwebhelper.exe",
    "steamservice.exe",
    "gameoverlayui.exe",
    "gameoverlayui64.exe",
    "epicgameslauncher.exe",
    "epicwebhelper.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "riotclientuxrender.exe",
    "riotclientcrashhandler.exe",
    "battle.net.exe",
    "agent.exe",
    "ubisoftconnect.exe",
    "upc.exe",
    "uplaywebcore.exe",
    "eadesktop.exe",
    "eabackgroundservice.exe",
    "crashhandler.exe",
    "crashhandler64.exe",
    "unitycrashhandler64.exe",
    "unrealcefsubp.exe",
    "cefsharp.browsersubprocess.exe",
];

const EXCLUDED_BROWSERS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "opera_gx.exe",
    "vivaldi.exe",
    "arc.exe",
    "code.exe",
    "windowsterminal.exe",
    "powershell.exe",
    "pwsh.exe",
    "cmd.exe",
    "explorer.exe",
];

pub fn is_known_game_exe(exe_name: &str) -> bool {
    let lower = exe_name.trim().to_ascii_lowercase();
    KNOWN_GAME_EXES.contains(&lower.as_str())
}

pub fn is_excluded_helper_or_browser(exe_name: &str) -> bool {
    let lower = exe_name.trim().to_ascii_lowercase();
    EXCLUDED_LAUNCHER_HELPERS.contains(&lower.as_str())
        || EXCLUDED_BROWSERS.contains(&lower.as_str())
}

pub fn is_game_install_path(exe_name: &str, exe_path: Option<&str>) -> bool {
    if is_excluded_helper_or_browser(exe_name) {
        return false;
    }
    if let Some(path) = exe_path {
        let lower_path = path.to_ascii_lowercase();
        return KNOWN_GAME_PATHS.iter().any(|p| lower_path.contains(p));
    }
    false
}

pub fn get_foreground_pid() -> Option<u32> {
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid > 4 {
            Some(pid)
        } else {
            None
        }
    }
}

fn is_foreground_fullscreen_or_borderless() -> Option<u32> {
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid <= 4 {
            return None;
        }

        if matches!(
            SHQueryUserNotificationState(),
            Ok(state) if state == QUNS_RUNNING_D3D_FULL_SCREEN
        ) {
            return Some(pid);
        }

        let mut win_rect = RECT::default();
        if GetWindowRect(hwnd, &mut win_rect).is_ok() {
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                let mon = mi.rcMonitor;
                let win_w = win_rect.right - win_rect.left;
                let win_h = win_rect.bottom - win_rect.top;
                let mon_w = mon.right - mon.left;
                let mon_h = mon.bottom - mon.top;
                if win_w >= mon_w.saturating_sub(4) && win_h >= mon_h.saturating_sub(4) {
                    return Some(pid);
                }
            }
        }
    }
    None
}

pub fn detect_active_game(
    processes: &[RawProcInfo],
    custom_games: &[String],
    manual_override: Option<&str>,
    self_pid: u32,
    user_whitelist: &[String],
) -> Option<(Option<u32>, String, Option<String>, bool)> {
    for proc_info in processes {
        if proc_info.pid <= 4 || proc_info.pid == self_pid {
            continue;
        }
        if custom_games
            .iter()
            .any(|g| g.trim().eq_ignore_ascii_case(&proc_info.exe_name))
        {
            return Some((
                Some(proc_info.pid),
                proc_info.exe_name.clone(),
                proc_info.exe_path.clone(),
                false,
            ));
        }
    }

    for proc_info in processes {
        if proc_info.pid <= 4 || proc_info.pid == self_pid {
            continue;
        }
        if is_known_game_exe(&proc_info.exe_name) {
            return Some((
                Some(proc_info.pid),
                proc_info.exe_name.clone(),
                proc_info.exe_path.clone(),
                false,
            ));
        }
    }

    for proc_info in processes {
        if proc_info.pid <= 4 || proc_info.pid == self_pid {
            continue;
        }
        if is_game_install_path(&proc_info.exe_name, proc_info.exe_path.as_deref()) {
            return Some((
                Some(proc_info.pid),
                proc_info.exe_name.clone(),
                proc_info.exe_path.clone(),
                false,
            ));
        }
    }

    if let Some(fg_pid) = is_foreground_fullscreen_or_borderless() {
        if let Some(proc_info) = processes.iter().find(|p| p.pid == fg_pid) {
            if !is_excluded_helper_or_browser(&proc_info.exe_name)
                && !is_protected_process(
                    &proc_info.exe_name,
                    proc_info.exe_path.as_deref(),
                    proc_info.pid,
                    None,
                    None,
                    self_pid,
                    user_whitelist,
                    &[],
                )
            {
                return Some((
                    Some(proc_info.pid),
                    proc_info.exe_name.clone(),
                    proc_info.exe_path.clone(),
                    false,
                ));
            }
        }
    }

    if let Some(name) = manual_override {
        let label = if name.trim().is_empty() {
            "Modo Jogo Manual".to_string()
        } else {
            name.trim().to_string()
        };
        return Some((None, label, None, true));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::{detect_active_game, RawProcInfo};

    #[test]
    fn detects_steam_game_while_ignoring_launcher_helpers() {
        let procs = vec![
            RawProcInfo {
                pid: 1001,
                exe_name: "steamwebhelper.exe".into(),
                exe_path: Some(r"C:\Program Files (x86)\Steam\bin\cef\steamwebhelper.exe".into()),
            },
            RawProcInfo {
                pid: 1002,
                exe_name: "UnityCrashHandler64.exe".into(),
                exe_path: Some(r"C:\Program Files (x86)\Steam\steamapps\common\MyGame\UnityCrashHandler64.exe".into()),
            },
            RawProcInfo {
                pid: 1004,
                exe_name: "gameoverlayui64.exe".into(),
                exe_path: Some(r"C:\Program Files (x86)\Steam\gameoverlayui64.exe".into()),
            },
            RawProcInfo {
                pid: 1003,
                exe_name: "cs2.exe".into(),
                exe_path: Some(r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe".into()),
            },
        ];
        let detected = detect_active_game(&procs, &[], None, 9999, &["steam.exe".into()]).unwrap();
        assert_eq!(detected.0, Some(1003));
        assert_eq!(detected.1, "cs2.exe");
        assert!(!detected.3);
    }

    #[test]
    fn detects_cs2_even_without_exe_path_and_when_manual_override_is_active() {
        let procs = vec![RawProcInfo {
            pid: 17028,
            exe_name: "cs2.exe".into(),
            exe_path: None,
        }];
        let detected = detect_active_game(
            &procs,
            &[],
            Some("Modo Jogo Manual"),
            9999,
            &["steam.exe".into()],
        )
        .unwrap();
        assert_eq!(detected.0, Some(17028));
        assert_eq!(detected.1, "cs2.exe");
        assert!(!detected.3);
    }
}
