use crate::game_watcher::RawProcInfo;
use crate::models::{ContainmentStatus, ProcessMetric};
use crate::whitelist::is_protected_process;
use chrono::Utc;
use pulse_safety::snapshot::{SessionReport, VillainSummary};
use std::collections::{HashMap, HashSet};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, HANDLE};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCPTABLE_OWNER_PID, MIB_TCP_STATE_ESTAB,
    MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::AF_INET;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

struct SafeQueryHandle(HANDLE);
impl Drop for SafeQueryHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn query_process_image_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let _guard = SafeQueryHandle(handle);
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok()
            && len > 0
        {
            return Some(String::from_utf16_lossy(&buf[..len as usize]));
        }
    }
    None
}

pub fn compute_impact_score(
    cpu_pct: f32,
    memory_mb: f64,
    disk_kbps: f64,
    net_endpoints: u32,
    gpu_pct: f32,
    vram_mb: f64,
) -> f32 {
    let cpu_component = cpu_pct * 2.5;
    let ram_component = ((memory_mb / 250.0) as f32).min(20.0);
    let disk_component = ((disk_kbps / 512.0) as f32).min(20.0);
    let net_component = (net_endpoints as f32 * 1.5).min(15.0);
    let gpu_component = (gpu_pct * 1.5).min(25.0) + ((vram_mb / 128.0) as f32).min(20.0);
    (cpu_component + ram_component + disk_component + net_component + gpu_component)
        .clamp(0.0, 100.0)
}

pub fn collect_socket_counts_by_pid() -> HashMap<u32, u32> {
    let mut counts: HashMap<u32, u32> = HashMap::new();
    unsafe {
        let mut size: u32 = 0;
        let ret = GetExtendedTcpTable(
            None,
            &mut size,
            false,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
        if ret == ERROR_INSUFFICIENT_BUFFER.0 && size > 0 {
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            if GetExtendedTcpTable(
                Some(buf.as_mut_ptr() as *mut _),
                &mut size,
                false,
                AF_INET.0 as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            ) == 0
            {
                let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                let rows =
                    std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
                for row in rows {
                    if row.dwState == MIB_TCP_STATE_ESTAB.0 as u32 && row.dwOwningPid > 4 {
                        *counts.entry(row.dwOwningPid).or_insert(0) += 1;
                    }
                }
            }
        }

        let mut usize_bytes: u32 = 0;
        let uret = GetExtendedUdpTable(
            None,
            &mut usize_bytes,
            false,
            AF_INET.0 as u32,
            UDP_TABLE_OWNER_PID,
            0,
        );
        if uret == ERROR_INSUFFICIENT_BUFFER.0 && usize_bytes > 0 {
            let mut buf = vec![0u64; (usize_bytes as usize).div_ceil(8)];
            if GetExtendedUdpTable(
                Some(buf.as_mut_ptr() as *mut _),
                &mut usize_bytes,
                false,
                AF_INET.0 as u32,
                UDP_TABLE_OWNER_PID,
                0,
            ) == 0
            {
                let table = &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
                let rows =
                    std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
                for row in rows {
                    if row.dwOwningPid > 4 {
                        *counts.entry(row.dwOwningPid).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    counts
}

pub struct SampleSnapshot {
    pub cpu_total_pct: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_used_pct: f32,
    pub raw_processes: Vec<RawProcInfo>,
    pub metrics: Vec<ProcessMetric>,
}

pub struct ImpactAnalyzer {
    sys: System,
    total_logical: usize,
    last_sample_at: std::time::Instant,
}

impl ImpactAnalyzer {
    pub fn new(total_logical: usize) -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::new()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        Self {
            sys,
            total_logical: total_logical.max(1),
            last_sample_at: std::time::Instant::now(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sample(
        &mut self,
        active_game_pid: Option<u32>,
        foreground_pid: Option<u32>,
        self_pid: u32,
        user_whitelist: &[String],
        custom_games: &[String],
        contained_pids: &HashSet<u32>,
        trimmed_pids: &HashSet<u32>,
        gpu_procs: &HashMap<u32, (f32, f64)>,
    ) -> SampleSnapshot {
        let elapsed_secs = self.last_sample_at.elapsed().as_secs_f64().max(0.25);
        self.last_sample_at = std::time::Instant::now();

        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::new()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_exe(UpdateKind::OnlyIfNotSet),
        );

        let socket_counts = collect_socket_counts_by_pid();
        let cpu_total_pct = self.sys.global_cpu_usage();
        let ram_total_bytes = self.sys.total_memory().max(1);
        let ram_used_bytes = self.sys.used_memory();
        let ram_total_gb = ram_total_bytes as f64 / 1_073_741_824.0;
        let ram_used_gb = ram_used_bytes as f64 / 1_073_741_824.0;
        let ram_used_pct = ((ram_used_bytes as f64 / ram_total_bytes as f64) * 100.0) as f32;

        let mut raw_processes = Vec::new();
        let mut metrics = Vec::new();

        for (pid_obj, proc_) in self.sys.processes() {
            let pid = pid_obj.as_u32();
            if pid <= 4 {
                continue;
            }
            let exe_name = proc_.name().to_string_lossy().to_string();
            let exe_path = proc_
                .exe()
                .map(|p| p.to_string_lossy().to_string())
                .or_else(|| query_process_image_path(pid));

            raw_processes.push(RawProcInfo {
                pid,
                exe_name: exe_name.clone(),
                exe_path: exe_path.clone(),
            });

            if pid == self_pid || active_game_pid == Some(pid) {
                continue;
            }

            let cpu_pct = (proc_.cpu_usage() / self.total_logical as f32).clamp(0.0, 100.0);
            let memory_mb = proc_.memory() as f64 / 1_048_576.0;
            let disk = proc_.disk_usage();
            let disk_kbps = (disk.read_bytes + disk.written_bytes) as f64 / elapsed_secs / 1024.0;
            let net_endpoints = *socket_counts.get(&pid).unwrap_or(&0);
            let (gpu_pct, vram_mb) = gpu_procs.get(&pid).copied().unwrap_or((0.0, 0.0));
            let impact_score = compute_impact_score(
                cpu_pct,
                memory_mb,
                disk_kbps,
                net_endpoints,
                gpu_pct,
                vram_mb,
            );

            let protected = is_protected_process(
                &exe_name,
                exe_path.as_deref(),
                pid,
                active_game_pid,
                foreground_pid,
                self_pid,
                user_whitelist,
                custom_games,
            );

            let (containment, containment_detail) = if protected {
                (
                    ContainmentStatus::Protected,
                    Some("Intocável (Whitelist/Sistema)".into()),
                )
            } else if contained_pids.contains(&pid) {
                (
                    ContainmentStatus::Contained,
                    Some("EcoQoS + Prioridade Baixa + E-Cores".into()),
                )
            } else if trimmed_pids.contains(&pid) {
                (
                    ContainmentStatus::RamTrimmed,
                    Some("RAM Ociosa Enxugada".into()),
                )
            } else {
                (ContainmentStatus::Normal, None)
            };

            metrics.push(ProcessMetric {
                pid,
                exe_name,
                exe_path,
                cpu_pct,
                memory_mb,
                disk_kbps,
                net_endpoints,
                gpu_pct,
                vram_mb,
                impact_score,
                containment,
                containment_detail,
            });
        }

        metrics.sort_by(|a, b| {
            b.impact_score
                .partial_cmp(&a.impact_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        SampleSnapshot {
            cpu_total_pct,
            ram_used_gb,
            ram_total_gb,
            ram_used_pct,
            raw_processes,
            metrics,
        }
    }
}

#[derive(Debug, Clone)]
struct VillainStats {
    exe_name: String,
    peak_cpu_pct: f32,
    cpu_sum: f32,
    sample_count: u32,
    peak_memory_mb: f64,
    peak_disk_kbps: f64,
    peak_net_endpoints: u32,
    max_impact_score: f32,
    was_contained: bool,
    samples_flagged: u32,
}

#[derive(Debug, Clone)]
pub struct SessionAccumulator {
    pub game_name: String,
    pub started_at: String,
    pub started_instant: std::time::Instant,
    pub peak_ram_pct: f32,
    ping_sum: f64,
    ping_count: u32,
    jitter_sum: f64,
    jitter_count: u32,
    pub total_contained_actions: u32,
    villains: HashMap<String, VillainStats>,
}

impl SessionAccumulator {
    pub fn start(game_name: String) -> Self {
        Self {
            game_name,
            started_at: Utc::now().to_rfc3339(),
            started_instant: std::time::Instant::now(),
            peak_ram_pct: 0.0,
            ping_sum: 0.0,
            ping_count: 0,
            jitter_sum: 0.0,
            jitter_count: 0,
            total_contained_actions: 0,
            villains: HashMap::new(),
        }
    }

    pub fn record_tick(
        &mut self,
        ram_pct: f32,
        ping_ms: Option<f64>,
        jitter_ms: f64,
        metrics: &[ProcessMetric],
    ) {
        if ram_pct > self.peak_ram_pct {
            self.peak_ram_pct = ram_pct;
        }
        if let Some(p) = ping_ms {
            self.ping_sum += p;
            self.ping_count += 1;
        }
        self.jitter_sum += jitter_ms;
        self.jitter_count += 1;

        for m in metrics {
            if matches!(m.containment, ContainmentStatus::Protected) {
                continue;
            }
            if m.impact_score < 8.0 && !matches!(m.containment, ContainmentStatus::Contained) {
                continue;
            }
            let key = m.exe_name.to_ascii_lowercase();
            let entry = self.villains.entry(key).or_insert_with(|| VillainStats {
                exe_name: m.exe_name.clone(),
                peak_cpu_pct: 0.0,
                cpu_sum: 0.0,
                sample_count: 0,
                peak_memory_mb: 0.0,
                peak_disk_kbps: 0.0,
                peak_net_endpoints: 0,
                max_impact_score: 0.0,
                was_contained: false,
                samples_flagged: 0,
            });
            entry.peak_cpu_pct = entry.peak_cpu_pct.max(m.cpu_pct);
            entry.cpu_sum += m.cpu_pct;
            entry.sample_count += 1;
            entry.peak_memory_mb = entry.peak_memory_mb.max(m.memory_mb);
            entry.peak_disk_kbps = entry.peak_disk_kbps.max(m.disk_kbps);
            entry.peak_net_endpoints = entry.peak_net_endpoints.max(m.net_endpoints);
            entry.max_impact_score = entry.max_impact_score.max(m.impact_score);
            if matches!(m.containment, ContainmentStatus::Contained) {
                entry.was_contained = true;
            }
            if m.impact_score >= 15.0 {
                entry.samples_flagged += 1;
            }
        }
    }

    pub fn finalize(self) -> SessionReport {
        let mut ranked: Vec<VillainSummary> = self
            .villains
            .into_values()
            .map(|v| VillainSummary {
                exe_name: v.exe_name,
                peak_cpu_pct: v.peak_cpu_pct,
                avg_cpu_pct: if v.sample_count > 0 {
                    v.cpu_sum / v.sample_count as f32
                } else {
                    0.0
                },
                peak_memory_mb: v.peak_memory_mb,
                peak_disk_kbps: v.peak_disk_kbps,
                peak_net_endpoints: v.peak_net_endpoints,
                max_impact_score: v.max_impact_score,
                was_contained: v.was_contained,
                samples_flagged: v.samples_flagged,
            })
            .collect();

        ranked.sort_by(|a, b| {
            b.max_impact_score
                .partial_cmp(&a.max_impact_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        ranked.truncate(10);

        let avg_ping_ms = if self.ping_count > 0 {
            Some(self.ping_sum / self.ping_count as f64)
        } else {
            None
        };
        let avg_jitter_ms = if self.jitter_count > 0 {
            self.jitter_sum / self.jitter_count as f64
        } else {
            0.0
        };

        SessionReport {
            id: format!("sess_{}", Utc::now().timestamp_millis()),
            game_name: self.game_name,
            started_at: self.started_at,
            ended_at: Utc::now().to_rfc3339(),
            duration_secs: self.started_instant.elapsed().as_secs(),
            peak_ram_pct: self.peak_ram_pct,
            avg_ping_ms,
            avg_jitter_ms,
            total_contained_actions: self.total_contained_actions,
            top_villains: ranked,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{compute_impact_score, SessionAccumulator};
    use crate::models::{ContainmentStatus, ProcessMetric};

    #[test]
    fn impact_score_weights_cpu_ram_disk_net_and_clamps() {
        let idle = compute_impact_score(0.0, 50.0, 0.0, 0, 0.0, 0.0);
        let hog = compute_impact_score(20.0, 2000.0, 4096.0, 10, 10.0, 512.0);
        let extreme = compute_impact_score(95.0, 8000.0, 50000.0, 100, 90.0, 4096.0);
        assert!(idle < 1.0);
        assert!(hog > 60.0);
        assert_eq!(extreme, 100.0);
    }

    #[test]
    fn session_accumulator_ranks_top_villains() {
        let mut acc = SessionAccumulator::start("cs2.exe".into());
        let metrics = vec![ProcessMetric {
            pid: 10,
            exe_name: "chrome.exe".into(),
            exe_path: None,
            cpu_pct: 14.0,
            memory_mb: 1800.0,
            disk_kbps: 200.0,
            net_endpoints: 8,
            gpu_pct: 4.0,
            vram_mb: 320.0,
            impact_score: 54.0,
            containment: ContainmentStatus::Contained,
            containment_detail: None,
        }];
        acc.record_tick(72.0, Some(18.0), 1.5, &metrics);
        let report = acc.finalize();
        assert_eq!(report.top_villains.len(), 1);
        assert_eq!(report.top_villains[0].exe_name, "chrome.exe");
    }
}
