# Publishes the version written in Cargo.toml: checks, builds, tags and uploads. Nothing goes out if a check fails.
#   -Prova   does everything except pushing and publishing
param([switch]$Prova)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$v = (Select-String 'source\aero\Cargo.toml' -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$tag = "v$v"
$note = [regex]::Match([IO.File]::ReadAllText("$PSScriptRoot\CHANGELOG.md"), "(?ms)^## $([regex]::Escape($v))\s*?`$(.*?)(?=^## |\z)").Groups[1].Value.Trim()
if (-not $note) { throw "CHANGELOG.md says nothing about $v" }
if (git status --porcelain) { throw 'There are changes not committed yet' }
if (git tag --list $tag) { throw "$tag already exists: raise the version in Cargo.toml" }
$d = "$PSScriptRoot\dist"
foreach ($f in 'AeroHub.exe', 'AeroAura.exe', 'Aero-Setup.exe') {
    if (-not (Test-Path "$d\$f")) { throw "$f is missing: run build.ps1" }
    if ((Get-Item "$d\$f").LastWriteTime -lt (Get-ChildItem 'source\aero\src', 'source\aero\lingue', 'source\aero\Cargo.toml', 'source\aero\build.rs' -Recurse -File | Sort-Object LastWriteTime | Select-Object -Last 1).LastWriteTime) { throw "$f is older than the source: run build.ps1" }
    # No trace of the folders and the user name of whoever builds it.
    $t = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$d\$f"))
    foreach ($x in "\Users\$env:USERNAME", "$env:USERNAME\", $PSScriptRoot) { if ($t.Contains($x) -or $t.Contains(-join ($x.ToCharArray() | ForEach-Object { "$_`0" }))) { throw "$f contains a path of this PC: $x" } }
}
$zip = "$d\Aero-Portable.zip"
$tmp = "$d\Aero"
if (Test-Path $tmp) { Remove-Item $tmp -Recurse }
New-Item -ItemType Directory $tmp | Out-Null
Copy-Item "$d\AeroHub.exe", "$d\AeroAura.exe", LICENSE, THIRD-PARTY.md $tmp
Compress-Archive $tmp $zip -Force
Remove-Item $tmp -Recurse
$file = 'Aero-Setup.exe', 'Aero-Portable.zip', 'AeroHub.exe', 'AeroAura.exe'
$note += "`n`n**Which file?** ``Aero-Setup.exe`` installs Aero. ``Aero-Portable.zip`` needs no installation. The two loose programs are for the built-in updater.`n`n| File | SHA-256 |`n|---|---|`n" + (($file | ForEach-Object { "| $_ | ``$((Get-FileHash "$d\$_").Hash.ToLower())`` |" }) -join "`n")
[IO.File]::WriteAllText("$d\notes.md", $note)
if ($Prova) { Write-Output "All good, nothing published. Notes in $d\notes.md"; return }
$nome = 'Aero ' + (Get-Item "$d\AeroHub.exe").VersionInfo.ProductVersion
$ErrorActionPreference = 'Continue'
git tag $tag
# With the account of the GitHub CLI: no window asking to sign in.
$env:GIT_TERMINAL_PROMPT = '0'
git -c credential.helper= -c 'credential.https://github.com.helper=' -c 'credential.helper=!gh auth git-credential' push origin HEAD $tag; if ($LASTEXITCODE) { throw 'Push failed' }
gh release create $tag ($file | ForEach-Object { "$d\$_" }) --title $nome --notes-file "$d\notes.md" --latest
if ($LASTEXITCODE) { throw 'Release failed' }
