param(
    [string]$VsInstallPath = "C:\BuildTools",
    [string]$WdkRoot = "C:\Program Files (x86)\Windows Kits\10\",
    [string]$WdkBuildFolder = "10.0.26100.0",
    [string]$VCToolsInstallDir = ""
)

$ErrorActionPreference = "Stop"

$vcToolsRoot = Join-Path $VsInstallPath "VC\Tools\MSVC"
if ([string]::IsNullOrWhiteSpace($VCToolsInstallDir)) {
    $VCToolsInstallDir = Get-ChildItem -Path $vcToolsRoot -Directory -ErrorAction Stop |
        Sort-Object Name -Descending |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not $VCToolsInstallDir.EndsWith("\")) {
    $VCToolsInstallDir = "$VCToolsInstallDir\"
}

$vcHostX86X64 = Join-Path $VCToolsInstallDir "bin\HostX86\x64"
$vcHostX64X64 = Join-Path $VCToolsInstallDir "bin\HostX64\x64"

foreach ($requiredPath in @(
    (Join-Path $vcHostX86X64 "cl.exe"),
    (Join-Path $vcHostX64X64 "cl.exe")
)) {
    if (-not (Test-Path $requiredPath)) {
        throw "Required WDK/VC file was not found: $requiredPath"
    }
}

$toolsetRoot = Join-Path $VsInstallPath "MSBuild\Microsoft\VC\v170\Platforms\x64\PlatformToolsets\WindowsKernelModeDriver10.0"
$platformImportAfterRoot = Join-Path $VsInstallPath "MSBuild\Microsoft\VC\v170\Platforms\x64\ImportAfter\Default"
New-Item -ItemType Directory -Force -Path $toolsetRoot | Out-Null
New-Item -ItemType Directory -Force -Path $platformImportAfterRoot | Out-Null

$toolsetProps = @'
<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <PropertyGroup>
    <IsKernelModeToolset>true</IsKernelModeToolset>
    <VCToolsInstallDir Condition="'$(VCToolsInstallDir)' == ''">__VC_TOOLS_INSTALL_DIR__</VCToolsInstallDir>
    <VC_ExecutablePath_x86_x64 Condition="'$(VC_ExecutablePath_x86_x64)' == ''">__VC_HOST_X86_X64__</VC_ExecutablePath_x86_x64>
    <VC_ExecutablePath_x64_x64 Condition="'$(VC_ExecutablePath_x64_x64)' == ''">__VC_HOST_X64_X64__</VC_ExecutablePath_x64_x64>
    <CLToolPath Condition="'$(CLToolPath)' == ''">__VC_HOST_X86_X64__\</CLToolPath>
    <ExecutablePath>__VC_HOST_X86_X64__;__VC_HOST_X64_X64__;$(ExecutablePath)</ExecutablePath>
  </PropertyGroup>

  <Import Project="$(VCTargetsPath)\Microsoft.Cpp.MSVC.Toolset.x64.props" />
  <Import Project="$(_PlatformFolder)Platform.Common.props" />
</Project>
'@

$toolsetTargets = @'
<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <PropertyGroup>
    <IsKernelModeToolset>true</IsKernelModeToolset>
  </PropertyGroup>

  <Import Project="$(VCTargetsPath)\Microsoft.CppCommon.targets" />
  <Import Project="$(VCTargetsPath)\Microsoft.Cpp.WindowsSDK.targets" />
  <Import Project="$(WDKContentRoot)build\$(WDKBuildFolder)\x64\ImportAfter\WDK.x64.WindowsDriverCommonToolset.Platform.Targets" />
  <Import Project="$(WDKContentRoot)build\$(WDKBuildFolder)\WindowsDriver.Common.targets" />
</Project>
'@

$platformProps = @'
<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <PropertyGroup Condition="'$(PlatformToolset)' == 'WindowsKernelModeDriver10.0'">
    <IsKernelModeToolset>true</IsKernelModeToolset>
    <WDKContentRoot Condition="'$(WDKContentRoot)' == ''">C:\Program Files (x86)\Windows Kits\10\</WDKContentRoot>
    <WDKBuildFolder Condition="'$(WDKBuildFolder)' == ''">10.0.26100.0</WDKBuildFolder>
    <MatchingSdkPresent>true</MatchingSdkPresent>
    <MatchingWdkPresent>true</MatchingWdkPresent>
  </PropertyGroup>

  <Import Condition="'$(IsKernelModeToolset)' == 'true'" Project="$(WDKContentRoot)build\$(WDKBuildFolder)\WindowsDriver.Default.props" />
  <Import Condition="'$(IsKernelModeToolset)' == 'true'" Project="$(WDKContentRoot)build\$(WDKBuildFolder)\x64\WindowsKernelModeDriver\WDK.x64.WindowsKernelModeDriver.props" />
  <Import Condition="'$(IsKernelModeToolset)' == 'true'" Project="$(WDKContentRoot)build\$(WDKBuildFolder)\x64\ImportAfter\WDK.x64.WindowsKernelModeDriver.Platform.props" />
</Project>
'@

$toolsetProps = $toolsetProps.Replace("C:\Program Files (x86)\Windows Kits\10\", $WdkRoot)
$toolsetProps = $toolsetProps.Replace("10.0.26100.0", $WdkBuildFolder)
$toolsetProps = $toolsetProps.Replace("__VC_TOOLS_INSTALL_DIR__", $VCToolsInstallDir)
$toolsetProps = $toolsetProps.Replace("__VC_HOST_X86_X64__", $vcHostX86X64)
$toolsetProps = $toolsetProps.Replace("__VC_HOST_X64_X64__", $vcHostX64X64)
$toolsetTargets = $toolsetTargets.Replace("C:\Program Files (x86)\Windows Kits\10\", $WdkRoot)
$toolsetTargets = $toolsetTargets.Replace("10.0.26100.0", $WdkBuildFolder)
$platformProps = $platformProps.Replace("C:\Program Files (x86)\Windows Kits\10\", $WdkRoot)
$platformProps = $platformProps.Replace("10.0.26100.0", $WdkBuildFolder)

Set-Content -Path (Join-Path $toolsetRoot "Toolset.props") -Value $toolsetProps -Encoding UTF8
Set-Content -Path (Join-Path $toolsetRoot "Toolset.targets") -Value $toolsetTargets -Encoding UTF8
Set-Content -Path (Join-Path $platformImportAfterRoot "WDK.x64.WindowsKernelModeDriver.Platform.props") -Value $platformProps -Encoding UTF8

Get-ChildItem -Path $toolsetRoot | Select-Object Name,Length,FullName
Get-ChildItem -Path $platformImportAfterRoot | Where-Object { $_.Name -like "WDK.*" } | Select-Object Name,Length,FullName
