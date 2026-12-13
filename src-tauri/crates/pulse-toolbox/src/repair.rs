use pulse_common::{decode_windows_output, hidden_command, hidden_tokio_command, is_elevated};
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::mpsc;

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

#[derive(Debug, Clone, Default)]
pub struct RepairRunOptions {
    pub timeout: Option<Duration>,
    pub cancel: Option<Arc<AtomicBool>>,
}

pub fn default_timeout_for_tool(tool: &RepairToolId) -> Duration {
    match tool {
        RepairToolId::SfcScan => Duration::from_secs(30 * 60),
        RepairToolId::DismCheckHealth => Duration::from_secs(15 * 60),
        RepairToolId::DismRestoreHealth => Duration::from_secs(45 * 60),
        RepairToolId::ChkdskScan => Duration::from_secs(30 * 60),
        RepairToolId::NetworkReset => Duration::from_secs(2 * 60),
        RepairToolId::RebuildIconCache | RepairToolId::MemoryDiagnostic => Duration::from_secs(60),
    }
}

pub async fn run_repair_tool<F>(
    tool: RepairToolId,
    running_lock: Arc<AtomicBool>,
    on_log: F,
) -> Result<RepairRunResult, String>
where
    F: FnMut(String) + Send,
{
    run_repair_tool_with_options(tool, running_lock, RepairRunOptions::default(), on_log).await
}

pub async fn run_repair_tool_with_options<F>(
    tool: RepairToolId,
    running_lock: Arc<AtomicBool>,
    options: RepairRunOptions,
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

    let timeout = options
        .timeout
        .unwrap_or_else(|| default_timeout_for_tool(&tool));
    let cancel = options.cancel.as_ref();

    match tool {
        RepairToolId::SfcScan => {
            if !is_elevated() {
                return Err("SFC /scannow exige privilégios de Administrador.".into());
            }
            on_log(">>> Executando: sfc /scannow (pode levar alguns minutos)...".into());
            let code = stream_process("sfc", &["/scannow"], timeout, cancel, &mut on_log).await?;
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
                timeout,
                cancel,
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
                timeout,
                cancel,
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
            let _ = stream_process("ipconfig", &["/flushdns"], timeout, cancel, &mut on_log).await;
            on_log(">>> Redefinindo Winsock: netsh winsock reset".into());
            let c1 = stream_process("netsh", &["winsock", "reset"], timeout, cancel, &mut on_log)
                .await?;
            on_log(">>> Redefinindo pilha TCP/IP: netsh int ip reset".into());
            let _ = stream_process(
                "netsh",
                &["int", "ip", "reset"],
                timeout,
                cancel,
                &mut on_log,
            )
            .await;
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
                if !local.trim().is_empty() {
                    let db = std::path::PathBuf::from(&local)
                        .join("Microsoft")
                        .join("Windows")
                        .join("Explorer");
                    let mut removed = 0usize;
                    if let Ok(entries) = std::fs::read_dir(&db) {
                        for e in entries.flatten() {
                            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                            if name.starts_with("iconcache")
                                && name.ends_with(".db")
                                && std::fs::remove_file(e.path()).is_ok()
                            {
                                removed += 1;
                            }
                        }
                    }
                    let _ = hidden_command("ie4uinit.exe").arg("-show").output();
                    on_log(format!(
                        ">>> {removed} arquivo(s) iconcache*.db atualizados e comando ie4uinit -show disparado."
                    ));
                }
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
            let code = stream_process("chkdsk", &["C:"], timeout, cancel, &mut on_log).await?;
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

async fn drain_pipe<R>(pipe: Option<R>, prefix: &'static str, tx: mpsc::Sender<String>)
where
    R: AsyncRead + Unpin,
{
    let Some(mut reader) = pipe else {
        return;
    };
    let mut chunk = [0u8; 4096];
    while let Ok(n) = reader.read(&mut chunk).await {
        if n == 0 {
            break;
        }
        let decoded = decode_windows_output(&chunk[..n]);
        for line in decoded.lines() {
            let clean = line.trim();
            if !clean.is_empty() {
                let msg = if prefix.is_empty() {
                    clean.to_string()
                } else {
                    format!("{prefix}{clean}")
                };
                if tx.send(msg).await.is_err() {
                    return;
                }
            }
        }
    }
}

async fn wait_for_cancel(cancel: Option<&Arc<AtomicBool>>) {
    let Some(flag) = cancel else {
        std::future::pending::<()>().await;
        return;
    };
    while !flag.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

enum StreamOutcome {
    Finished(std::io::Result<std::process::ExitStatus>),
    TimedOut,
    Cancelled,
}

async fn stream_process<F>(
    program: &str,
    args: &[&str],
    timeout: Duration,
    cancel: Option<&Arc<AtomicBool>>,
    on_log: &mut F,
) -> Result<i32, String>
where
    F: FnMut(String) + Send,
{
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(format!("Execução de '{program}' cancelada."));
    }

    let mut child = hidden_tokio_command(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Falha ao iniciar '{program}': {e}"))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (tx, mut rx) = mpsc::channel::<String>(256);
    let drain_stdout = drain_pipe(stdout, "", tx.clone());
    let drain_stderr = drain_pipe(stderr, "[stderr] ", tx);
    let forward_logs = async {
        while let Some(line) = rx.recv().await {
            on_log(line);
        }
    };

    let outcome = {
        let run_fut = async {
            tokio::join!(drain_stdout, drain_stderr, forward_logs);
            child.wait().await
        };
        tokio::pin!(run_fut);

        tokio::select! {
            res = &mut run_fut => StreamOutcome::Finished(res),
            _ = tokio::time::sleep(timeout) => StreamOutcome::TimedOut,
            _ = wait_for_cancel(cancel) => StreamOutcome::Cancelled,
        }
    };

    match outcome {
        StreamOutcome::Finished(res) => {
            let status = res.map_err(|e| format!("Erro aguardando '{program}': {e}"))?;
            Ok(status.code().unwrap_or(-1))
        }
        StreamOutcome::TimedOut => {
            let _ = child.kill().await;
            Err(format!(
                "Tempo limite excedido ({}s) ao executar '{program}'.",
                timeout.as_secs()
            ))
        }
        StreamOutcome::Cancelled => {
            let _ = child.kill().await;
            Err(format!("Execução de '{program}' cancelada."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stream_process_drains_large_stdout_and_stderr_without_deadlock() {
        // Emit >80 KB to BOTH stdout and stderr interleaved to verify concurrent pipe draining.
        let script = "$line = 'X' * 1024; 1..80 | ForEach-Object { [Console]::Out.WriteLine(\"OUT$_-$line\"); [Console]::Error.WriteLine(\"ERR$_-$line\") }";
        let mut logs = Vec::new();
        let code = stream_process(
            "powershell.exe",
            &["-NoProfile", "-NonInteractive", "-Command", script],
            Duration::from_secs(20),
            None,
            &mut |line| logs.push(line),
        )
        .await
        .expect("large concurrent stdout/stderr should not deadlock");

        assert_eq!(code, 0);
        let stdout_bytes: usize = logs
            .iter()
            .filter(|l| !l.starts_with("[stderr] "))
            .map(|l| l.len())
            .sum();
        let stderr_bytes: usize = logs
            .iter()
            .filter(|l| l.starts_with("[stderr] "))
            .map(|l| l.len())
            .sum();
        assert!(
            stdout_bytes > 65_536,
            "expected >64 KB stdout, got {stdout_bytes} bytes"
        );
        assert!(
            stderr_bytes > 65_536,
            "expected >64 KB stderr, got {stderr_bytes} bytes"
        );
    }

    #[tokio::test]
    async fn stream_process_enforces_timeout_and_kills_child() {
        let mut logs = Vec::new();
        let err = stream_process(
            "ping.exe",
            &["-n", "30", "127.0.0.1"],
            Duration::from_millis(300),
            None,
            &mut |line| logs.push(line),
        )
        .await
        .expect_err("long-running command should time out");

        assert!(
            err.contains("Tempo limite excedido"),
            "unexpected timeout error: {err}"
        );
    }

    #[tokio::test]
    async fn stream_process_respects_cancellation() {
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_trigger = Arc::clone(&cancel);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            cancel_trigger.store(true, Ordering::Relaxed);
        });

        let mut logs = Vec::new();
        let err = stream_process(
            "ping.exe",
            &["-n", "30", "127.0.0.1"],
            Duration::from_secs(15),
            Some(&cancel),
            &mut |line| logs.push(line),
        )
        .await
        .expect_err("cancelled command should abort");

        assert!(
            err.contains("cancelada"),
            "unexpected cancellation error: {err}"
        );
    }
}
