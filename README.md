# Mouse5 Workspace Gesture

Windows 11 landing workspace for Mouse5 virtual desktop gestures.

The current repository contains:

- A Rust Windows agent that captures Mouse5 with a low-level hook, reads Raw Input deltas, and dispatches gesture outcomes.
- A tested core crate for click/drag classification, direction mapping, velocity windowing, and config defaults.
- Overlay and virtual-touchpad provider interfaces.
- A Win32 driver client for `\\.\Mouse5VirtualTouchpad` with stable IOCTL numbers.
- A KMDF/VHF experimental driver scaffold and WiX installer scaffold.

## Quick Start

```powershell
cd windows
cargo test --workspace
cargo run -p mouse5-win-agent
```

The agent creates its config at:

```text
%APPDATA%\LiamZhaofor\Mouse5WorkspaceGesture\config.toml
```

## Status

This is an initial project landing. The user-mode Rust path builds and tests. The driver path is intentionally experimental: it exposes the IOCTL contract and WDK project skeleton, but HID report injection still needs implementation before native Precision Touchpad gestures work.

