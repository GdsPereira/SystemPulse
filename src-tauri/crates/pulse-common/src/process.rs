use crate::{decode_windows_output, hidden_command};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::process::Stdio;
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::WaitForSingleObject;

const POWERSHELL_UTF8_PREAMBLE: &str =
    "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8;\n";

/// Structured result of an external command execution with timeout enforcement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOutput {
    pub status_code: Option<i32>,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// Runs a command hidden (`CREATE_NO_WINDOW`) with a strict timeout.
///
/// If the process does not finish within `timeout`, the process and its child
/// tree are terminated and `CommandOutput::timed_out` is set to `true`.
pub fn run_command_with_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<CommandOutput, String> {
    run_command_with_env_and_timeout(program, args, &[], timeout)
}

/// Runs a command hidden (`CREATE_NO_WINDOW`) with extra environment variables
/// and a strict timeout.
///
/// Stdout and stderr are drained concurrently on background threads so large
/// outputs cannot deadlock on full OS pipe buffers.
pub fn run_command_with_env_and_timeout(
    program: &str,
    args: &[&str],
    env_vars: &[(&str, &str)],
    timeout: Duration,
) -> Result<CommandOutput, String> {
    let mut cmd = hidden_command(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for &(key, val) in env_vars {
        cmd.env(key, val);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Falha ao iniciar processo '{program}': {e}"))?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stdout_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stderr_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    // Clamp below u32::MAX because 0xFFFF_FFFF is Win32 INFINITE.
    let wait_ms = timeout.as_millis().min((u32::MAX - 1) as u128) as u32;
    let wait_result = unsafe {
        let raw_handle = HANDLE(child.as_raw_handle());
        WaitForSingleObject(raw_handle, wait_ms)
    };

    let (status_code, success, timed_out) = if wait_result == WAIT_OBJECT_0 {
        let status = child
            .wait()
            .map_err(|e| format!("Falha ao aguardar processo '{program}': {e}"))?;
        (status.code(), status.success(), false)
    } else {
        kill_process_tree(child.id());
        let _ = child.kill();
        let status = child.wait().ok();
        (status.and_then(|s| s.code()), false, true)
    };

    let stdout_bytes = stdout_thread.join().unwrap_or_default();
    let stderr_bytes = stderr_thread.join().unwrap_or_default();

    Ok(CommandOutput {
        status_code,
        success,
        stdout: decode_clean(&stdout_bytes),
        stderr: decode_clean(&stderr_bytes),
        timed_out,
    })
}

/// Runs a PowerShell script safely using `-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand`.
///
/// Automatically prepends UTF-8 console/pipe encoding configuration so PT-BR
/// characters (`ç`, `ã`, `é`, etc.) are preserved without mojibake, and passes
/// dynamic values via `env_vars` (`$env:NAME`) rather than string interpolation.
pub fn run_powershell_script(
    script: &str,
    env_vars: &[(&str, &str)],
    timeout: Duration,
) -> Result<CommandOutput, String> {
    let full_script = format!("{POWERSHELL_UTF8_PREAMBLE}{script}");
    let encoded = encode_utf16le_base64(&full_script);
    let args = [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-EncodedCommand",
        encoded.as_str(),
    ];
    run_command_with_env_and_timeout("powershell.exe", &args, env_vars, timeout)
}

/// Strips control characters and newlines, collapsing whitespace into single
/// spaces for safe single-line descriptions and UI labels.
pub fn sanitize_single_line(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_was_space = true;

    for ch in input.chars() {
        if matches!(ch, '\r' | '\n' | '\t') || ch.is_whitespace() {
            if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
        } else if !ch.is_control() {
            out.push(ch);
            last_was_space = false;
        }
    }

    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Encodes a string as UTF-16LE Base64, matching PowerShell's `-EncodedCommand` format.
pub fn encode_utf16le_base64(input: &str) -> String {
    let mut utf16le = Vec::with_capacity(input.len() * 2);
    for unit in input.encode_utf16() {
        utf16le.extend_from_slice(&unit.to_le_bytes());
    }
    base64_encode(&utf16le)
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn decode_clean(bytes: &[u8]) -> String {
    let decoded = decode_windows_output(bytes);
    decoded
        .strip_prefix('\u{FEFF}')
        .unwrap_or(&decoded)
        .to_string()
}

fn kill_process_tree(pid: u32) {
    let pid_str = pid.to_string();
    let _ = hidden_command("taskkill")
        .args(["/F", "/T", "/PID", &pid_str])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::{
        encode_utf16le_base64, run_command_with_timeout, run_powershell_script,
        sanitize_single_line,
    };
    use std::time::{Duration, Instant};

    #[test]
    fn encodes_utf16le_base64_correctly() {
        // Known PowerShell -EncodedCommand vector for "Write-Output 'ok'"
        assert_eq!(
            encode_utf16le_base64("Write-Output 'ok'"),
            "VwByAGkAdABlAC0ATwB1AHQAcAB1AHQAIAAnAG8AawAnAA=="
        );
        // Simple ASCII check: "hi" -> [0x68, 0x00, 0x69, 0x00] -> "aABpAA=="
        assert_eq!(encode_utf16le_base64("hi"), "aABpAA==");
        // PT-BR UTF-16LE check: "çãé" -> [0xE7, 0x00, 0xE3, 0x00, 0xE9, 0x00] -> "5wDjAOkA"
        assert_eq!(encode_utf16le_base64("çãé"), "5wDjAOkA");
        assert_eq!(encode_utf16le_base64(""), "");
    }

    #[test]
    fn sanitizes_single_line_preserving_pt_br() {
        assert_eq!(
            sanitize_single_line("  Atualização\r\nde\tdriver\x00\x07  concluída!  \n"),
            "Atualização de driver concluída!"
        );
        assert_eq!(sanitize_single_line("\r\n\t\x1b"), "");
    }

    #[test]
    fn slow_command_times_out_and_kills_child() {
        let start = Instant::now();
        // ping -n 6 127.0.0.1 takes ~5 seconds if not terminated.
        let result = run_command_with_timeout(
            "ping.exe",
            &["-n", "6", "127.0.0.1"],
            Duration::from_millis(300),
        )
        .expect("ping command should spawn");
        let elapsed = start.elapsed();

        assert!(result.timed_out, "expected command to time out");
        assert!(!result.success, "timed-out command must not report success");
        assert!(
            elapsed < Duration::from_secs(3),
            "expected timeout kill well before 5s ping finishes, took {:?}",
            elapsed
        );
    }

    #[test]
    fn powershell_preserves_pt_br_utf8_and_env_vars_safely() {
        let payload = "Otimização: ação, é, ã, õ; $(throw 'nao_executar')";
        let out = run_powershell_script(
            "Write-Output $env:SP_TEST_MSG",
            &[("SP_TEST_MSG", payload)],
            Duration::from_secs(10),
        )
        .expect("powershell script should run");

        assert!(!out.timed_out, "powershell should not time out");
        assert!(
            out.success,
            "powershell should succeed, stderr: {}",
            out.stderr
        );
        assert_eq!(out.stdout.trim(), payload);
    }
}
