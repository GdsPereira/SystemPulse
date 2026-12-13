use pulse_common::{decode_windows_output, hidden_command};
use serde::{Deserialize, Serialize};
use std::process::Stdio;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUpdateItem {
    pub update_id: String,
    pub title: String,
    pub kb_ids: Vec<String>,
    pub downloaded: bool,
    pub mandatory: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsUpdateInstallResult {
    pub update_id: String,
    pub result_code: i32,
    pub reboot_required: bool,
    pub message: String,
}

fn powershell(script: &str) -> Result<String, String> {
    let output = hidden_command("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "RemoteSigned",
            "-Command",
            script,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Não foi possível iniciar a busca do Windows Update: {e}"))?;
    if !output.status.success() {
        let err = decode_windows_output(&output.stderr);
        return Err(if err.trim().is_empty() {
            "Windows Update Agent retornou erro.".into()
        } else {
            err.trim().into()
        });
    }
    Ok(decode_windows_output(&output.stdout).trim().to_owned())
}

pub fn search_updates() -> Result<Vec<WindowsUpdateItem>, String> {
    let script = r#"$ErrorActionPreference='Stop'; $s=New-Object -ComObject Microsoft.Update.Session; $q=$s.CreateUpdateSearcher(); $r=$q.Search("IsInstalled=0 and Type='Software' and IsHidden=0"); $items=@(); foreach($u in $r.Updates){$items += [pscustomobject]@{update_id=$u.Identity.UpdateID;title=$u.Title;kb_ids=@($u.KBArticleIDs);downloaded=[bool]$u.IsDownloaded;mandatory=[bool]$u.IsMandatory;size_bytes=[int64]$u.MaxDownloadSize}}; ConvertTo-Json -InputObject @($items) -Depth 3 -Compress"#;
    let raw = powershell(script)?;
    if raw.is_empty() || raw == "null" {
        return Ok(Vec::new());
    }
    serde_json::from_str(&raw).map_err(|e| format!("Resposta do Windows Update inválida: {e}"))
}

pub fn install_update(update_id: &str) -> Result<WindowsUpdateInstallResult, String> {
    let id = update_id.trim();
    if id.len() != 36
        || !id.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
    {
        return Err("Identificador de atualização inválido.".into());
    }
    let script = format!(
        r#"$ErrorActionPreference='Stop'; $id='{id}'; $s=New-Object -ComObject Microsoft.Update.Session; $q=$s.CreateUpdateSearcher(); $r=$q.Search("IsInstalled=0 and Type='Software' and IsHidden=0"); $u=$null; foreach($candidate in $r.Updates){{if($candidate.Identity.UpdateID -eq $id){{$u=$candidate;break}}}}; if(!$u){{throw 'A atualização não está mais disponível. Verifique novamente.'}}; if(!$u.EulaAccepted){{[void]$u.AcceptEula()}}; $c=New-Object -ComObject Microsoft.Update.UpdateColl; [void]$c.Add($u); $d=$s.CreateUpdateDownloader(); $d.Updates=$c; $dr=$d.Download(); if($dr.ResultCode -notin 2,3){{throw "Download falhou (código $($dr.ResultCode))."}}; $i=$s.CreateUpdateInstaller(); $i.Updates=$c; $ir=$i.Install(); [pscustomobject]@{{update_id=$id;result_code=[int]$ir.ResultCode;reboot_required=[bool]$ir.RebootRequired;message=$u.Title}} | ConvertTo-Json -Compress"#
    );
    let raw = powershell(&script)?;
    let result: WindowsUpdateInstallResult =
        serde_json::from_str(&raw).map_err(|e| format!("Resultado da instalação inválido: {e}"))?;
    if !matches!(result.result_code, 2 | 3) {
        return Err(format!(
            "A instalação da atualização terminou com código {}.",
            result.result_code
        ));
    }
    Ok(result)
}
