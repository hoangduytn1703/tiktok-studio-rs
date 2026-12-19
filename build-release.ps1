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
npm run build
Set-Location (Join-Path $PSScriptRoot "src-tauri")
cargo build --release --features custom-protocol
$portableDir = Join-Path $PSScriptRoot "portable"
New-Item -ItemType Directory -Force -Path $portableDir | Out-Null
Copy-Item "target\release\tiktok-studio-rs.exe" (Join-Path $portableDir "tiktok-studio-rs.exe") -Force
Copy-Item "target\release\WebView2Loader.dll" (Join-Path $portableDir "WebView2Loader.dll") -Force
Write-Host "Portable release ready at: $portableDir\tiktok-studio-rs.exe"
