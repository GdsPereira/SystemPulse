use crate::models::GpuTelemetry;
use pulse_common::{hidden_command, to_wide_null};
use pulse_safety::snapshot::SnapshotManager;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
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

pub const ACTIVE_DGPU_POLL_INTERVAL: Duration = Duration::from_secs(2);
pub const IDLE_DGPU_BASE_BACKOFF: Duration = Duration::from_secs(15);
pub const IDLE_DGPU_MAX_BACKOFF: Duration = Duration::from_secs(120);
pub const UNAVAILABLE_DGPU_BACKOFF: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DgpuPollContext {
    pub is_gaming: bool,
    pub ui_visible: bool,
}

pub fn idle_backoff_interval(idle_streak: u32, gpu_available: Option<bool>) -> Duration {
    if gpu_available == Some(false) {
        return UNAVAILABLE_DGPU_BACKOFF;
    }
    let shift = idle_streak.min(4);
    let secs = IDLE_DGPU_BASE_BACKOFF
        .as_secs()
        .saturating_mul(1u64 << shift);
    Duration::from_secs(secs.min(IDLE_DGPU_MAX_BACKOFF.as_secs()))
}

pub fn is_dgpu_idle(telemetry: &GpuTelemetry) -> bool {
    !telemetry.available || (telemetry.utilization_pct < 2.0 && telemetry.gpu_hogs_count == 0)
}

pub fn should_poll_dgpu(
    last_poll: Option<Instant>,
    now: Instant,
    ctx: DgpuPollContext,
    idle_streak: u32,
    gpu_available: Option<bool>,
) -> bool {
    let Some(prev) = last_poll else {
        return true;
    };
    let elapsed = now.saturating_duration_since(prev);
    if ctx.is_gaming {
        let min_interval = if gpu_available == Some(false) {
            UNAVAILABLE_DGPU_BACKOFF
        } else {
            ACTIVE_DGPU_POLL_INTERVAL
        };
        return elapsed >= min_interval;
    }
    if !ctx.ui_visible {
        // Minimized/tray idle: back off exponentially so Optimus dGPU can stay in D3cold.
        return elapsed >= idle_backoff_interval(idle_streak, gpu_available);
    }
    if idle_streak > 0 {
        elapsed >= idle_backoff_interval(idle_streak.saturating_sub(1), gpu_available)
    } else {
        elapsed >= ACTIVE_DGPU_POLL_INTERVAL
    }
}

#[derive(Debug, Clone)]
pub struct GpuPollGate {
    pub last_poll: Option<Instant>,
    pub idle_streak: u32,
    pub gpu_available: Option<bool>,
    pub context: DgpuPollContext,
    pub cached_telemetry: GpuTelemetry,
    pub cached_procs: HashMap<u32, (f32, f64)>,
}

impl Default for GpuPollGate {
    fn default() -> Self {
        Self {
            last_poll: None,
            idle_streak: 0,
            gpu_available: None,
            context: DgpuPollContext::default(),
            cached_telemetry: GpuTelemetry::default(),
            cached_procs: HashMap::new(),
        }
    }
}

impl GpuPollGate {
    pub fn should_poll(&self, now: Instant, ctx: DgpuPollContext) -> bool {
        should_poll_dgpu(self.last_poll, now, ctx, self.idle_streak, self.gpu_available)
    }

    pub fn record_poll(
        &mut self,
        now: Instant,
        telemetry: GpuTelemetry,
        procs: HashMap<u32, (f32, f64)>,
    ) {
        self.last_poll = Some(now);
        self.gpu_available = Some(telemetry.available);
        if is_dgpu_idle(&telemetry) {
            self.idle_streak = self.idle_streak.saturating_add(1);
        } else {
            self.idle_streak = 0;
        }
        self.cached_telemetry = telemetry;
        self.cached_procs = procs;
    }
}

static GPU_POLL_GATE: OnceLock<Mutex<GpuPollGate>> = OnceLock::new();

fn poll_gate() -> &'static Mutex<GpuPollGate> {
    GPU_POLL_GATE.get_or_init(|| Mutex::new(GpuPollGate::default()))
}

pub fn set_dgpu_poll_context(is_gaming: bool, ui_visible: bool) {
    if let Ok(mut gate) = poll_gate().lock() {
        let was_gaming = gate.context.is_gaming;
        gate.context = DgpuPollContext {
            is_gaming,
            ui_visible,
        };
        if is_gaming && !was_gaming {
            gate.idle_streak = 0;
        }
    }
}

fn query_gpu_snapshot_uncached() -> (GpuTelemetry, HashMap<u32, (f32, f64)>) {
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

pub fn query_gpu_snapshot_with_context(
    ctx: DgpuPollContext,
) -> (GpuTelemetry, HashMap<u32, (f32, f64)>) {
    let now = Instant::now();
    if let Ok(gate) = poll_gate().lock() {
        if !gate.should_poll(now, ctx) {
            let mut tel = gate.cached_telemetry.clone();
            tel.hags_enabled = is_hags_enabled();
            tel.game_mode_enabled = is_windows_game_mode_enabled();
            return (tel, gate.cached_procs.clone());
        }
    }

    let (telemetry, proc_gpu) = query_gpu_snapshot_uncached();
    if let Ok(mut gate) = poll_gate().lock() {
        gate.record_poll(Instant::now(), telemetry.clone(), proc_gpu.clone());
    }
    (telemetry, proc_gpu)
}

pub fn query_gpu_snapshot() -> (GpuTelemetry, HashMap<u32, (f32, f64)>) {
    let ctx = poll_gate()
        .lock()
        .map(|g| g.context)
        .unwrap_or_default();
    query_gpu_snapshot_with_context(ctx)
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
    use super::{
        idle_backoff_interval, parse_nvidia_smi_gpu_csv, parse_nvidia_smi_pmon, should_poll_dgpu,
        DgpuPollContext, GpuPollGate, ACTIVE_DGPU_POLL_INTERVAL, IDLE_DGPU_BASE_BACKOFF,
        IDLE_DGPU_MAX_BACKOFF, UNAVAILABLE_DGPU_BACKOFF,
    };
    use crate::models::GpuTelemetry;
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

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

    #[test]
    fn idle_backoff_scales_exponentially_and_caps() {
        assert_eq!(idle_backoff_interval(0, Some(true)), IDLE_DGPU_BASE_BACKOFF);
        assert_eq!(idle_backoff_interval(1, Some(true)), Duration::from_secs(30));
        assert_eq!(idle_backoff_interval(2, Some(true)), Duration::from_secs(60));
        assert_eq!(idle_backoff_interval(3, Some(true)), IDLE_DGPU_MAX_BACKOFF);
        assert_eq!(idle_backoff_interval(10, Some(true)), IDLE_DGPU_MAX_BACKOFF);
        assert_eq!(
            idle_backoff_interval(0, Some(false)),
            UNAVAILABLE_DGPU_BACKOFF
        );
    }

    #[test]
    fn should_poll_dgpu_gates_tray_idle_and_allows_gaming() {
        let t0 = Instant::now();
        let tray_idle = DgpuPollContext {
            is_gaming: false,
            ui_visible: false,
        };
        let gaming = DgpuPollContext {
            is_gaming: true,
            ui_visible: false,
        };

        // Initial probe always runs
        assert!(should_poll_dgpu(None, t0, tray_idle, 0, None));

        // 4.5s later in tray idle: must NOT wake Optimus dGPU
        assert!(!should_poll_dgpu(
            Some(t0),
            t0 + Duration::from_millis(4500),
            tray_idle,
            1,
            Some(true),
        ));

        // Once 30s backoff elapses for idle_streak == 1, poll is allowed
        assert!(should_poll_dgpu(
            Some(t0),
            t0 + Duration::from_secs(30),
            tray_idle,
            1,
            Some(true),
        ));

        // In gaming mode, poll is allowed after ACTIVE_DGPU_POLL_INTERVAL (2s)
        assert!(should_poll_dgpu(
            Some(t0),
            t0 + ACTIVE_DGPU_POLL_INTERVAL,
            gaming,
            3,
            Some(true),
        ));

        // If GPU is unavailable, even gaming mode respects UNAVAILABLE_DGPU_BACKOFF
        assert!(!should_poll_dgpu(
            Some(t0),
            t0 + Duration::from_secs(60),
            gaming,
            3,
            Some(false),
        ));
    }

    #[test]
    fn gpu_poll_gate_tracks_idle_streak_and_resets_on_activity() {
        let t0 = Instant::now();
        let tray_idle = DgpuPollContext::default();
        let mut gate = GpuPollGate::default();

        assert!(gate.should_poll(t0, tray_idle));

        // Record an idle dGPU snapshot
        let idle_tel = GpuTelemetry {
            available: true,
            utilization_pct: 0.0,
            gpu_hogs_count: 0,
            ..Default::default()
        };
        gate.record_poll(t0, idle_tel, HashMap::new());
        assert_eq!(gate.idle_streak, 1);
        assert!(!gate.should_poll(t0 + Duration::from_secs(10), tray_idle));

        // Record an active dGPU snapshot -> streak resets to 0
        let active_tel = GpuTelemetry {
            available: true,
            utilization_pct: 45.0,
            gpu_hogs_count: 1,
            ..Default::default()
        };
        gate.record_poll(t0 + Duration::from_secs(30), active_tel, HashMap::new());
        assert_eq!(gate.idle_streak, 0);
    }
}
