#Requires -RunAsAdministrator
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('Install','Uninstall')][string]$Action,
    [switch]$Stream,
    [string]$Package = (Join-Path $PSScriptRoot 'package')
)
$ErrorActionPreference = 'Stop'
$channels = 'Global','Game','Chat','Media','Aux','Microphone'
if ($Stream -or $Action -eq 'Uninstall') { $channels += 'Stream' }
if ($Action -eq 'Uninstall') {
    $channels += 1..16 | ForEach-Object { 'Custom{0:D2}' -f $_ }
}
$reboot = $false

function Invoke-AudioPnp {
    & "$env:SystemRoot\System32\pnputil.exe" @args
    if ($LASTEXITCODE -eq 3010) { $script:reboot = $true }
    elseif ($LASTEXITCODE -ne 0) { throw "PnP failed: $args ($LASTEXITCODE)" }
}

$known = @{}
Get-PnpDevice | Where-Object { $_.InstanceId -like 'ROOT\ZANKYO*' } | ForEach-Object {
    $known[$_.InstanceId] = $_
}
$legacy = 'ROOT\ZankyoMaster\0000'
if ($known.ContainsKey($legacy)) {
    $ids = (Get-PnpDeviceProperty -InstanceId $legacy -KeyName DEVPKEY_Device_HardwareIds).Data
    if ($ids -notcontains 'ROOT\ZankyoMaster') { throw "Unexpected device at $legacy" }
}
$missing = @()
foreach ($channel in $channels) {
    $hardware = "ROOT\Zankyo$channel"
    $id = "$hardware\0000"
    if (-not $known.ContainsKey($id)) { $missing += $channel; continue }
    $ids = (Get-PnpDeviceProperty -InstanceId $id -KeyName DEVPKEY_Device_HardwareIds).Data
    if ($ids -notcontains $hardware) { throw "Unexpected device at $id" }
}

if ($Action -eq 'Uninstall') {
    if ($known.ContainsKey($legacy)) { Invoke-AudioPnp /remove-device $legacy }
    foreach ($channel in $channels) {
        if ($channel -notin $missing) { Invoke-AudioPnp /remove-device "ROOT\Zankyo$channel\0000" }
    }
    Get-WindowsDriver -Online | Where-Object {
        $_.ProviderName -eq 'Zankyo' -and $_.ClassName -eq 'MEDIA' -and
        [IO.Path]::GetFileName($_.OriginalFileName) -eq 'zankyoaudio.inf' -and $_.Driver -match '^oem\d+\.inf$'
    } | ForEach-Object { Invoke-AudioPnp /delete-driver $_.Driver }
    if ($reboot) { Write-Warning 'Windows needs to restart to finish removing Zankyo Audio.' }
    return
}

foreach ($extension in 'inf','cat','sys') {
    $file = Join-Path $Package "zankyoaudio.$extension"
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing driver file: $file" }
}
$signature = Get-AuthenticodeSignature -LiteralPath (Join-Path $Package 'zankyoaudio.cat')
if ($signature.Status -ne 'Valid') { throw "Invalid Zankyo Audio catalog signature: $($signature.Status)" }
$inf = Join-Path $Package 'zankyoaudio.inf'
Invoke-AudioPnp /add-driver $inf /install

if (-not ('Zankyo.AudioSetup' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

namespace Zankyo {
    public static class AudioSetup {
        [StructLayout(LayoutKind.Sequential)]
        struct DevInfo {
            public uint Size;
            public Guid ClassGuid;
            public uint DevInst;
            public UIntPtr Reserved;
        }
        [DllImport("setupapi.dll", SetLastError = true)]
        static extern IntPtr SetupDiCreateDeviceInfoList(ref Guid mediaClass, IntPtr parent);
        [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        static extern bool SetupDiCreateDeviceInfo(IntPtr set, string instance, ref Guid mediaClass,
            string description, IntPtr parent, uint flags, ref DevInfo info);
        [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        static extern bool SetupDiSetDeviceRegistryProperty(IntPtr set, ref DevInfo info,
            uint property, byte[] data, uint bytes);
        [DllImport("setupapi.dll", SetLastError = true)]
        static extern bool SetupDiCallClassInstaller(uint function, IntPtr set, ref DevInfo info);
        [DllImport("setupapi.dll")]
        static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
        [DllImport("newdev.dll", SetLastError = true)]
        static extern bool DiInstallDevice(IntPtr parent, IntPtr set, ref DevInfo info,
            IntPtr driver, uint flags, out bool reboot);

        static void Check(bool success) {
            if (!success) throw new Win32Exception(Marshal.GetLastWin32Error());
        }

        public static bool Create(string channel) {
            var media = new Guid("4d36e96c-e325-11ce-bfc1-08002be10318");
            IntPtr set = SetupDiCreateDeviceInfoList(ref media, IntPtr.Zero);
            Check(set != new IntPtr(-1));
            var info = new DevInfo { Size = (uint)Marshal.SizeOf(typeof(DevInfo)) };
            const uint SPDRP_HARDWAREID = 1, SPDRP_FRIENDLYNAME = 12;
            const uint DIF_REGISTERDEVICE = 0x19, DIF_REMOVE = 5;
            try {
                string hardware = @"ROOT\Zankyo" + channel;
                string name = "Zankyo - " + channel;
                Check(SetupDiCreateDeviceInfo(set, hardware + @"\0000", ref media, name,
                    IntPtr.Zero, 0, ref info));
                byte[] ids = Encoding.Unicode.GetBytes(hardware + "\0\0");
                byte[] label = Encoding.Unicode.GetBytes(name + "\0");
                Check(SetupDiSetDeviceRegistryProperty(set, ref info, SPDRP_HARDWAREID, ids, (uint)ids.Length));
                Check(SetupDiSetDeviceRegistryProperty(set, ref info, SPDRP_FRIENDLYNAME, label, (uint)label.Length));
                Check(SetupDiCallClassInstaller(DIF_REGISTERDEVICE, set, ref info));
                try {
                    bool reboot;
                    Check(DiInstallDevice(IntPtr.Zero, set, ref info, IntPtr.Zero, 0, out reboot));
                    return reboot;
                } catch {
                    SetupDiCallClassInstaller(DIF_REMOVE, set, ref info);
                    throw;
                }
            } finally {
                SetupDiDestroyDeviceInfoList(set);
            }
        }
    }
}
'@
}
$created = @()
try {
    foreach ($channel in $missing) {
        if ([Zankyo.AudioSetup]::Create($channel)) { $reboot = $true }
        $created += $channel
    }
    if ($reboot) { Write-Warning 'Restart Windows to finish installing Zankyo Audio.'; return }
    foreach ($channel in $channels) {
        $id = "ROOT\Zankyo$channel\0000"
        $device = Get-PnpDevice -InstanceId $id
        $service = (Get-PnpDeviceProperty -InstanceId $id -KeyName DEVPKEY_Device_Service).Data
        if ($device.Status -ne 'OK' -or $service -ne 'ZankyoAudio') {
            throw "Cannot start $id ($($device.Status), $service)"
        }
    }
    if ($known.ContainsKey($legacy)) { Invoke-AudioPnp /remove-device $legacy }
} catch {
    foreach ($channel in $created) {
        try { Invoke-AudioPnp /remove-device "ROOT\Zankyo$channel\0000" }
        catch { Write-Warning $_ }
    }
    throw
}
