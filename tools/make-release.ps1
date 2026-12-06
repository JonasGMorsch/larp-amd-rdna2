# Builds larp.exe and puts together the ready-to-run Larp\ folder and its ZIP.
#
#   tools\make-release.ps1 -Version v1.0.0 -Vendor <folder> [-Repo owner/name] [-SkipBuild]
#
# -Vendor is a folder with the files this repository does not hold (third-party, own licenses):
#   fsr\  D3D12\D3D12Core.dll  msvcp140.dll  vcruntime140.dll  vcruntime140_1.dll  SDL3.dll
# They are copied into Larp\bin\ as they are. Never packaged: NVIDIA's DLSS (its license
# forbids subjecting it to an open-source license, and it does nothing on AMD cards) and
# D3D12SDKLayers.dll (Microsoft: the debug layer is not to be installed on users' machines).
#
# Out: out\Larp\ and out\larp-amd-rdna2-<Version>.zip with its .sha256. Nothing of the game, no
# cache\, data\ or logs\ ever goes in.
param(
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Vendor,
    [string]$Repo = '',
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$vendorItems = 'fsr', 'D3D12\D3D12Core.dll', 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll', 'SDL3.dll'
foreach ($item in $vendorItems) {
    if (-not (Test-Path (Join-Path $Vendor $item))) { throw "vendor folder lacks $item ($Vendor)" }
}

if (-not $SkipBuild) {
    cargo build --release -p larp
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
}
$targetDir = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
$exe = Join-Path $targetDir 'release\larp.exe'
if (-not (Test-Path $exe)) { throw "no $exe" }
# The build compiles shaders\replace\ into the repository's own target\shader-replace.
$replace = Join-Path $root 'target\shader-replace'
if (-not (Test-Path $replace)) { throw "no $replace (the build makes it)" }

$out = Join-Path $root 'out'
$larp = Join-Path $out 'Larp'
if (Test-Path $larp) { Remove-Item -Recurse -Force $larp }
New-Item -ItemType Directory -Force (Join-Path $larp 'bin\shader-replace') | Out-Null

Copy-Item -Recurse -Force (Join-Path $root 'package\*') $larp
Copy-Item -Force $exe (Join-Path $larp 'bin\larp.exe')
Copy-Item -Recurse -Force (Join-Path $replace '*') (Join-Path $larp 'bin\shader-replace')
$wideDir = Join-Path $larp 'bin\shader-replace\heap-2097152'
if (-not (Test-Path $wideDir) -or -not (Get-ChildItem $wideDir -Filter '*.dxil' -File)) {
    throw "missing wide-heap replacement shaders in $wideDir"
}
New-Item -ItemType Directory -Force (Join-Path $larp 'bin\D3D12') | Out-Null
foreach ($item in $vendorItems) {
    $parent = Split-Path -Parent $item
    $to = if ($parent) { Join-Path $larp "bin\$parent" } else { Join-Path $larp 'bin' }
    Copy-Item -Recurse -Force (Join-Path $Vendor $item) $to
}
Copy-Item -Force (Join-Path $root 'LICENSE') (Join-Path $larp 'LICENSE.txt')

# Only what the build made: never a shader translated from the title's own.
$destReplace = Join-Path $larp 'bin\shader-replace'
$foreign = Get-ChildItem $destReplace -Recurse -File | Where-Object {
    $rel = $_.FullName.Substring($destReplace.Length + 1)
    (-not (Test-Path (Join-Path $replace $rel))) -or ($_.Name -like '3e28ebd6128bd351*')
}
if ($foreign) { throw "not made by the build: $($foreign.Name -join ', ')" }
foreach ($bad in 'cache', 'data', 'logs', 'game-dir.txt', 'controls.ini', 'bin\dlss', 'bin\D3D12\D3D12SDKLayers.dll') {
    if (Test-Path (Join-Path $larp $bad)) { throw "$bad must not be packaged" }
}

$commit = (git rev-parse --short HEAD).Trim()
$dirty = if (git status --porcelain --untracked-files=no) { ' (with uncommitted changes)' } else { '' }
$hash = (Get-FileHash -Algorithm SHA256 (Join-Path $larp 'bin\larp.exe')).Hash
Set-Content -Encoding utf8 (Join-Path $larp 'BUILD.txt') "larp RDNA 2 build $Version - commit $commit$dirty - bin\larp.exe SHA-256 $hash"
$source = if ($Repo) { "https://github.com/$Repo/tree/$Version" } else { "(source repository) at commit $commit" }
Set-Content -Encoding utf8 (Join-Path $larp 'SOURCE.txt') @(
    'Complete source of bin\larp.exe (GPL-3.0-or-later):',
    $source,
    "commit $commit"
)

$zip = Join-Path $out "larp-amd-rdna2-$Version.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path $larp -DestinationPath $zip -CompressionLevel Optimal
$zipHash = (Get-FileHash -Algorithm SHA256 $zip).Hash
Set-Content -Encoding ascii "$zip.sha256" "$zipHash  $(Split-Path -Leaf $zip)"
Write-Host "made $zip"
Write-Host "SHA-256 $zipHash"
