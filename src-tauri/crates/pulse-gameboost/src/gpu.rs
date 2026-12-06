use crate::models::GpuTelemetry;
use pulse_common::{hidden_command, to_wide_null};
use pulse_safety::snapshot::SnapshotManager;
use std::collections::HashMap;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE,
    REG_SZ,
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

pub fn is_hags_enabled() -> bool {
    let subkey = w!(r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers");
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
            w!("HwSchMode"),
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            return val == 2;
        }
    }
    false
}

pub fn is_windows_game_mode_enabled() -> bool {
    let subkey = w!(r"Software\Microsoft\GameBar");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &mut hkey).is_err() {
            return true;
        }
        let _guard = SafeHKey(hkey);
        let mut val: u32 = 1;
        let mut size = std::mem::size_of::<u32>() as u32;
        if RegQueryValueExW(
            hkey,
            w!("AllowAutoGameMode"),
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            return val != 0;
        }
    }
    true
}

pub fn parse_nvidia_smi_gpu_csv(line: &str) -> Option<GpuTelemetry> {
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 5 {
        return None;
    }
    let name = parts[0].to_string();
    let utilization_pct = parts[1].parse::<f32>().unwrap_or(0.0);
    let temperature_c = parts[2].parse::<f32>().unwrap_or(0.0);
    let vram_used_mb = parts[3].parse::<f64>().unwrap_or(0.0);
    let vram_total_mb = parts[4].parse::<f64>().unwrap_or(0.0);
    let vram_used_pct = if vram_total_mb > 0.0 {
        ((vram_used_mb / vram_total_mb) * 100.0) as f32
    } else {
        0.0
    };
    let power_watts = parts.get(5).and_then(|s| s.parse::<f32>().ok());
    let clock_mhz = parts.get(6).and_then(|s| s.parse::<u32>().ok());

    Some(GpuTelemetry {
        available: true,
        name,
        utilization_pct,
        temperature_c,
        vram_used_mb,
        vram_total_mb,
        vram_used_pct,
        power_watts,
        clock_mhz,
        hags_enabled: false,
        game_mode_enabled: true,
        gpu_hogs_count: 0,
    })
}

pub fn parse_nvidia_smi_pmon(output: &str) -> HashMap<u32, (f32, f64)> {
    let mut map: HashMap<u32, (f32, f64)> = HashMap::new();
    let mut pid_col: Option<usize> = None;
    let mut sm_col: Option<usize> = None;
    let mut fb_col: Option<usize> = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            if trimmed.contains("pid") {
                let cols: Vec<&str> = trimmed.trim_start_matches('#').split_whitespace().collect();
                for (i, c) in cols.iter().enumerate() {
                    match *c {
                        "pid" => pid_col = Some(i),
                        "sm" => sm_col = Some(i),
                        "fb" => fb_col = Some(i),
                        _ => {}
                    }
                }
            }
            continue;
        }

        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        let pid_idx = pid_col.unwrap_or(1);
        let sm_idx = sm_col.unwrap_or(3);
        let fb_idx = fb_col.unwrap_or(9);

        if let Some(pid) = tokens.get(pid_idx).and_then(|s| s.parse::<u32>().ok()) {
            let sm = tokens
                .get(sm_idx)
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(0.0);
            let fb = tokens
                .get(fb_idx)
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);
            let entry = map.entry(pid).or_insert((0.0, 0.0));
            entry.0 = entry.0.max(sm);
            entry.1 = entry.1.max(fb);
        }
    }

    map
}

pub fn query_gpu_snapshot() -> (GpuTelemetry, HashMap<u32, (f32, f64)>) {
    let hags = is_hags_enabled();
    let game_mode = is_windows_game_mode_enabled();

    let mut telemetry = GpuTelemetry {
        hags_enabled: hags,
        game_mode_enabled: game_mode,
        ..Default::default()
    };

    if let Ok(out) = hidden_command("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total,power.draw,clocks.gr",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(first_line) = text.lines().find(|l| !l.trim().is_empty()) {
                if let Some(mut parsed) = parse_nvidia_smi_gpu_csv(first_line) {
                    parsed.hags_enabled = hags;
                    parsed.game_mode_enabled = game_mode;
                    telemetry = parsed;
                }
            }
        }
    }

    let mut proc_gpu: HashMap<u32, (f32, f64)> = HashMap::new();
    if telemetry.available {
        if let Ok(out) = hidden_command("nvidia-smi")
            .args(["pmon", "-c", "1", "-s", "um"])
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                proc_gpu = parse_nvidia_smi_pmon(&text);
                telemetry.gpu_hogs_count = proc_gpu
                    .values()
                    .filter(|&&(sm, fb)| sm >= 3.0 || fb >= 50.0)
                    .count();
            }
        }
    }

    (telemetry, proc_gpu)
}

fn read_user_gpu_pref_value(hkey: HKEY, exe_wide: &[u16]) -> Option<String> {
    unsafe {
        let mut size: u32 = 0;
        if RegQueryValueExW(
            hkey,
            PCWSTR(exe_wide.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
        .is_err()
            || size == 0
        {
            return None;
        }
        let mut buf = vec![0u16; (size as usize + 1) / 2];
        if RegQueryValueExW(
            hkey,
            PCWSTR(exe_wide.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            let trimmed_len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            return Some(String::from_utf16_lossy(&buf[..trimmed_len]));
        }
    }
    None
}

pub fn set_app_gpu_preference(
    exe_path: &str,
    preference: u32,
    snapshot: &mut SnapshotManager,
) -> Result<String, String> {
    let clean = exe_path.trim();
    if clean.is_empty() || !clean.contains('\\') {
        return Err("Caminho completo do executável indisponível para definir GPU.".into());
    }
    if preference != 1 && preference != 2 {
        return Err("Preferência de GPU inválida (use 1 = iGPU ou 2 = dGPU).".into());
    }

    let subkey = w!(r"Software\Microsoft\DirectX\UserGpuPreferences");
    let exe_wide = to_wide_null(clean);
    let val_str = format!("GpuPreference={preference};");
    let val_wide = to_wide_null(&val_str);

    unsafe {
        let mut hkey = HKEY::default();
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_READ | KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .map_err(|e| format!("Falha ao abrir UserGpuPreferences: {e}"))?;
        let _guard = SafeHKey(hkey);

        let previous = read_user_gpu_pref_value(hkey, &exe_wide);
        snapshot.record_gpu_preference_if_unset(clean.to_string(), previous);

        let bytes =
            std::slice::from_raw_parts(val_wide.as_ptr() as *const u8, val_wide.len() * 2);
        RegSetValueExW(
            hkey,
            PCWSTR(exe_wide.as_ptr()),
            0,
            REG_SZ,
            Some(bytes),
        )
        .ok()
        .map_err(|e| format!("Falha ao gravar preferência de GPU: {e}"))?;
    }

    let label = if preference == 2 {
        "GPU Dedicada (Alto Desempenho)"
    } else {
        "GPU Integrada (Economia / iGPU)"
    };
    Ok(format!(
        "Preferência de GPU salva ({label}) para '{}'.",
        clean
    ))
}

pub fn restore_gpu_preferences(snapshot: &mut SnapshotManager) {
    if snapshot.state.original_gpu_preferences.is_empty() {
        return;
    }
    let entries: Vec<(String, Option<String>)> = snapshot
        .state
        .original_gpu_preferences
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let subkey = w!(r"Software\Microsoft\DirectX\UserGpuPreferences");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_WRITE, &mut hkey).is_ok() {
            let _guard = SafeHKey(hkey);
            for (exe_path, prev) in entries {
                let exe_wide = to_wide_null(&exe_path);
                match prev {
                    Some(val) => {
                        let val_wide = to_wide_null(&val);
                        let bytes = std::slice::from_raw_parts(
                            val_wide.as_ptr() as *const u8,
                            val_wide.len() * 2,
                        );
                        let _ = RegSetValueExW(
                            hkey,
                            PCWSTR(exe_wide.as_ptr()),
                            0,
                            REG_SZ,
                            Some(bytes),
                        );
                    }
                    None => {
                        let _ = RegDeleteValueW(hkey, PCWSTR(exe_wide.as_ptr()));
                    }
                }
            }
        }
    }
    snapshot.clear_gpu_preferences();
}

#[cfg(test)]
mod tests {
    use super::{parse_nvidia_smi_gpu_csv, parse_nvidia_smi_pmon};

    #[test]
    fn parses_real_rtx3050_csv_output() {
        let line = "NVIDIA GeForce RTX 3050 6GB Laptop GPU, 3, 40.50, 491, 6144, 10.49, 1432";
        let g = parse_nvidia_smi_gpu_csv(line).unwrap();
        assert!(g.available);
        assert_eq!(g.name, "NVIDIA GeForce RTX 3050 6GB Laptop GPU");
        assert!((g.vram_total_mb - 6144.0).abs() < 1e-4);
    }

    #[test]
    fn parses_nvidia_smi_pmon_with_dynamic_columns() {
        let out = "\
# gpu         pid   type     sm    mem    enc    dec    jpg    ofa     fb   ccpm    command
# Idx           #    C/G      %      %      %      %      %      %     MB     MB    name
    0        6160   C+G      5      0      -      -      -      -    240      0    chrome.exe
";
        let map = parse_nvidia_smi_pmon(out);
        assert_eq!(map.get(&6160), Some(&(5.0, 240.0)));
    }
}
