# Stage only the Windows x64 SDK runtime and license notices from the pinned wheel.
param([string]$OutputDir)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (!$OutputDir) { $OutputDir = Join-Path $root 'dist' }
$runtime = (New-Item -ItemType Directory -Force -Path (Join-Path $OutputDir 'runtime')).FullName
$wheel = Join-Path $root 'target\dsh.whl'
$url = 'https://files.pythonhosted.org/packages/08/8b/14c50463b89eb3da57555e471ed0a1051a85d4bb48da967fe6538f5c1082/deepseek_harness_runtime_bin-0.3.0rc2-py3-none-win_amd64.whl'
$expected = '869FA6783AAF9034771276C6550729380BE4CB2414C80A53F5443F076EE1884C'
if (!(Test-Path -LiteralPath $wheel)) {
    New-Item -ItemType Directory -Force -Path "$root\target" | Out-Null
    try {
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile "$wheel.$PID.tmp"
        if ((Get-FileHash -LiteralPath "$wheel.$PID.tmp").Hash -ne $expected) { throw 'Invalid DSH download' }
        Move-Item -LiteralPath "$wheel.$PID.tmp" -Destination $wheel
    } finally {
        Remove-Item -LiteralPath "$wheel.$PID.tmp" -ErrorAction SilentlyContinue
    }
}
if ((Get-FileHash -LiteralPath $wheel).Hash -ne $expected) { throw "DSH wheel SHA-256 mismatch: $wheel" }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($wheel)
try {
    $licenses = 'deepseek_harness_runtime_bin-0.3.0rc2.dist-info/licenses'
    foreach ($name in @(
        'deepseek_harness_runtime/runtime/deepseek-harness-sdk-runtime-win-x64.exe'
        "$licenses/LICENSE"
        "$licenses/THIRD_PARTY_NOTICES.md"
    )) {
        $entry = $zip.GetEntry($name)
        if (!$entry) { throw "Missing wheel entry: $name" }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $runtime $entry.Name), $true)
    }
} finally { $zip.Dispose() }
