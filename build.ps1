# Builds AeroHub.exe, AeroAura.exe (32 bit, for Aura Sync) and Aero-Setup.exe into dist\.
# Needs stable Rust (MSVC) with the i686-pc-windows-msvc target, the C++ tools for x64 and x86, and the Windows SDK.
param([string]$Out = 'dist')
$ErrorActionPreference = 'Stop'
$crate = Join-Path $PSScriptRoot 'source\aero'
$dir = if ([IO.Path]::IsPathRooted($Out)) { $Out } else { Join-Path $PSScriptRoot $Out }
# A few jobs at a time: the PC stays usable.
if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = '4' }
# The programs keep no trace of the folders of whoever builds them, and need nothing installed to run.
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { "$env:USERPROFILE\.rustup" }
$env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-feature=+crt-static', "--remap-path-prefix=$cargo=cargo", "--remap-path-prefix=$rustup=rustup", "--remap-path-prefix=$PSScriptRoot=aero") -join [char]0x1f
$t = Join-Path $crate 'target\dist'
function Invoke-Cargo { cargo @args --release --locked --target-dir $t; if ($LASTEXITCODE -ne 0) { throw "cargo $args failed" } }
Push-Location $crate
try {
    # Cargo reports progress on stderr: only the exit code counts.
    $ErrorActionPreference = 'Continue'
    Invoke-Cargo build --bin AeroHub --target x86_64-pc-windows-msvc
    Invoke-Cargo build --bin AeroAura --target i686-pc-windows-msvc
    $env:AERO_EXE = "$t\x86_64-pc-windows-msvc\release\AeroHub.exe"
    $env:AURA_EXE = "$t\i686-pc-windows-msvc\release\AeroAura.exe"
    Invoke-Cargo build --features setup --bin Aero-Setup --target x86_64-pc-windows-msvc
    $ErrorActionPreference = 'Stop'
} finally { Pop-Location }
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item $env:AERO_EXE, $env:AURA_EXE, "$t\x86_64-pc-windows-msvc\release\Aero-Setup.exe" $dir -Force
# Cargo has just checked that they match the source: the date says so too.
Get-ChildItem $dir -Filter *.exe | ForEach-Object { $_.LastWriteTime = Get-Date }
Write-Output "Ready: $dir"
