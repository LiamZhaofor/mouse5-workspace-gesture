# Manual Test Checklist

- Run `mouse5-win-agent.exe` from a console with `RUST_LOG=info`.
- Confirm `%LOCALAPPDATA%\Mouse5WorkspaceGesture\config.toml` is created.
- In Edge/Chrome, Mouse5 should be swallowed while the agent is enabled.
- Mouse5 click should open Task View; a second click should close it.
- Horizontal Mouse5 drag should enter drag mode.
- Without the driver, horizontal drag should not create any full-screen overlay,
  screenshot layer, tint, or visual flash. Release should use
  `Ctrl+Win+Left/Right` directly.
- With the virtual Precision Touchpad driver installed and ready, horizontal drag
  should be handled by the native touchpad provider.
- Right-click the tray icon, choose `Diagnostics`, and confirm the panel updates
  enabled state, recent raw dx/dy, active provider, native driver status,
  disabled visual fallback status, and the latest error.
- Press `Ctrl+Alt+F12` to emergency-disable capture.
- Exit the process and confirm Mouse5 goes back to browser forward/back behavior.
