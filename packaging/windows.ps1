# Packaging only. Build the application with cargo build --release first.
param([string] $Binary, [string] $Compiler, [string] $OutputDir)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (!$Binary) { $Binary = Join-Path $root 'target\release\Anchor.exe' }
if (!$OutputDir) { $OutputDir = Join-Path $root 'dist' }
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version\s*=\s*"(\d+\.\d+\.\d+)"').Matches[0].Groups[1].Value
if (!$Compiler) {
    $installed = Get-Command makensis.exe -ErrorAction SilentlyContinue
    if ($installed) { $Compiler = $installed.Source }
    elseif (Test-Path "${env:ProgramFiles(x86)}\NSIS\makensis.exe") {
        $Compiler = "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
    } else {
        $cache = "$root\target\AnchorBuild"
        if (Test-Path "$env:LOCALAPPDATA\AnchorBuild\nsis-3.08\makensis.exe") { $cache = "$env:LOCALAPPDATA\AnchorBuild" }
        $Compiler = "$cache\nsis-3.08\makensis.exe"
        if (!(Test-Path -LiteralPath $Compiler)) {
            New-Item -ItemType Directory -Path $cache -Force | Out-Null
            $url = 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3/nsis-3.zip'
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile "$cache\nsis.zip"
            if ((Get-FileHash "$cache\nsis.zip").Hash -ne '1BB9FC85EE5B220D3869325DBB9D191DFE6537070F641C30FBB275C97051FD0C') {
                throw 'NSIS archive SHA-256 mismatch'
            }
            Expand-Archive "$cache\nsis.zip" -DestinationPath $cache -Force
        }
    }
}
$destination = (New-Item -ItemType Directory -Path $OutputDir -Force).FullName
$file = Join-Path $destination "Anchor-Setup-$version.exe"
& "$PSScriptRoot\runtime.ps1" -OutputDir $destination
& $Compiler "/DRUNTIME=$destination\runtime" '/V3' "/DVERSION=$version" "/DOUTPUT=$file" "/DPAYLOAD=$Binary" "$PSScriptRoot\Anchor.nsi"
if ($LASTEXITCODE -ne 0) { throw "NSIS failed: $LASTEXITCODE" }
Get-FileHash -LiteralPath $file | Format-List
