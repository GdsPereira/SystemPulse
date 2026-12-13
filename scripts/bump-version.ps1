<#
.SYNOPSIS
    Synchronizes the SystemPulse SemVer version across package.json,
    src-tauri/tauri.conf.json, and src-tauri/Cargo.toml.

.PARAMETER Version
    Target semantic version (e.g. 0.2.0 or 1.0.0-beta.1).

.EXAMPLE
    .\scripts\bump-version.ps1 -Version 0.2.0
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Version
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$semverPattern = '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$'
if ($Version -notmatch $semverPattern) {
    throw "Invalid SemVer '$Version'. Expected MAJOR.MINOR.PATCH (optional -prerelease/+build)."
}

$repoRoot = Split-Path -Parent $PSScriptRoot
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Update-FileRegex {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Pattern,
        [Parameter(Mandatory = $true)][string]$Replacement
    )

    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "Required file not found: $Path"
    }

    $content = [System.IO.File]::ReadAllText($Path, $utf8NoBom)
    $regex = New-Object System.Text.RegularExpressions.Regex(
        $Pattern,
        [System.Text.RegularExpressions.RegexOptions]::Multiline
    )

    if (-not $regex.IsMatch($content)) {
        throw "Version pattern not found in $Path"
    }

    $updated = $regex.Replace($content, $Replacement, 1)
    [System.IO.File]::WriteAllText($Path, $updated, $utf8NoBom)
}

$packageJsonPath = Join-Path $repoRoot 'package.json'
$tauriConfPath = Join-Path $repoRoot 'src-tauri\tauri.conf.json'
$cargoTomlPath = Join-Path $repoRoot 'src-tauri\Cargo.toml'

Update-FileRegex `
    -Path $packageJsonPath `
    -Pattern '("version"\s*:\s*)"[^"]+"' `
    -Replacement "`${1}`"$Version`""

Update-FileRegex `
    -Path $tauriConfPath `
    -Pattern '("version"\s*:\s*)"[^"]+"' `
    -Replacement "`${1}`"$Version`""

Update-FileRegex `
    -Path $cargoTomlPath `
    -Pattern '(?s)(\[workspace\.package\][^\[]*?version\s*=\s*)"[^"]+"' `
    -Replacement "`${1}`"$Version`""

Write-Host "Synchronized version to $Version across:"
Write-Host "  - $packageJsonPath"
Write-Host "  - $tauriConfPath"
Write-Host "  - $cargoTomlPath"
