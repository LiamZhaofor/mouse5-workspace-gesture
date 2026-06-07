param(
    [ValidateSet("test", "build", "run", "check", "driver-build", "driver-install", "driver-status", "driver-reset", "driver-swipe-left", "driver-swipe-right", "driver-swipe-both", "driver-agent-left", "driver-agent-right")]
    [string]$Task = "check"
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
Set-Location $repo

function Get-MSBuild {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $found = & $vswhere -latest -products * -requires Microsoft.Component.MSBuild -find "MSBuild\**\Bin\MSBuild.exe" | Select-Object -First 1
        if ($found) {
            return $found
        }
    }

    $fallback = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\18\BuildTools\MSBuild\Current\Bin\MSBuild.exe"
    if (Test-Path $fallback) {
        return $fallback
    }

    throw "MSBuild.exe was not found. Install Visual Studio Build Tools C++ workload and WDK integration."
}

function Get-DriverMSBuild {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $instances = & $vswhere -all -products * -requires Microsoft.Component.MSBuild -format json | ConvertFrom-Json
        foreach ($instance in $instances) {
            $installPath = $instance.installationPath
            $vcRoot = Join-Path $installPath "MSBuild\Microsoft\VC"
            $toolset = Get-ChildItem -Path $vcRoot -Recurse -Directory -ErrorAction SilentlyContinue |
                Where-Object { $_.FullName -match "PlatformToolsets\\WindowsKernelModeDriver10\.0$" } |
                Select-Object -First 1
            if ($toolset) {
                $msbuild = Join-Path $installPath "MSBuild\Current\Bin\MSBuild.exe"
                if (Test-Path $msbuild) {
                    return $msbuild
                }
            }
        }
    }

    $vs2022 = "C:\BuildTools\MSBuild\Current\Bin\MSBuild.exe"
    if (Test-Path $vs2022) {
        return $vs2022
    }

    return Get-MSBuild
}

switch ($Task) {
    "test" { cargo test --workspace }
    "build" { cargo build -p mouse5-win-agent }
    "run" { cargo run -p mouse5-win-agent }
    "check" { cargo check --workspace }
    "driver-build" {
        $msbuild = Get-DriverMSBuild
        # The 26100 WDK can be installed without the x86 InfVerif DLL expected by the
        # VS2022 package verifier task. Keep the real driver build enabled and run
        # standalone x64 infverif during validation instead.
        & $msbuild "$repo\driver\vhf-touchpad\mouse5-vhf-touchpad.vcxproj" /p:Configuration=Debug /p:Platform=x64 /p:SkipPackageVerification=true
        if ($LASTEXITCODE -ne 0) {
            exit $LASTEXITCODE
        }
    }
    "driver-install" {
        & "$PSScriptRoot\install-driver-dev.ps1"
    }
    "driver-status" { cargo run -p mouse5-win-driver-smoke -- status }
    "driver-reset" { cargo run -p mouse5-win-driver-smoke -- reset }
    "driver-swipe-left" { cargo run -p mouse5-win-driver-smoke -- swipe-left }
    "driver-swipe-right" { cargo run -p mouse5-win-driver-smoke -- swipe-right }
    "driver-swipe-both" { cargo run -p mouse5-win-driver-smoke -- swipe-both }
    "driver-agent-left" { cargo run -p mouse5-win-driver-smoke -- agent-left }
    "driver-agent-right" { cargo run -p mouse5-win-driver-smoke -- agent-right }
}
