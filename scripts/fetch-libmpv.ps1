# Fetch libmpv-2.dll (mpv-dev Windows x64 build by shinchiro) into src-tauri/mpv/ before building.
# The DLL is ~118 MB, above GitHub's 100 MB blob limit, so it is not stored in git.
# Usage:  pwsh scripts/fetch-libmpv.ps1   (optionally set $env:HTTPS_PROXY for GitHub access)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root 'src-tauri\mpv\libmpv-2.dll'
if ((Test-Path $dest) -and ((Get-Item $dest).Length -gt 100MB)) { Write-Host 'libmpv already present:' $dest; exit 0 }
$ver = '20261210'
$asset = 'mpv-dev-x86_64-20261210-git-afd386480c.7z'
$url = "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/$ver/$asset"
$tmp = Join-Path $root 'target\mpvdl'
New-Item -ItemType Directory -Force -Path $tmp, (Split-Path -Parent $dest) | Out-Null
$archive = Join-Path $tmp 'mpv-dev.7z'
if (-not (Test-Path $archive) -or ((Get-Item $archive).Length -lt 10MB)) {
  Write-Host 'Downloading' $url
  & curl.exe -L --retry 3 -sS -o $archive $url
  if ($LASTEXITCODE -ne 0) { throw 'download failed' }
}
$extract = Join-Path $root 'target\mpvdev'
New-Item -ItemType Directory -Force -Path $extract | Out-Null
& tar.exe -xf $archive -C $extract
if ($LASTEXITCODE -ne 0) { throw 'extract failed (bsdtar/libarchive with 7z support required)' }
Copy-Item (Join-Path $extract 'libmpv-2.dll') $dest -Force
Write-Host 'libmpv-2.dll ready:' $dest ((Get-Item $dest).Length)
