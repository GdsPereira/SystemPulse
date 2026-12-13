use pulse_common::{decode_windows_output, hidden_command, to_wide_null};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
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
pub struct RuntimeItem {
    pub id: String,
    pub name: String,
    pub winget_id: String,
    pub installed: bool,
    pub version: Option<String>,
    pub description: String,
}

fn read_dword(subkey: &str, val_name: &str) -> Option<u32> {
    let wsub = to_wide_null(subkey);
    let wval = to_wide_null(val_name);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(wsub.as_ptr()), 0, KEY_READ, &mut hkey)
            .is_err()
        {
            return None;
        }
        let _guard = SafeHKey(hkey);
        let mut out = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        if RegQueryValueExW(
            hkey,
            PCWSTR(wval.as_ptr()),
            None,
            None,
            Some(&mut out as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            Some(out)
        } else {
            None
        }
    }
}

fn read_sz(subkey: &str, val_name: &str) -> Option<String> {
    let wsub = to_wide_null(subkey);
    let wval = to_wide_null(val_name);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(wsub.as_ptr()), 0, KEY_READ, &mut hkey)
            .is_err()
        {
            return None;
        }
        let _guard = SafeHKey(hkey);
        let mut size = 0u32;
        if RegQueryValueExW(
            hkey,
            PCWSTR(wval.as_ptr()),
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
            PCWSTR(wval.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..end]))
        } else {
            None
        }
    }
}

fn system_root_dir() -> PathBuf {
    std::env::var_os("SystemRoot")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

fn program_files_dir() -> PathBuf {
    std::env::var_os("ProgramFiles")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
}

fn program_files_x86_dir() -> PathBuf {
    std::env::var_os("ProgramFiles(x86)")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"))
}

fn parse_semver_parts(version: &str) -> (Vec<u64>, Option<&str>) {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let mut parts = without_build.splitn(2, '-');
    let core = parts.next().unwrap_or("");
    let prerelease = parts.next().filter(|s| !s.is_empty());
    let nums = core
        .split('.')
        .map(|seg| seg.parse::<u64>().unwrap_or(0))
        .collect();
    (nums, prerelease)
}

pub fn compare_semver(a: &str, b: &str) -> Ordering {
    let (a_nums, a_pre) = parse_semver_parts(a);
    let (b_nums, b_pre) = parse_semver_parts(b);
    let len = a_nums.len().max(b_nums.len());
    for i in 0..len {
        let av = a_nums.get(i).copied().unwrap_or(0);
        let bv = b_nums.get(i).copied().unwrap_or(0);
        match av.cmp(&bv) {
            Ordering::Equal => continue,
            non_eq => return non_eq,
        }
    }
    match (a_pre, b_pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(ap), Some(bp)) => ap.cmp(bp),
    }
}

fn pick_highest_semver<I, S>(versions: I) -> Option<String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    versions
        .into_iter()
        .map(Into::into)
        .max_by(|a, b| compare_semver(a, b))
}

pub fn scan_game_runtimes() -> Vec<RuntimeItem> {
    let mut items = Vec::new();

    // 1. VC++ 2015-2022 x64
    let vc_x64_inst = read_dword(
        r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64",
        "Installed",
    ) == Some(1);
    let vc_x64_ver = read_sz(
        r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64",
        "Version",
    );
    items.push(RuntimeItem {
        id: "vcredist_2022_x64".into(),
        name: "Visual C++ 2015–2022 (x64)".into(),
        winget_id: "Microsoft.VCRedist.2015+.x64".into(),
        installed: vc_x64_inst,
        version: vc_x64_ver,
        description: "Obrigatório para quase todos os jogos modernos 64-bit.".into(),
    });

    // 2. VC++ 2015-2022 x86
    let vc_x86_inst = read_dword(
        r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x86",
        "Installed",
    ) == Some(1);
    let vc_x86_ver = read_sz(
        r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x86",
        "Version",
    );
    items.push(RuntimeItem {
        id: "vcredist_2022_x86".into(),
        name: "Visual C++ 2015–2022 (x86)".into(),
        winget_id: "Microsoft.VCRedist.2015+.x86".into(),
        installed: vc_x86_inst,
        version: vc_x86_ver,
        description: "Necessário para launchers e jogos 32-bit.".into(),
    });

    // 3. DirectX End-User Runtime (Jun 2010 legacy d3dx9_43 + xinput1_3)
    let sys32_dir = system_root_dir().join("System32");
    let dx9 = sys32_dir.join("d3dx9_43.dll").exists() && sys32_dir.join("xinput1_3.dll").exists();
    items.push(RuntimeItem {
        id: "directx_enduser".into(),
        name: "DirectX End-User Runtime (DX9/XInput)".into(),
        winget_id: "Microsoft.DirectX".into(),
        installed: dx9,
        version: if dx9 { Some("Jun 2010 OK".into()) } else { None },
        description: "DLLs clássicas d3dx9/xinput exigidas por jogos DX9/DX10/DX11.".into(),
    });

    // 4. .NET Desktop Runtime 8 LTS
    let dotnet_dirs = [
        program_files_dir().join(r"dotnet\shared\Microsoft.WindowsDesktop.App"),
        program_files_x86_dir().join(r"dotnet\shared\Microsoft.WindowsDesktop.App"),
    ];
    let dotnet8_ver = pick_highest_semver(
        dotnet_dirs
            .iter()
            .filter_map(|dir| std::fs::read_dir(dir).ok())
            .flat_map(|rd| rd.flatten())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with("8.")),
    );
    items.push(RuntimeItem {
        id: "dotnet_desktop_8".into(),
        name: ".NET Desktop Runtime 8 (LTS)".into(),
        winget_id: "Microsoft.DotNet.DesktopRuntime.8".into(),
        installed: dotnet8_ver.is_some(),
        version: dotnet8_ver,
        description: "Runtime oficial para ferramentas, overlays e utilitários Windows.".into(),
    });

    // 5. Microsoft Edge WebView2 Runtime
    let wv2_ver = read_sz(
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        "pv",
    );
    items.push(RuntimeItem {
        id: "webview2".into(),
        name: "Microsoft Edge WebView2 Runtime".into(),
        winget_id: "Microsoft.EdgeWebView2Runtime".into(),
        installed: wv2_ver.is_some(),
        version: wv2_ver,
        description: "Motor moderno exigido por launchers e aplicativos desktop.".into(),
    });

    items
}

pub fn install_runtime_via_winget(winget_id: &str) -> Result<String, String> {
    let allowed = [
        "Microsoft.VCRedist.2015+.x64",
        "Microsoft.VCRedist.2015+.x86",
        "Microsoft.DirectX",
        "Microsoft.DotNet.DesktopRuntime.8",
        "Microsoft.EdgeWebView2Runtime",
    ];
    if !allowed.contains(&winget_id) {
        return Err("ID de runtime não autorizado.".into());
    }

    let out = hidden_command("winget")
        .args([
            "install",
            "--id",
            winget_id,
            "-e",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
        ])
        .output()
        .map_err(|e| format!("Falha ao executar winget: {e}"))?;

    let stdout = decode_windows_output(&out.stdout);
    let stderr = decode_windows_output(&out.stderr);
    if out.status.success()
        || stdout.contains("already installed")
        || stdout.contains("já instalado")
        || out.status.code() == Some(-1978335189_i32)
    {
        Ok(format!("Runtime '{winget_id}' verificado/atualizado com sucesso."))
    } else {
        Err(format!(
            "winget retornou erro ao instalar '{winget_id}': {} {}",
            stdout.trim(),
            stderr.trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_multi_digit_segments() {
        assert_eq!(compare_semver("8.0.10", "8.0.9"), Ordering::Greater);
        assert_eq!(compare_semver("8.0.9", "8.0.10"), Ordering::Less);
        assert_eq!(compare_semver("10.0.1", "9.0.12"), Ordering::Greater);
        assert_eq!(compare_semver("9.0.12", "10.0.1"), Ordering::Less);
        assert_eq!(compare_semver("8.0", "8.0.0"), Ordering::Equal);
        assert_eq!(compare_semver("8.0.10", "8.0.10-rc.1"), Ordering::Greater);
    }

    #[test]
    fn pick_highest_semver_selects_numeric_max() {
        let versions = ["8.0.2", "8.0.9", "8.0.10", "8.0.1", "8.0.10-preview.1"];
        assert_eq!(pick_highest_semver(versions).as_deref(), Some("8.0.10"));
    }
}
