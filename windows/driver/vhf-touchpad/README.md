# Mouse5 Virtual Touchpad Driver

Experimental Windows 11 KMDF/VHF driver for native workspace gestures.

The user-mode agent opens:

```text
\\.\Mouse5VirtualTouchpad
```

and sends these IOCTLs:

- `IOCTL_MOUSE5_GET_STATUS`
- `IOCTL_MOUSE5_SUBMIT_FRAME`
- `IOCTL_MOUSE5_RESET_CONTACTS`

This directory is a WDK project skeleton. Build `mouse5-vhf-touchpad.vcxproj`
from a Visual Studio Developer Command Prompt with the Windows Driver Kit
installed, then install the generated test-signed package on a Windows 11 test
machine with Test Mode enabled.

## Driver Reality Check

Precision Touchpad enumeration is picky: Windows requires a compliant HID report
descriptor, correct PTP feature reports, and signature/INF metadata. The WDK
project keeps the public IOCTL contract stable, but the descriptor and
`VhfReadReportSubmit` path must be validated with HLK/manual testing before the
native provider can be considered reliable.
