param(
    [string]$PackageDir = "",
    [string]$DevconPath = "C:\Program Files (x86)\Windows Kits\10\Tools\10.0.26100.0\x64\devcon.exe",
    [string]$HardwareId = "Root\Mouse5VirtualTouchpad",
    [bool]$EnableTestSigning = $true,
    [string]$LogPath = ""
)

$ErrorActionPreference = "Stop"

$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($PackageDir)) {
    $PackageDir = Join-Path $repo "driver\vhf-touchpad\x64\Debug\mouse5-vhf-touchpad"
}
if ([string]::IsNullOrWhiteSpace($LogPath)) {
    $LogPath = Join-Path $repo "driver-install-dev.log"
}

Start-Transcript -Path $LogPath -Force | Out-Null
try {
    function Get-Mouse5InstanceIds {
        Get-PnpDevice -Class HIDClass -ErrorAction SilentlyContinue |
            Where-Object {
                $_.FriendlyName -eq "Mouse5 Virtual Precision Touchpad" -and
                $_.InstanceId -like "ROOT\HIDCLASS\*"
            } |
            Select-Object -ExpandProperty InstanceId
    }

    $principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw "install-driver-dev.ps1 must be run as Administrator."
    }

    $resolvedPackageDir = (Resolve-Path -LiteralPath $PackageDir).Path
    $infPath = Join-Path $resolvedPackageDir "mouse5-vhf-touchpad.inf"
    $sysPath = Join-Path $resolvedPackageDir "mouse5-vhf-touchpad.sys"
    $catPath = Join-Path $resolvedPackageDir "mouse5-vhf-touchpad.cat"
    $certPath = Join-Path (Split-Path -Parent $resolvedPackageDir) "mouse5-vhf-touchpad.cer"

    foreach ($requiredPath in @($infPath, $sysPath, $catPath, $certPath, $DevconPath)) {
        if (-not (Test-Path -LiteralPath $requiredPath)) {
            throw "Required file was not found: $requiredPath"
        }
    }

    Write-Host "Package: $resolvedPackageDir"
    Write-Host "Certificate: $certPath"
    Write-Host "DevCon: $DevconPath"

    Write-Host "Removing existing Mouse5 root devices..."
    $instanceIds = @(Get-Mouse5InstanceIds)
    foreach ($instanceId in $instanceIds) {
        Write-Host "Removing $instanceId"
        & pnputil /remove-device $instanceId /subtree
        if ($LASTEXITCODE -ne 0) {
            throw "pnputil /remove-device failed for $instanceId with exit code $LASTEXITCODE."
        }
    }

    Write-Host "Importing test certificate into LocalMachine Root..."
    Import-Certificate -FilePath $certPath -CertStoreLocation Cert:\LocalMachine\Root | Format-List Subject, Thumbprint

    Write-Host "Importing test certificate into LocalMachine TrustedPublisher..."
    Import-Certificate -FilePath $certPath -CertStoreLocation Cert:\LocalMachine\TrustedPublisher | Format-List Subject, Thumbprint

    if ($EnableTestSigning) {
        Write-Host "Enabling Windows TestSigning..."
        & bcdedit /set testsigning on
        if ($LASTEXITCODE -ne 0) {
            throw "bcdedit /set testsigning on failed with exit code $LASTEXITCODE. If Secure Boot blocks this, disable Secure Boot or enable Test Mode manually."
        }
    }

    Write-Host "Adding driver package with pnputil..."
    & pnputil /add-driver $infPath /install
    if ($LASTEXITCODE -ne 0) {
        throw "pnputil failed with exit code $LASTEXITCODE."
    }

    $instanceIds = @(Get-Mouse5InstanceIds)
    if ($instanceIds.Count -eq 0) {
        Write-Host "Creating root-enumerated device with devcon..."
        & $DevconPath install $infPath $HardwareId
        if ($LASTEXITCODE -ne 0) {
            throw "devcon install failed with exit code $LASTEXITCODE."
        }
    } else {
        Write-Host "Driver package matched existing device(s); restarting instead of creating a duplicate."
        foreach ($instanceId in $instanceIds) {
            Write-Host "Restarting $instanceId"
            & pnputil /restart-device $instanceId
        }
    }

    Write-Host "Enumerating installed Mouse5 device..."
    & pnputil /enum-devices /deviceid $HardwareId

    Write-Host "Install script completed."
}
finally {
    Stop-Transcript | Out-Null
}
