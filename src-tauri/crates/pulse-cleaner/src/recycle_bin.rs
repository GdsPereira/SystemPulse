use windows::core::PCWSTR;
use windows::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHQueryRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI,
    SHERB_NOSOUND, SHQUERYRBINFO,
};

pub fn query_recycle_bin() -> (u64, u64) {
    unsafe {
        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            i64Size: 0,
            i64NumItems: 0,
        };
        if SHQueryRecycleBinW(PCWSTR::null(), &mut info).is_ok() {
            let bytes = info.i64Size.max(0) as u64;
            let items = info.i64NumItems.max(0) as u64;
            return (bytes, items);
        }
    }
    (0, 0)
}

pub fn empty_recycle_bin() -> Result<(), String> {
    unsafe {
        let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
        SHEmptyRecycleBinW(None, PCWSTR::null(), flags)
            .map_err(|e| format!("Falha ao esvaziar Lixeira: {e}"))
    }
}
