use pulse_common::hidden_command;
use pulse_safety::snapshot::{OriginalProcessState, SnapshotManager};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetPriorityClass, GetProcessAffinityMask, OpenProcess, ProcessPowerThrottling,
    SetPriorityClass, SetProcessAffinityMask, SetProcessInformation, BELOW_NORMAL_PRIORITY_CLASS,
    NORMAL_PRIORITY_CLASS, PROCESS_CREATION_FLAGS, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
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

        snapshot.record_process_original(
            pid,
            exe_name.to_string(),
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
