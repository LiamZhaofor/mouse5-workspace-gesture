# Driver Development

This project expects Windows 11, WDK 10.0.26100, and test signing for the first driver experiments.

Enable test mode from an elevated shell:

```cmd
bcdedit /set testsigning on
shutdown /r /t 0
```

Build:

```cmd
cd windows\driver\vhf-touchpad
msbuild mouse5-vhf-touchpad.vcxproj /p:Configuration=Debug /p:Platform=x64
```

On this machine, the WDK headers are installed and MSBuild is available under
Visual Studio Build Tools 18, but the C++ MSBuild targets are missing. Current
`driver-build` fails with:

```text
MSB4019: Microsoft.Cpp.Default.props was not found under
C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\MSBuild\Microsoft\VC\v180
```

Install/repair the Visual Studio Build Tools C++ workload and WDK integration
before expecting the KMDF project to compile locally.

Current driver experiment:

- `IOCTL_MOUSE5_SUBMIT_FRAME` now converts the user-mode contact frame into a
  four-contact HID input report.
- The driver submits that report through `VhfReadReportSubmit`.
- `IOCTL_MOUSE5_RESET_CONTACTS` submits an all-up report to avoid stuck virtual
  fingers.
- This is still an experimental HID descriptor. The next validation step is to
  build/install it in Windows 11 Test Mode and check whether Windows enumerates
  it as a usable touchpad and accepts four-finger horizontal input.

User-mode smoke tool:

```powershell
.\scripts\dev.ps1 -Task driver-status
.\scripts\dev.ps1 -Task driver-reset
.\scripts\dev.ps1 -Task driver-swipe-left
.\scripts\dev.ps1 -Task driver-swipe-right
.\scripts\dev.ps1 -Task driver-swipe-both
```

Expected sequence after the driver is installed:

1. `driver-status` opens `\\.\Mouse5VirtualTouchpad` and prints
   `vhf_ready=true`, `touchpad_enumerated=true`, and `ready=true`.
2. `driver-reset` returns without error and leaves no stuck virtual contacts.
3. With two or more virtual desktops, `driver-swipe-left` and
   `driver-swipe-right` should trigger Windows' native touchpad gesture path if
   the HID descriptor is accepted by the shell.
4. If status is ready but swipe does nothing, inspect the HID report descriptor
   and feature reports next; the agent path should not be debugged until this
   smoke tool can produce a native gesture.

Install:

```cmd
pnputil /add-driver mouse5-vhf-touchpad.inf /install
devcon install mouse5-vhf-touchpad.inf Root\Mouse5VirtualTouchpad
```

Uninstall:

```cmd
pnputil /enum-drivers | findstr mouse5-vhf-touchpad
pnputil /delete-driver oemXX.inf /uninstall /force
```
