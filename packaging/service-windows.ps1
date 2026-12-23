#Requires -RunAsAdministrator
param(
    [Parameter(Mandatory)][ValidateSet('install','uninstall')][string]$Action,
    [string]$Binary = (Join-Path $PSScriptRoot '..\target\release\zankyo.exe')
)
$ErrorActionPreference = 'Stop'
$name = 'AudioManagerDriverMonitor'
$folder = Join-Path $env:ProgramFiles $name
$exe = Join-Path $folder 'zankyo.exe'
$state = Join-Path $folder 'endpoints.json'
$service = Get-Service -Name $name -ErrorAction SilentlyContinue
if ($Action -eq 'uninstall') {
    if ($service) {
        Stop-Service -Name $name
        sc.exe delete $name
        if ($LASTEXITCODE -ne 0) { throw 'SCM removal failed' }
    }
    foreach ($path in @($exe,$state)) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    if ((Test-Path -LiteralPath $folder) -and !(Get-ChildItem -Force -LiteralPath $folder)) {
        Remove-Item -LiteralPath $folder
    }
    return
}
if ($service) { throw 'Uninstall the previous monitor before upgrading.' }
if (!(Test-Path -LiteralPath $Binary -PathType Leaf)) { throw "Build the release executable first: $Binary" }
New-Item -ItemType Directory -Path $folder -Force | Out-Null
Copy-Item -LiteralPath $Binary -Destination $exe -Force
New-Item -ItemType File -Path $state -Force | Out-Null
icacls.exe $state /grant '*S-1-5-19:(R,W)'
if ($LASTEXITCODE -ne 0) { throw 'Cannot grant LocalService access to endpoint status' }
New-Service -Name $name -DisplayName 'Zankyo Driver Monitor' -BinaryPathName ('"' + $exe + '" --service') -StartupType Disabled
sc.exe config $name obj= 'NT AUTHORITY\LocalService' start= auto
if ($LASTEXITCODE -ne 0) { throw 'Cannot configure LocalService identity' }
Start-Service -Name $name
