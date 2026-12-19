$ErrorActionPreference = "Stop"

$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$winLibs = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\BrechtSanders.WinLibs*" -Directory -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName "mingw64\bin" } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1

$extraPaths = @()
if (Test-Path $cargoBin) { $extraPaths += $cargoBin }
if ($winLibs) { $extraPaths += $winLibs }
if ($extraPaths.Count -gt 0) {
    $env:PATH = ($extraPaths -join ";") + ";" + $env:PATH
}

Set-Location $PSScriptRoot
npx tauri dev
