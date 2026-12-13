use pulse_common::{decode_windows_output, hidden_command};
use std::path::Path;
use std::process::Stdio;

fn combine_output_streams(stdout: &[u8], stderr: &[u8]) -> String {
    let mut text = decode_windows_output(stdout).trim().to_string();
    let stderr = decode_windows_output(stderr);
    if !stderr.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(stderr.trim());
    }
    text
}

fn output_text(output: &std::process::Output) -> String {
    combine_output_streams(&output.stdout, &output.stderr)
}

fn format_upgrade_list_output(
    success: bool,
    exit_code: Option<i32>,
    text: String,
) -> Result<String, String> {
    if text.is_empty() {
        return Ok("winget não encontrou aplicativos com atualização disponível.".into());
    }
    if success {
        Ok(text)
    } else {
        Err(format!("winget encerrou com código {exit_code:?}: {text}"))
    }
}

fn format_installed_list_output(text: String) -> String {
    if text.is_empty() {
        "winget não retornou aplicativos instalados.".into()
    } else {
        text
    }
}

fn parse_winget_manifest_package_count(manifest: &str) -> Result<usize, String> {
    let json: serde_json::Value = serde_json::from_str(manifest)
        .map_err(|e| format!("O manifesto retornado pelo winget não é JSON válido: {e}"))?;
    Ok(json
        .get("Packages")
        .and_then(serde_json::Value::as_array)
        .map(Vec::len)
        .unwrap_or(0))
}

pub fn list_available_upgrades() -> Result<String, String> {
    let output = hidden_command("winget")
        .args(["upgrade", "--accept-source-agreements", "--disable-interactivity"])
        .stdout(Stdio::piped()).stderr(Stdio::piped()).output()
        .map_err(|e| format!("Não foi possível iniciar winget: {e}. Verifique se o Instalador de Aplicativo está instalado."))?;
    let text = output_text(&output);
    format_upgrade_list_output(output.status.success(), output.status.code(), text)
}

pub fn upgrade_package(package_id: &str) -> Result<String, String> {
    let id = validate_id(package_id)?;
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
    Ok(format_installed_list_output(text))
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
    let package_count = parse_winget_manifest_package_count(&manifest)?;
    Ok(format!(
        "Manifesto de reinstalação salvo em {}. {package_count} pacotes exportados. Aplicativos fora do catálogo winget podem não constar.",
        output_path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_id_accepts_valid_winget_identifiers_and_trims() {
        assert_eq!(
            validate_id("Microsoft.VisualStudioCode").unwrap(),
            "Microsoft.VisualStudioCode"
        );
        assert_eq!(validate_id("  7zip.7zip  ").unwrap(), "7zip.7zip");
        assert_eq!(
            validate_id("Python.Python.3_12-beta").unwrap(),
            "Python.Python.3_12-beta"
        );
        let max_len = "a".repeat(128);
        assert_eq!(validate_id(&max_len).unwrap(), max_len);
    }

    #[test]
    fn validate_id_rejects_empty_whitespace_and_overlong_ids() {
        for invalid in ["", "   ", "\t\n", &"a".repeat(129)] {
            let err = validate_id(invalid).expect_err("expected invalid ID");
            assert_eq!(
                err,
                "ID inválido. Use o identificador exato exibido pelo winget."
            );
        }
    }

    #[test]
    fn validate_id_rejects_shell_metacharacters_spaces_and_non_ascii() {
        for invalid in [
            "Git.Git; calc.exe",
            "Git.Git && whoami",
            "Git Git",
            "Git/Git",
            "Git.Git\n--force",
            "Aplicação.Teste",
            "\"Git.Git\"",
        ] {
            assert!(
                validate_id(invalid).is_err(),
                "expected rejection for {invalid:?}"
            );
        }
    }

    #[test]
    fn combine_output_streams_merges_and_trims_stdout_and_stderr() {
        assert_eq!(
            combine_output_streams(b"  Nome  ID  Versao  \r\n", b""),
            "Nome  ID  Versao"
        );
        assert_eq!(
            combine_output_streams(b"Linha 1\n", b"  Aviso de fonte  \r\n"),
            "Linha 1\nAviso de fonte"
        );
        assert_eq!(
            combine_output_streams(b"", b"   Erro de rede   "),
            "Erro de rede"
        );
        assert_eq!(
            combine_output_streams("Atualização concluída".as_bytes(), b"   "),
            "Atualização concluída"
        );
    }

    #[test]
    fn format_upgrade_list_output_handles_empty_success_and_failure() {
        let empty = format_upgrade_list_output(true, Some(0), String::new()).unwrap();
        assert!(empty.contains("não encontrou aplicativos"));

        let table = "Name\tId\tVersion\tAvailable\nGit\tGit.Git\t2.43.0\t2.44.0".to_string();
        assert_eq!(
            format_upgrade_list_output(true, Some(0), table.clone()).unwrap(),
            table
        );

        let err = format_upgrade_list_output(false, Some(-1978335189), "Sem atualizações".into())
            .expect_err("non-zero exit with output must fail");
        assert!(err.contains("-1978335189"));
        assert!(err.contains("Sem atualizações"));
    }

    #[test]
    fn format_installed_list_output_handles_empty_and_populated() {
        assert_eq!(
            format_installed_list_output(String::new()),
            "winget não retornou aplicativos instalados."
        );
        assert_eq!(
            format_installed_list_output("7zip.7zip 24.09".into()),
            "7zip.7zip 24.09"
        );
    }

    #[test]
    fn parse_winget_manifest_package_count_handles_valid_missing_and_invalid_json() {
        let manifest =
            r#"{"Packages":[{"PackageIdentifier":"Git.Git"},{"PackageIdentifier":"7zip.7zip"}]}"#;
        assert_eq!(parse_winget_manifest_package_count(manifest).unwrap(), 2);

        assert_eq!(parse_winget_manifest_package_count("{}").unwrap(), 0);
        assert_eq!(
            parse_winget_manifest_package_count(r#"{"Packages":null}"#).unwrap(),
            0
        );

        let err = parse_winget_manifest_package_count("{invalid")
            .expect_err("malformed manifest JSON must fail");
        assert!(err.contains("O manifesto retornado pelo winget não é JSON válido"));
    }
}
