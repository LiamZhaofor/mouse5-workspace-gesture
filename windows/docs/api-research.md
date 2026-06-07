# Windows API Research Notes

## Input Capture

- `WH_MOUSE_LL` is used only for `WM_XBUTTONDOWN` and `WM_XBUTTONUP`.
- Hook callbacks must return quickly. The implementation sends lightweight
  events to the agent queue and returns `LRESULT(1)` only for the configured
  side button.
- Raw Input is registered with `RIDEV_INPUTSINK` so the hidden message window
  receives relative mouse deltas while the pointer is over other applications.

## Desktop Actions

- `SendInput` is used for `Win+Tab`, `Esc`, and `Ctrl+Win+Left/Right`.
- `IVirtualDesktopManager` is intentionally not used for switching desktops
  because the public API does not expose current desktop switching or animation
  progress control.

## Native Provider

- Preferred path is a virtual Precision Touchpad device exposed by a KMDF/VHF
  driver.
- The user-mode client writes stable contact frames through IOCTLs.
- Descriptor validation is the hard part. The skeleton keeps user-mode and
  installer work moving while WDK/HLK validation refines the HID reports.

