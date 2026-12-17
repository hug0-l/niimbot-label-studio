# Removes the native NIIMBOT D11 Pro printer queue, driver package and port
# monitor.  Run from an elevated PowerShell.
param(
    [string]$PrinterName = 'NIIMBOT D11 Pro'
)

$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this script from an elevated (Administrator) PowerShell.'
}

$driverName = 'NIIMBOT D11 Pro Label Printer'
Get-Printer -ErrorAction SilentlyContinue | Where-Object {
    $_.DriverName -eq $driverName -or $_.Name -eq $PrinterName
} | ForEach-Object { Remove-Printer -Name $_.Name -ErrorAction SilentlyContinue }
Remove-PrinterDriver -Name $driverName -ErrorAction SilentlyContinue

Stop-Service Spooler -Force -ErrorAction SilentlyContinue
for ($i = 0; $i -lt 40; $i++) {
    if ((Get-Service Spooler).Status -eq 'Stopped') { break }
    Start-Sleep -Milliseconds 200
}
Remove-Item 'HKLM:\SYSTEM\CurrentControlSet\Control\Print\Monitors\Niimbot Port' -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item 'C:\Windows\System32\NiimbotPortMonitor.dll' -Force -ErrorAction SilentlyContinue
Remove-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Ports' -Name 'NIIMBOT_NATIVE' -ErrorAction SilentlyContinue
Start-Service Spooler
Start-Sleep -Milliseconds 600

for ($round = 0; $round -lt 10; $round++) {
    $out = & pnputil.exe /enum-drivers 2>&1 | Out-String
    $blocks = $out -split "(?m)^\s*$"
    $oems = @()
    foreach ($block in $blocks) {
        if ($block -match '(?m)Original Name:\s*niimbotlabel\.inf' -and
            $block -match '(?m)Published Name:\s*(oem\d+\.inf)') {
            $oems += $Matches[1]
        }
    }
    if (-not $oems) { break }
    foreach ($oem in $oems) { & pnputil.exe /delete-driver $oem /force 2>&1 | Out-Null }
}

Remove-Item 'HKLM:\SOFTWARE\NIIMBOT\NativeDriver' -Force -ErrorAction SilentlyContinue
Write-Output 'NIIMBOT native print driver removed.'
