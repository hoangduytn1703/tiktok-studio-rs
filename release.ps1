param(
    [Parameter(Mandatory = $true)]
    [string]$Version,
    [string]$Notes = "Bug fixes and performance improvements.",
    [switch]$SkipGitPush
)

$ErrorActionPreference = "Stop"

$cleanVer = $Version.Trim().TrimStart("v", "V")
if ($cleanVer -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version must match semantic version format X.Y.Z (e.g. 1.0.1)"
}
$tag = "v$cleanVer"

# Ensure Rust + WinLibs MinGW-w64 are in PATH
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

Write-Host "[1/6] Updating version to $cleanVer in package.json, Cargo.toml, and tauri.conf.json..."
$pkgPath = Join-Path $PSScriptRoot "package.json"
$pkgRaw = Get-Content $pkgPath -Raw
$pkgRaw = $pkgRaw -replace '"version":\s*"[^"]+"', "`"version`": `"$cleanVer`""
Set-Content -Path $pkgPath -Value $pkgRaw -NoNewline

$cargoPath = Join-Path $PSScriptRoot "src-tauri\Cargo.toml"
$cargoRaw = Get-Content $cargoPath -Raw
$cargoRaw = [regex]::Replace($cargoRaw, '(?m)^version\s*=\s*"[^"]+"', "version = `"$cleanVer`"", 1)
Set-Content -Path $cargoPath -Value $cargoRaw -NoNewline

$tauriConfPath = Join-Path $PSScriptRoot "src-tauri\tauri.conf.json"
$tauriRaw = Get-Content $tauriConfPath -Raw
$tauriRaw = $tauriRaw -replace '"version":\s*"[^"]+"', "`"version`": `"$cleanVer`""
Set-Content -Path $tauriConfPath -Value $tauriRaw -NoNewline

Write-Host "[2/6] Building frontend bundle (npm run build)..."
npm run build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[3/6] Building optimized Rust release binary..."
Push-Location (Join-Path $PSScriptRoot "src-tauri")
cargo build --release --features custom-protocol
$buildCode = $LASTEXITCODE
Pop-Location
if ($buildCode -ne 0) { exit $buildCode }

Write-Host "[4/6] Staging portable binary, zip package, and latest.json manifest..."
$portableDir = Join-Path $PSScriptRoot "portable"
$distDir = Join-Path $PSScriptRoot "release_dist"
New-Item -ItemType Directory -Force -Path $portableDir | Out-Null
New-Item -ItemType Directory -Force -Path $distDir | Out-Null

$exeSrc = Join-Path $PSScriptRoot "src-tauri\target\release\tiktok-studio-rs.exe"
$dllSrc = Join-Path $PSScriptRoot "src-tauri\target\release\WebView2Loader.dll"
$exePortable = Join-Path $portableDir "tiktok-studio-rs.exe"
$dllPortable = Join-Path $portableDir "WebView2Loader.dll"

try {
    Copy-Item $exeSrc $exePortable -Force -ErrorAction Stop
    if (Test-Path $dllSrc) {
        Copy-Item $dllSrc $dllPortable -Force -ErrorAction Stop
    }
} catch {
    Write-Warning "Skipping portable\tiktok-studio-rs.exe overwrite because the app is currently running (close it or click Update in-app)."
}

$exeRelease = Join-Path $distDir "tiktok-studio-rs.exe"
Copy-Item $exeSrc $exeRelease -Force

$hashObj = Get-FileHash -Path $exeRelease -Algorithm SHA256
$sha256 = $hashObj.Hash.ToLower()
$sizeBytes = (Get-Item $exeRelease).Length

# Build clean portable zip for first-time installation
$zipStage = Join-Path $distDir "stage_zip"
if (Test-Path $zipStage) { Remove-Item $zipStage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $zipStage | Out-Null
Copy-Item $exeRelease (Join-Path $zipStage "tiktok-studio-rs.exe") -Force
if (Test-Path $dllPortable) {
    Copy-Item $dllPortable (Join-Path $zipStage "WebView2Loader.dll") -Force
}
$zipPath = Join-Path $distDir "TikTok-Studio-RS-$tag-Windows-Portable.zip"
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
Compress-Archive -Path "$zipStage\*" -DestinationPath $zipPath -Force
Remove-Item $zipStage -Recurse -Force

# Detect owner/repo from git remote
$remoteUrl = (git remote get-url origin 2>$null)
$repoSlug = "hoangduytn1703/tiktok-studio-rs"
if ($remoteUrl -match 'github\.com[:/]([^/]+/[^/.]+)') {
    $repoSlug = $Matches[1]
}

$pubDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
$manifest = [ordered]@{
    version    = $cleanVer
    pub_date   = $pubDate
    notes      = $Notes
    url        = "https://github.com/$repoSlug/releases/download/$tag/tiktok-studio-rs.exe"
    sha256     = $sha256
    size_bytes = $sizeBytes
}
$manifestPath = Join-Path $distDir "latest.json"
$manifest | ConvertTo-Json -Depth 4 | Set-Content -Path $manifestPath -Encoding UTF8

Write-Host "Prepared artifacts:"
Write-Host "  EXE: $exeRelease ($([math]::Round($sizeBytes / 1MB, 2)) MB, sha256=$sha256)"
Write-Host "  ZIP: $zipPath"
Write-Host "  Manifest: $manifestPath"

if ($SkipGitPush) {
    Write-Host "[5/6] SkipGitPush enabled. Done."
    exit 0
}

Write-Host "[5/6] Committing version bump and pushing tag $tag..."
git add package.json src-tauri/Cargo.toml src-tauri/tauri.conf.json src-tauri/Cargo.lock
$pending = git status --porcelain
if ($pending) {
    git commit -m "chore(release): bump version to $tag"
}
git push origin main

Write-Host "[6/6] Publishing GitHub Release $tag via gh CLI..."
gh release create $tag `
    $exeRelease `
    $manifestPath `
    $zipPath `
    --title "TikTok Studio RS $tag" `
    --notes $Notes

Write-Host "Release $tag published successfully! Clients can now click Update in-app."
