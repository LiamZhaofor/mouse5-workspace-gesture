# Mouse5 Workspace Gesture

Version `0.1.0`.

Repository: <https://github.com/LiamZhaofor/mouse5-workspace-gesture>

GNOME Shell 50 extension plus a small evdev helper for mouse side-button gestures:

- click Mouse5 to toggle Overview
- hold Mouse5 and drag left or right to switch workspaces with a one-to-one, follow-the-pointer animation
- release Mouse5 to snap to the nearest workspace, with fast flicks using the release velocity

On Wayland this needs two pieces. The helper reads Mouse5 and raw relative mouse deltas from evdev, so dragging keeps working at screen edges. The GNOME Shell extension receives those deltas over D-Bus and drives GNOME's own workspace animation internals.

## Build And Test

```bash
make test
make pack
make release
```

The extension zip and reusable release archive are written to `dist/`:

```text
dist/mouse5-workspace-gesture-0.1.0.shell-extension.zip
dist/mouse5-workspace-gesture-0.1.0.tar.gz
```

Use the `.shell-extension.zip` when you only need the GNOME Shell extension. Use
the `.tar.gz` on another computer because it also includes the evdev helper
daemon and systemd user service template.

Standalone `gjs` needs GNOME Shell's typelib paths for local checks. The Makefile sets:

```bash
GI_TYPELIB_PATH=/usr/lib/x86_64-linux-gnu/mutter-18:/usr/lib/gnome-shell
LD_LIBRARY_PATH=/usr/lib/x86_64-linux-gnu/mutter-18:/usr/lib/gnome-shell
```

## Install Locally

```bash
make install-local
make grant-device-access
make install-daemon-service
```

If GNOME does not load the extension immediately, log out and back in, then run:

```bash
gnome-extensions enable mouse5-workspace-gesture@codex.local
```

Open the extension preferences to change the button number if your Mouse5 reports as `8` instead of the default `9`. For the helper daemon, change `EVDEV_CODE` when installing or running it.

## Install From Release Archive

On another GNOME 50 computer:

```bash
tar -xzf mouse5-workspace-gesture-0.1.0.tar.gz
cd mouse5-workspace-gesture-0.1.0
make install-local
make grant-device-access
make install-daemon-service
```

If GNOME Shell does not pick up the extension immediately, log out and back in,
then enable it with `gnome-extensions enable mouse5-workspace-gesture@codex.local`.

## Wayland Global Mouse Capture

GNOME Shell extensions cannot see side-button clicks over ordinary Wayland app windows through `captured-event`. This project therefore uses a small helper daemon for the global input part:

```bash
make grant-device-access
make run-daemon
```

`make grant-device-access` uses `pkexec` to grant the current user temporary read access to detected mouse event devices. It is enough for testing, but it will reset after replugging or rebooting. The detector first tries `/dev/input/by-id/*event-mouse`, then `/dev/input/by-path/*event-mouse`, then mouse-like `/dev/input/event*` devices with relative X/Y axes; this covers systems that do not create `by-id` links for a mouse. `make run-daemon` reads Mouse5 from evdev and forwards Overview/workspace-swipe commands to the GNOME Shell extension over the local session bus.

For normal use, install the user service:

```bash
make install-daemon-service
make daemon-status
```

The daemon intentionally uses raw evdev relative deltas instead of GNOME pointer coordinates. This avoids the edge-of-screen bug where the cursor stops moving but the physical mouse is still moving. Tune raw motion with:

```bash
make run-daemon MOTION_SCALE=0.45
make install-daemon-service MOTION_SCALE=0.45
```

By default the daemon scans detected mouse event devices, so switching mice usually does not require editing the service. To pin it to one device, pass `MOUSE_DEVICE=/dev/input/by-id/...` or `MOUSE_DEVICE=/dev/input/eventX` to `make run-daemon`, `make grant-device-access`, and `make install-daemon-service`.

On the original Rapoo mouse, `xev` confirmed the upper side button reports X button `9`, which usually maps to evdev `BTN_EXTRA` code `276`. Other mice may report a different evdev code; run the daemon with `--log-buttons` if Mouse5 still does not trigger after device access is fixed.

## Notes

The implementation mirrors the Mac Mouse Fix idea at a system-design level: capture a mouse button, then translate click-and-drag into native navigation gestures. It does not copy macOS event code. On GNOME 50 it uses `Main.wm._workspaceAnimation`, which is an internal Shell API; the extension feature-detects that API and safely disables drag behavior if GNOME changes it.
