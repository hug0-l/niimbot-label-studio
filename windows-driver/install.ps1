# Builds and installs the native NIIMBOT D11 Pro print driver.
#
# Must be run from an elevated PowerShell.  It builds the port monitor DLL,
# signs the Unidrv minidriver package with a local test certificate, registers
# the port monitor and driver package, and creates the "NIIMBOT D11 Pro"
# printer queue on the NIIMBOT_NATIVE port.
param(
    [string]$BuildTools = 'C:\BuildTools',
    [string]$PrinterName = 'NIIMBOT D11 Pro',
    [string]$SignCertSubject = 'CN=NIIMBOT Community Test Driver',
    [switch]$Rebuild
)

$ErrorActionPreference = 'Stop'

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this script from an elevated (Administrator) PowerShell.'
}

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$pkg = Join-Path $root 'niimbot-unidrv'
$inf = Join-Path $pkg 'NiimbotLabel.inf'
$cat = Join-Path $pkg 'niimbotlabel.cat'
$monitorSrc = Join-Path $root 'NiimbotPortMonitor.cpp'
$monitorDef = Join-Path $root 'NiimbotPortMonitor.def'
$monitorDll = Join-Path $root 'NiimbotPortMonitor.dll'
$driverName = 'NIIMBOT D11 Pro Label Printer'
$portName = 'NIIMBOT_NATIVE'

$kitsBin = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Directory |
    Where-Object { $_.Name -match '^10\.' } |
    Sort-Object Name -Descending | Select-Object -First 1
if (-not $kitsBin) { throw 'Windows Kits 10 bin directory not found.' }
$inf2cat = Join-Path $kitsBin.FullName 'x86\Inf2Cat.exe'
$signtool = Join-Path $kitsBin.FullName 'x64\signtool.exe'
foreach ($tool in @($inf2cat, $signtool)) {
    if (-not (Test-Path $tool)) { throw "Required tool not found: $tool" }
}

# 1. Build the port monitor DLL (x64) unless a prebuilt DLL is shipped and no
#    rebuild was requested (end-user driver packages bundle the DLL).
if ($Rebuild -or -not (Test-Path $monitorDll)) {
    $vcvars = Join-Path $BuildTools 'VC\Auxiliary\Build\vcvars64.bat'
    if (-not (Test-Path $vcvars)) { throw "vcvars64.bat not found: $vcvars (install VS Build Tools or ship NiimbotPortMonitor.dll)" }
    $buildCmd = 'call "' + $vcvars + '" >nul && cd /d "' + $root + '" && ' +
        'cl /nologo /O2 /LD /EHsc /DUNICODE /D_UNICODE NiimbotPortMonitor.cpp ' +
        '/link /DEF:NiimbotPortMonitor.def /OUT:NiimbotPortMonitor.dll ' +
        'winspool.lib user32.lib advapi32.lib'
    cmd /c $buildCmd
    if ($LASTEXITCODE -ne 0) { throw 'Failed to build NiimbotPortMonitor.dll.' }
}
if (-not (Test-Path $monitorDll)) { throw 'NiimbotPortMonitor.dll was not produced.' }

# 2. Ensure a local test-signing certificate exists and is trusted.
$cert = Get-ChildItem Cert:\CurrentUser\My |
    Where-Object { $_.Subject -eq $SignCertSubject -and $_.HasPrivateKey } |
    Select-Object -First 1
if (-not $cert) {
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $SignCertSubject `
        -CertStoreLocation 'Cert:\CurrentUser\My' -KeyUsage DigitalSignature `
        -KeyAlgorithm RSA -KeyLength 2048 -HashAlgorithm SHA256 -NotAfter (Get-Date).AddYears(3)
}
$pfx = Join-Path $env:TEMP 'niimbot-native-sign.pfx'
$cer = Join-Path $env:TEMP 'niimbot-native-sign.cer'
$pfxPassword = 'niimbot'
$secure = ConvertTo-SecureString -String $pfxPassword -AsPlainText -Force
Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $secure -Force | Out-Null
Export-Certificate -Cert $cert -FilePath $cer -Force | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation 'Cert:\LocalMachine\Root' | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation 'Cert:\LocalMachine\TrustedPublisher' | Out-Null

# 3. Rebuild and sign the driver catalog.
Get-ChildItem $pkg -Filter '*.cat' -ErrorAction SilentlyContinue | Remove-Item -Force
& $inf2cat /driver:$pkg /os:10_X64,10_19H1_X64,10_VB_X64 /verbose
if ($LASTEXITCODE -ne 0) { throw 'Inf2Cat failed.' }
& $signtool sign /f $pfx /p $pfxPassword /fd SHA256 /v $cat
if ($LASTEXITCODE -ne 0) { throw 'Signing the driver catalog failed.' }

# 4. Remove queues and the previous driver/package.
Get-Printer -ErrorAction SilentlyContinue | Where-Object {
    $_.DriverName -eq $driverName -or $_.Name -eq $PrinterName
} | ForEach-Object { Remove-Printer -Name $_.Name -ErrorAction SilentlyContinue }
Remove-PrinterDriver -Name $driverName -ErrorAction SilentlyContinue

Stop-Service Spooler -Force -ErrorAction SilentlyContinue
for ($i = 0; $i -lt 40; $i++) {
    if ((Get-Service Spooler).Status -eq 'Stopped') { break }
    Start-Sleep -Milliseconds 200
}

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

# 5. Install the port monitor and its port registration.
Copy-Item $monitorDll 'C:\Windows\System32\NiimbotPortMonitor.dll' -Force
$monitorKey = 'HKLM:\SYSTEM\CurrentControlSet\Control\Print\Monitors\Niimbot Port'
New-Item -Path $monitorKey -Force | Out-Null
Set-ItemProperty -Path $monitorKey -Name 'Driver' -Value 'C:\Windows\System32\NiimbotPortMonitor.dll'
New-Item -Path (Join-Path $monitorKey 'Ports\NIIMBOT_NATIVE') -Force | Out-Null
New-Item -Path 'C:\ProgramData\NIIMBOT' -ItemType Directory -Force | Out-Null
Remove-ItemProperty -Path 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Ports' -Name $portName -ErrorAction SilentlyContinue

Start-Service Spooler
Start-Sleep -Milliseconds 800

# 6. Stage and install the Unidrv driver package.
$add = & pnputil.exe /add-driver $inf 2>&1 | Out-String
if ($LASTEXITCODE -ne 0) { throw "pnputil add-driver failed:`n$add" }
Add-PrinterDriver -Name $driverName

# 7. Create the printer queue.  The spooler currently requires the port name
#    to be present in the legacy Ports list while Add-Printer validates it, but
#    that entry makes the Local Monitor own the port.  Add it temporarily, then
#    remove it and restart the spooler so only our port monitor owns it.
$portsReg = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Ports'
New-ItemProperty -Path $portsReg -Name $portName -Value '' -PropertyType String -Force | Out-Null
Restart-Service Spooler -Force
Start-Sleep -Milliseconds 1000
try {
    Add-Printer -Name $PrinterName -DriverName $driverName -PortName $portName -ErrorAction Stop
} finally {
    Remove-ItemProperty -Path $portsReg -Name $portName -ErrorAction SilentlyContinue
    Restart-Service Spooler -Force
    Start-Sleep -Milliseconds 1000
}

# 8. Clear test-only switches; the port monitor will auto-detect the pair.
$configKey = 'HKLM:\SOFTWARE\NIIMBOT\NativeDriver'
New-Item -Path $configKey -Force | Out-Null
Remove-ItemProperty -Path $configKey -Name 'DryRun' -ErrorAction SilentlyContinue
Remove-ItemProperty -Path $configKey -Name 'DumpSpool' -ErrorAction SilentlyContinue

Get-Printer -Name $PrinterName | Select-Object Name, DriverName, PortName, PrinterStatus | Format-List
Get-PrinterPort -Name $portName | Select-Object Name, PortMonitor | Format-List
