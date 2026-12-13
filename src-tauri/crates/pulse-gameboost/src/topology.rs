use crate::models::CpuTopologyInfo;
use std::collections::BTreeSet;
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationProcessorCore,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

pub fn compute_masks_from_cores(cores: &[(u8, usize)]) -> (bool, usize, usize) {
    if cores.is_empty() {
        return (false, 1, 1);
    }

    let full_mask = cores.iter().fold(0usize, |acc, &(_, m)| acc | m);
    if full_mask == 0 {
        return (false, 1, 1);
    }

    let classes: BTreeSet<u8> = cores.iter().map(|&(c, _)| c).collect();
    if classes.len() > 1 {
        let min_class = *classes.iter().next().unwrap_or(&0);
        let e_core_mask = cores
            .iter()
            .filter(|&&(c, _)| c == min_class)
            .fold(0usize, |acc, &(_, m)| acc | m);
        if e_core_mask != 0 && e_core_mask != full_mask {
            return (true, full_mask, e_core_mask);
        }
    }

    let first_core_mask = cores[0].1;
    let non_core0 = full_mask & !first_core_mask;
    let bg_mask = if non_core0 != 0 { non_core0 } else { full_mask };
    (false, full_mask, bg_mask)
}

pub fn detect_cpu_topology() -> CpuTopologyInfo {
    let total_logical = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    let mut cores: Vec<(u8, usize)> = Vec::new();
    unsafe {
        let mut len: u32 = 0;
        let res = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len);
        if res.is_err() && len > 0 {
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            let ptr = buf.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX;
            if GetLogicalProcessorInformationEx(RelationProcessorCore, Some(ptr), &mut len).is_ok()
            {
                let byte_ptr = buf.as_ptr() as *const u8;
                let mut offset = 0usize;
                while offset < len as usize {
                    let info =
                        &*(byte_ptr.add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX);
                    if info.Relationship == RelationProcessorCore {
                        let proc_rel = &info.Anonymous.Processor;
                        if proc_rel.GroupCount > 0 {
                            let mask = proc_rel.GroupMask[0].Mask;
                            cores.push((proc_rel.EfficiencyClass, mask));
                        }
                    }
                    if info.Size == 0 {
                        break;
                    }
                    offset += info.Size as usize;
                }
            }
        } else if let Err(e) = res {
            let _ = (e, ERROR_INSUFFICIENT_BUFFER);
        }
    }

    if cores.is_empty() {
        let fallback_full = if total_logical >= usize::BITS as usize {
            usize::MAX
        } else {
            (1usize << total_logical) - 1
        };
        let fallback_bg = if total_logical > 2 {
            fallback_full & !0b11
        } else {
            fallback_full
        };
        return CpuTopologyInfo {
            total_logical,
            is_hybrid: false,
            full_mask: fallback_full,
            background_target_mask: fallback_bg,
            summary: format!("{} threads (máscara padrão)", total_logical),
        };
    }

    let (is_hybrid, full_mask, background_target_mask) = compute_masks_from_cores(&cores);
    let summary = if is_hybrid {
        let min_class = cores.iter().map(|&(c, _)| c).min().unwrap_or(0);
        let e_cores = cores.iter().filter(|&&(c, _)| c == min_class).count();
        let p_cores = cores.len().saturating_sub(e_cores);
        format!(
            "Híbrida: {} P-Cores + {} E-Cores ({} threads)",
            p_cores, e_cores, total_logical
        )
    } else {
        format!(
            "Simétrica: {} cores ({} threads)",
            cores.len(),
            total_logical
        )
    };

    CpuTopologyInfo {
        total_logical,
        is_hybrid,
        full_mask,
        background_target_mask,
        summary,
    }
}

#[cfg(test)]
mod tests {
    use super::compute_masks_from_cores;

    #[test]
    fn hybrid_cpu_isolates_e_cores() {
        let cores = vec![
            (1, 0b0000_0000_0011),
            (1, 0b0000_0000_1100),
            (1, 0b0000_0011_0000),
            (1, 0b0000_1100_0000),
            (0, 0b0001_0000_0000),
            (0, 0b0010_0000_0000),
            (0, 0b0100_0000_0000),
            (0, 0b1000_0000_0000),
        ];
        let (is_hybrid, full_mask, bg_mask) = compute_masks_from_cores(&cores);
        assert!(is_hybrid);
        assert_eq!(full_mask, 0b1111_1111_1111);
        assert_eq!(bg_mask, 0b1111_0000_0000);
    }

    #[test]
    fn symmetric_cpu_avoids_core0_and_never_returns_zero() {
        let cores = vec![(0, 0b0011), (0, 0b1100)];
        let (is_hybrid, full_mask, bg_mask) = compute_masks_from_cores(&cores);
        assert!(!is_hybrid);
        assert_eq!(full_mask, 0b1111);
        assert_eq!(bg_mask, 0b1100);

        let single_core = vec![(0, 0b0001)];
        let (_, _, single_bg) = compute_masks_from_cores(&single_core);
        assert_eq!(single_bg, 0b0001);
    }
}
