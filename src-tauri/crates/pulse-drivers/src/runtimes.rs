use pulse_common::{decode_windows_output, hidden_command, to_wide_null};
use serde::{Deserialize, Serialize};
use std::path::Path;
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
    let dx9 = Path::new(r"C:\Windows\System32\d3dx9_43.dll").exists()
        && Path::new(r"C:\Windows\System32\xinput1_3.dll").exists();
    items.push(RuntimeItem {
        id: "directx_enduser".into(),
        name: "DirectX End-User Runtime (DX9/XInput)".into(),
        winget_id: "Microsoft.DirectX".into(),
        installed: dx9,
        version: if dx9 { Some("Jun 2010 OK".into()) } else { None },
        description: "DLLs clássicas d3dx9/xinput exigidas por jogos DX9/DX10/DX11.".into(),
    });

    // 4. .NET Desktop Runtime 8 LTS
    let dotnet8_dir = Path::new(r"C:\Program Files\dotnet\shared\Microsoft.WindowsDesktop.App");
    let dotnet8_ver = std::fs::read_dir(dotnet8_dir)
        .ok()
        .and_then(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.starts_with("8."))
                .max()
        });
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
