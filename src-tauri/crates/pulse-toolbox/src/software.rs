use pulse_common::{decode_windows_output, hidden_command};
use std::path::Path;
use std::process::Stdio;

fn output_text(output: &std::process::Output) -> String {
    let mut text = decode_windows_output(&output.stdout);
    let stderr = decode_windows_output(&output.stderr);
    if !stderr.trim().is_empty() {
        text.push('\n');
        text.push_str(stderr.trim());
    }
    text.trim().to_string()
}

pub fn list_available_upgrades() -> Result<String, String> {
    let output = hidden_command("winget")
        .args(["upgrade", "--accept-source-agreements", "--disable-interactivity"])
        .stdout(Stdio::piped()).stderr(Stdio::piped()).output()
        .map_err(|e| format!("Não foi possível iniciar winget: {e}. Verifique se o Instalador de Aplicativo está instalado."))?;
    let text = output_text(&output);
    if text.is_empty() {
        return Ok("winget não encontrou aplicativos com atualização disponível.".into());
    }
    if output.status.success() {
        Ok(text)
    } else {
        Err(format!(
            "winget encerrou com código {:?}: {text}",
            output.status.code()
        ))
    }
}

pub fn upgrade_package(package_id: &str) -> Result<String, String> {
    let id = package_id.trim();
    if id.is_empty()
        || id.len() > 128
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err("ID inválido. Use o identificador exato exibido pelo winget.".into());
    }
    let output = hidden_command("winget")
        .args([
            "upgrade",
            "--id",
            id,
            "--exact",
            "--accept-source-agreements",
            "--accept-package-agreements",
            "--disable-interactivity",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Não foi possível iniciar winget: {e}"))?;
    let text = output_text(&output);
    if output.status.success() {
        Ok(text)
    } else {
        Err(format!(
            "winget encerrou com código {:?}: {text}",
            output.status.code()
        ))
    }
}

fn validate_id(package_id: &str) -> Result<&str, String> {
    let id = package_id.trim();
    if id.is_empty()
        || id.len() > 128
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err("ID inválido. Use o identificador exato exibido pelo winget.".into());
    }
    Ok(id)
}

fn run_action(args: &[&str]) -> Result<String, String> {
    let output = hidden_command("winget")
        .args(args)
        .stdout(Stdio::piped()).stderr(Stdio::piped()).output()
        .map_err(|e| format!("Não foi possível iniciar winget: {e}. Verifique se o Instalador de Aplicativo está instalado."))?;
    let text = output_text(&output);
    if output.status.success() {
        Ok(text)
    } else {
        Err(format!(
            "winget encerrou com código {:?}: {text}",
            output.status.code()
        ))
    }
}

pub fn list_installed_packages() -> Result<String, String> {
    let text = run_action(&[
        "list",
        "--accept-source-agreements",
        "--disable-interactivity",
    ])?;
    if text.is_empty() {
        Ok("winget não retornou aplicativos instalados.".into())
    } else {
        Ok(text)
    }
}

pub fn install_package(package_id: &str) -> Result<String, String> {
    let id = validate_id(package_id)?;
    run_action(&[
        "install",
        "--id",
        id,
        "--exact",
        "--source",
        "winget",
        "--accept-source-agreements",
        "--accept-package-agreements",
        "--disable-interactivity",
    ])
}

pub fn uninstall_package(package_id: &str) -> Result<String, String> {
    let id = validate_id(package_id)?;
    run_action(&[
        "uninstall",
        "--id",
        id,
        "--exact",
        "--source",
        "winget",
        "--accept-source-agreements",
        "--disable-interactivity",
    ])
}

pub fn export_reinstall_manifest(output_path: &Path) -> Result<String, String> {
    let parent = output_path
        .parent()
        .ok_or_else(|| "Caminho do backup inválido.".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("Não foi possível criar a pasta de backups: {e}"))?;
    let output_arg = output_path.to_string_lossy().to_string();
    let result = run_action(&[
        "export",
        "--output",
        &output_arg,
        "--include-versions",
        "--accept-source-agreements",
        "--disable-interactivity",
    ])?;
    if !output_path.is_file() {
        return Err(format!("winget não criou o manifesto de backup. {result}"));
    }
    let manifest = std::fs::read_to_string(output_path)
        .map_err(|e| format!("Não foi possível validar o manifesto gerado: {e}"))?;
    let json: serde_json::Value = serde_json::from_str(&manifest)
        .map_err(|e| format!("O manifesto retornado pelo winget não é JSON válido: {e}"))?;
    let package_count = json
        .get("Packages")
        .and_then(serde_json::Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    Ok(format!(
        "Manifesto de reinstalação salvo em {}. {package_count} pacotes exportados. Aplicativos fora do catálogo winget podem não constar.",
        output_path.display()
    ))
}
