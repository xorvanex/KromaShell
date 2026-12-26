<#
.SYNOPSIS
    Runs the same verification checks as .github/workflows/ci.yml locally.
.PARAMETER SkipSettings
    Skips apps/settings pnpm test and build checks.
.PARAMETER OnlyFormat
    Runs only the antivirus workflow check and cargo fmt check.
#>
param(
    [switch]$SkipSettings,
    [switch]$OnlyFormat
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Invoke-Step {
    param(
        [string]$Name,
        [scriptblock]$Action
    )
    Write-Host "==> $Name" -ForegroundColor Cyan
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "$Name failed with exit code $LASTEXITCODE"
    }
}

if (Get-Command pwsh -ErrorAction SilentlyContinue) {
    $global:LASTEXITCODE = 0
    Invoke-Step 'Check release antivirus verification' {
        pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Test-ReleaseAntivirus.ps1')
    }
} elseif ($PSVersionTable.PSVersion.Major -ge 7) {
    $global:LASTEXITCODE = 0
    Invoke-Step 'Check release antivirus verification' {
        & (Join-Path $PSScriptRoot 'Test-ReleaseAntivirus.ps1')
    }
} else {
    Write-Warning 'PowerShell 7 (pwsh) not found; skipping Test-ReleaseAntivirus.ps1 (requires pwsh for utf8NoBOM).'
}

$global:LASTEXITCODE = 0
Invoke-Step 'cargo fmt --all --check' {
    cargo fmt --all --check
}

if ($OnlyFormat) {
    Write-Host 'Quick verification passed.' -ForegroundColor Green
    exit 0
}

if (-not $SkipSettings) {
    if (Get-Command pnpm -ErrorAction SilentlyContinue) {
        Push-Location (Join-Path $root 'apps/settings')
        try {
            $LASTEXITCODE = 0
            Invoke-Step 'pnpm lint (apps/settings)' { pnpm lint }
            $LASTEXITCODE = 0
            Invoke-Step 'pnpm test (apps/settings)' { pnpm test }
            $LASTEXITCODE = 0
            Invoke-Step 'pnpm build (apps/settings)' { pnpm build }
        } finally {
            Pop-Location
        }
    } else {
        Write-Warning 'pnpm not found in PATH; skipping apps/settings checks.'
    }
}

if (Get-Command link.exe -ErrorAction SilentlyContinue) {
    $LASTEXITCODE = 0
    Invoke-Step 'cargo clippy --workspace --all-targets -- -D warnings' {
        cargo clippy --workspace --all-targets -- -D warnings
    }
    $LASTEXITCODE = 0
    Invoke-Step 'cargo test --workspace' {
        cargo test --workspace
    }
} else {
    Write-Warning 'MSVC link.exe not found in PATH; run manual CI (gh workflow run ci.yml --ref <branch>) for clippy and tests.'
}

Write-Host 'Local checks completed.' -ForegroundColor Green
