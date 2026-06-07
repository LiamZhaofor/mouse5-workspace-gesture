# Mouse5 Workspace Gesture for Windows 11

Windows 11 implementation of Mouse5 workspace gestures.

The first target is a per-user tray app with:

- Mouse5 click to toggle Task View.
- Mouse5 horizontal drag to switch virtual desktops.
- Native virtual Precision Touchpad injection as the preferred drag provider.
- Keyboard shortcut fallback when the native driver is unavailable.
- Diagnostics for input capture, provider health, and driver state.

This workspace is intentionally split so the gesture math can be tested without
Win32, while the Windows-specific agent and driver client stay isolated.

## Layout

```text
windows/
  crates/
    mouse5-win-core/          Gesture state machine and config model
    mouse5-win-agent/         Tray app, hooks, Raw Input, providers
    mouse5-win-driver-client/ IOCTL client for the virtual touchpad driver
    mouse5-win-driver-smoke/  User-mode native driver validation utility
  driver/vhf-touchpad/        KMDF/VHF virtual Precision Touchpad skeleton
  installer/wix/              MSI installer skeleton
  docs/                       Research and manual validation notes
```

## Build

Install Rust and the Windows SDK, then run:

```powershell
cargo test --workspace
cargo build --workspace
```

The VHF driver requires the Windows Driver Kit and test-signing mode for local
experiments. It is not built by Cargo.
