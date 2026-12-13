use pulse_common::{decode_windows_output, hidden_command, hidden_tokio_command, is_elevated};
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::AsyncReadExt;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RepairToolId {
    SfcScan,
    DismCheckHealth,
    DismRestoreHealth,
    NetworkReset,
    RebuildIconCache,
    ChkdskScan,
    MemoryDiagnostic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairRunResult {
    pub tool: RepairToolId,
    pub success: bool,
    pub reboot_recommended: bool,
    pub summary: String,
}

pub async fn run_repair_tool<F>(
    tool: RepairToolId,
    running_lock: Arc<AtomicBool>,
    mut on_log: F,
) -> Result<RepairRunResult, String>
where
    F: FnMut(String) + Send,
{
    if running_lock
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Já existe uma ferramenta de reparo em execução. Aguarde concluir.".into());
    }

    struct ResetOnDrop(Arc<AtomicBool>);
    impl Drop for ResetOnDrop {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }
    let _guard = ResetOnDrop(running_lock);

    match tool {
        RepairToolId::SfcScan => {
            if !is_elevated() {
                return Err("SFC /scannow exige privilégios de Administrador.".into());
            }
            on_log(">>> Executando: sfc /scannow (pode levar alguns minutos)...".into());
            let code = stream_process("sfc", &["/scannow"], &mut on_log).await?;
            Ok(RepairRunResult {
                tool,
                success: code == 0,
                reboot_recommended: false,
                summary: format!("sfc /scannow finalizado (código {code})."),
            })
        }
        RepairToolId::DismCheckHealth => {
            if !is_elevated() {
                return Err("DISM /CheckHealth exige privilégios de Administrador.".into());
            }
            on_log(">>> Executando: DISM /Online /Cleanup-Image /CheckHealth".into());
            let code = stream_process(
                "dism",
                &["/Online", "/Cleanup-Image", "/CheckHealth"],
                &mut on_log,
            )
            .await?;
            Ok(RepairRunResult {
                tool,
                success: code == 0,
                reboot_recommended: false,
                summary: format!("DISM CheckHealth finalizado (código {code})."),
            })
        }
        RepairToolId::DismRestoreHealth => {
            if !is_elevated() {
                return Err("DISM /RestoreHealth exige privilégios de Administrador.".into());
            }
            on_log(">>> Executando: DISM /Online /Cleanup-Image /RestoreHealth".into());
            let code = stream_process(
                "dism",
                &["/Online", "/Cleanup-Image", "/RestoreHealth"],
                &mut on_log,
            )
            .await?;
            Ok(RepairRunResult {
                tool,
                success: code == 0,
                reboot_recommended: code == 0,
                summary: format!("DISM RestoreHealth finalizado (código {code})."),
            })
        }
        RepairToolId::NetworkReset => {
            if !is_elevated() {
                return Err("Reset de Winsock/TCP exige privilégios de Administrador.".into());
            }
            on_log(">>> Limpando cache DNS: ipconfig /flushdns".into());
            let _ = stream_process("ipconfig", &["/flushdns"], &mut on_log).await;
            on_log(">>> Redefinindo Winsock: netsh winsock reset".into());
            let c1 = stream_process("netsh", &["winsock", "reset"], &mut on_log).await?;
            on_log(">>> Redefinindo pilha TCP/IP: netsh int ip reset".into());
            let _ = stream_process("netsh", &["int", "ip", "reset"], &mut on_log).await;
            Ok(RepairRunResult {
                tool,
                success: c1 == 0,
                reboot_recommended: true,
                summary: "Reset de rede concluído. Reinicie o Windows para efetivar o Winsock."
                    .into(),
            })
        }
        RepairToolId::RebuildIconCache => {
            on_log(">>> Limpando cache de ícones do Explorer (sem fechar apps externos)...".into());
            if let Ok(local) = std::env::var("LOCALAPPDATA") {
                let db = std::path::PathBuf::from(&local)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Explorer");
                let mut removed = 0usize;
                if let Ok(entries) = std::fs::read_dir(&db) {
                    for e in entries.flatten() {
                        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                        if name.starts_with("iconcache") && name.ends_with(".db") {
                            if std::fs::remove_file(e.path()).is_ok() {
                                removed += 1;
                            }
                        }
                    }
                }
                let _ = hidden_command("ie4uinit.exe").arg("-show").output();
                on_log(format!(
                    ">>> {removed} arquivo(s) iconcache*.db atualizados e comando ie4uinit -show disparado."
                ));
            }
            Ok(RepairRunResult {
                tool,
                success: true,
                reboot_recommended: false,
                summary: "Cache de ícones atualizado. Faça logoff ou reinicie o Explorer se algum ícone persistir.".into(),
            })
        }
        RepairToolId::ChkdskScan => {
            on_log(
                ">>> Verificando o volume do sistema em modo somente leitura (chkdsk C:)...".into(),
            );
            let code = stream_process("chkdsk", &["C:"], &mut on_log).await?;
            Ok(RepairRunResult { tool, success: code == 0, reboot_recommended: false, summary: format!("Verificação somente leitura concluída (código {code}). Nenhuma correção foi agendada.") })
        }
        RepairToolId::MemoryDiagnostic => {
            on_log(">>> Abrindo o Diagnóstico de Memória do Windows. A ferramenta solicitará reinicialização para iniciar o teste.".into());
            hidden_command("mdsched.exe").spawn().map_err(|e| {
                format!("Não foi possível iniciar o Diagnóstico de Memória do Windows: {e}")
            })?;
            Ok(RepairRunResult { tool, success: true, reboot_recommended: true, summary: "Ferramenta aberta. Escolha quando reiniciar para executar o teste; o resultado aparece após a inicialização.".into() })
        }
    }
}

async fn stream_process<F>(program: &str, args: &[&str], on_log: &mut F) -> Result<i32, String>
where
    F: FnMut(String) + Send,
{
    let mut child = hidden_tokio_command(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Falha ao iniciar '{program}': {e}"))?;

    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();

    let mut out_bytes = Vec::new();
    let mut chunk = [0u8; 2048];
    if let Some(ref mut out) = stdout {
        while let Ok(n) = out.read(&mut chunk).await {
            if n == 0 {
                break;
            }
            out_bytes.extend_from_slice(&chunk[..n]);
            let decoded = decode_windows_output(&chunk[..n]);
            for line in decoded.lines() {
                let clean = line.trim();
                if !clean.is_empty() {
                    on_log(clean.to_string());
                }
            }
        }
    }

    if let Some(ref mut err) = stderr {
        let mut err_buf = Vec::new();
        let _ = err.read_to_end(&mut err_buf).await;
        let decoded = decode_windows_output(&err_buf);
        for line in decoded.lines() {
            let clean = line.trim();
            if !clean.is_empty() {
                on_log(format!("[stderr] {clean}"));
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Erro aguardando '{program}': {e}"))?;
    Ok(status.code().unwrap_or(-1))
}
