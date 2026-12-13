use pulse_common::hidden_command;
use pulse_safety::snapshot::{OriginalProcessState, SnapshotManager};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetPriorityClass, GetProcessAffinityMask, GetProcessTimes, OpenProcess,
    ProcessPowerThrottling, QueryFullProcessImageNameW, SetPriorityClass, SetProcessAffinityMask,
    SetProcessInformation, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
    PROCESS_CREATION_FLAGS, PROCESS_NAME_WIN32, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
};

struct SafeHandle(HANDLE);
impl Drop for SafeHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub fn global_ram_load_pct() -> u32 {
    unsafe {
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut status).is_ok() {
            status.dwMemoryLoad
        } else {
            0
        }
    }
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

unsafe fn query_process_creation_time(handle: HANDLE) -> Option<u64> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).is_ok() {
        let raw = filetime_to_u64(creation);
        if raw != 0 {
            return Some(raw);
        }
    }
    None
}

unsafe fn query_process_image_path(handle: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    if QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
        .is_ok()
        && len > 0
    {
        return Some(String::from_utf16_lossy(&buf[..len as usize]));
    }
    None
}

fn extract_exe_basename(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

pub fn process_identity_matches(
    recorded: &OriginalProcessState,
    current_creation_time: Option<u64>,
    current_exe_path: Option<&str>,
) -> bool {
    if let (Some(rec_ct), Some(cur_ct)) = (recorded.creation_time, current_creation_time) {
        if rec_ct != cur_ct {
            return false;
        }
        if let (Some(rec_path), Some(cur_path)) =
            (recorded.exe_path.as_deref(), current_exe_path)
        {
            return rec_path.eq_ignore_ascii_case(cur_path);
        }
        return true;
    }

    let Some(cur_path) = current_exe_path else {
        return false;
    };

    if let Some(rec_path) = recorded.exe_path.as_deref() {
        return rec_path.eq_ignore_ascii_case(cur_path);
    }

    if !recorded.exe_name.is_empty() {
        return extract_exe_basename(cur_path).eq_ignore_ascii_case(&recorded.exe_name);
    }

    false
}

pub fn contain_process(
    pid: u32,
    exe_name: &str,
    target_affinity: usize,
    snapshot: &mut SnapshotManager,
) -> Result<(), String> {
    unsafe {
        let handle = OpenProcess(
            PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        )
        .map_err(|e| format!("Sem permissão para conter PID {pid} ({exe_name}): {e}"))?;
        let _guard = SafeHandle(handle);

        let creation_time = query_process_creation_time(handle);
        let exe_path = query_process_image_path(handle);

        let orig_prio = GetPriorityClass(handle);
        let mut proc_mask: usize = 0;
        let mut sys_mask: usize = 0;
        let _ = GetProcessAffinityMask(handle, &mut proc_mask, &mut sys_mask);
        let safe_orig_affinity = if proc_mask != 0 {
            proc_mask
        } else if sys_mask != 0 {
            sys_mask
        } else {
            target_affinity
        };

        snapshot.record_process_original_with_identity(
            pid,
            exe_name.to_string(),
            exe_path,
            creation_time,
            if orig_prio != 0 {
                orig_prio
            } else {
                NORMAL_PRIORITY_CLASS.0
            },
            safe_orig_affinity,
        );

        let _ = SetPriorityClass(handle, BELOW_NORMAL_PRIORITY_CLASS);

        let throttling = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        };
        let _ = SetProcessInformation(
            handle,
            ProcessPowerThrottling,
            &throttling as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );

        let clamped_affinity = if sys_mask != 0 {
            let masked = target_affinity & sys_mask;
            if masked != 0 { masked } else { sys_mask }
        } else {
            target_affinity
        };
        if clamped_affinity != 0 {
            let _ = SetProcessAffinityMask(handle, clamped_affinity);
        }
    }
    Ok(())
}

pub fn restore_process(pid: u32, orig: &OriginalProcessState) -> Result<(), String> {
    unsafe {
        let handle = OpenProcess(
            PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        )
        .map_err(|e| format!("Não foi possível abrir PID {pid} para restaurar: {e}"))?;
        let _guard = SafeHandle(handle);

        let current_creation_time = query_process_creation_time(handle);
        let current_exe_path = query_process_image_path(handle);
        if !process_identity_matches(orig, current_creation_time, current_exe_path.as_deref()) {
            // PID was recycled by a different process instance; skip safely.
            return Ok(());
        }

        let prio = if orig.original_priority != 0 {
            PROCESS_CREATION_FLAGS(orig.original_priority)
        } else {
            NORMAL_PRIORITY_CLASS
        };
        let _ = SetPriorityClass(handle, prio);

        let throttling = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: 0,
        };
        let _ = SetProcessInformation(
            handle,
            ProcessPowerThrottling,
            &throttling as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );

        if orig.original_affinity != 0 {
            let _ = SetProcessAffinityMask(handle, orig.original_affinity);
        }
    }
    Ok(())
}

pub fn restore_all_processes(snapshot: &mut SnapshotManager) {
    let entries: Vec<(u32, OriginalProcessState)> = snapshot
        .state
        .throttled_processes
        .iter()
        .map(|(&pid, st)| (pid, st.clone()))
        .collect();
    for (pid, orig) in entries {
        let _ = restore_process(pid, &orig);
        snapshot.remove_process_record(pid);
    }
}

pub fn smart_trim_process_ram(pid: u32) -> bool {
    unsafe {
        if let Ok(handle) = OpenProcess(
            PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        ) {
            let _guard = SafeHandle(handle);
            return EmptyWorkingSet(handle).is_ok();
        }
    }
    false
}

fn extract_guid_from_line(line: &str) -> Option<String> {
    let start = line.find(':')?;
    let rest = line[start + 1..].trim();
    let guid = rest.split_whitespace().next()?;
    if guid.len() >= 32 && guid.contains('-') {
        Some(guid.to_string())
    } else {
        None
    }
}

pub fn get_active_power_plan_guid() -> Option<String> {
    let out = hidden_command("powercfg").arg("/getactivescheme").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    extract_guid_from_line(&text)
}

pub fn activate_high_performance_power_plan(snapshot: &mut SnapshotManager) -> Option<String> {
    let current = get_active_power_plan_guid()?;
    let high_perf = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
    let ultimate = "e9a42b02-d5df-448d-aa00-03f14749eb61";

    if current.eq_ignore_ascii_case(high_perf) || current.eq_ignore_ascii_case(ultimate) {
        return Some(current);
    }

    let list_out = hidden_command("powercfg").arg("/list").output().ok()?;
    let list_text = String::from_utf8_lossy(&list_out.stdout).to_ascii_lowercase();

    let target = if list_text.contains(ultimate) {
        ultimate
    } else if list_text.contains(high_perf) {
        high_perf
    } else {
        let _ = hidden_command("powercfg")
            .args(["-duplicatescheme", high_perf])
            .output();
        high_perf
    };

    snapshot.record_power_plan_if_unset(current);
    let set_res = hidden_command("powercfg").args(["/setactive", target]).output();
    if matches!(set_res, Ok(o) if o.status.success()) {
        Some(target.to_string())
    } else {
        None
    }
}

pub fn restore_power_plan(snapshot: &mut SnapshotManager) {
    if let Some(orig) = snapshot.state.original_power_plan_guid.clone() {
        let _ = hidden_command("powercfg").args(["/setactive", &orig]).output();
        snapshot.clear_power_plan();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded_state(
        exe_name: &str,
        exe_path: Option<&str>,
        creation_time: Option<u64>,
    ) -> OriginalProcessState {
        OriginalProcessState {
            pid: 4242,
            exe_name: exe_name.to_string(),
            original_priority: NORMAL_PRIORITY_CLASS.0,
            original_affinity: 0x0F,
            creation_time,
            exe_path: exe_path.map(str::to_string),
        }
    }

    #[test]
    fn matches_when_creation_time_and_path_match() {
        let rec = recorded_state(
            "chrome.exe",
            Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            Some(133_500_000_000_000_000),
        );
        assert!(process_identity_matches(
            &rec,
            Some(133_500_000_000_000_000),
            Some(r"c:\program files\google\chrome\application\chrome.exe"),
        ));
    }

    #[test]
    fn rejects_recycled_pid_with_different_creation_time_even_if_same_exe() {
        let rec = recorded_state(
            "chrome.exe",
            Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            Some(133_500_000_000_000_000),
        );
        assert!(!process_identity_matches(
            &rec,
            Some(133_500_000_999_999_999),
            Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        ));
    }

    #[test]
    fn rejects_mismatched_exe_path_and_missing_live_identity() {
        let rec = recorded_state(
            "updater.exe",
            Some(r"C:\Apps\updater.exe"),
            Some(133_500_000_000_000_000),
        );
        assert!(!process_identity_matches(
            &rec,
            Some(133_500_000_000_000_000),
            Some(r"C:\Windows\System32\svchost.exe"),
        ));
        assert!(!process_identity_matches(&rec, None, None));
    }

    #[test]
    fn legacy_snapshot_without_creation_time_falls_back_to_exe_name() {
        let legacy = recorded_state("discord.exe", None, None);
        assert!(process_identity_matches(
            &legacy,
            Some(133_500_000_000_000_000),
            Some(r"C:\Users\Test\AppData\Local\Discord\Discord.exe"),
        ));
        assert!(!process_identity_matches(
            &legacy,
            Some(133_500_000_000_000_000),
            Some(r"C:\Windows\System32\notepad.exe"),
        ));
    }

    #[test]
    fn live_current_process_identity_query_succeeds_and_rejects_mismatch() {
        let pid = std::process::id();
        let (ct, path) = unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).unwrap();
            let _guard = SafeHandle(handle);
            (
                query_process_creation_time(handle),
                query_process_image_path(handle),
            )
        };
        assert!(ct.is_some());
        assert!(path.is_some());

        let matching = recorded_state("test.exe", path.as_deref(), ct);
        assert!(process_identity_matches(&matching, ct, path.as_deref()));

        let mismatched = recorded_state("test.exe", path.as_deref(), ct.map(|v| v + 1));
        assert!(!process_identity_matches(&mismatched, ct, path.as_deref()));
    }
}
