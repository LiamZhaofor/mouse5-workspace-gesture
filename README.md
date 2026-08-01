# Mouse5 Workspace Gesture

Version `0.1.11`.

Repository: <https://github.com/LiamZhaofor/mouse5-workspace-gesture>

GNOME Shell 50 extension plus a small evdev helper for mouse side-button gestures:

- click Mouse5 to toggle Overview
- hold Mouse5 and drag left or right to switch workspaces with a one-to-one, follow-the-pointer animation
- release Mouse5 to snap with GNOME's native SwipeTracker velocity projection, with soft rubber-band rebound only at the first and last workspace edges

On Wayland this needs two pieces. The helper reads Mouse5 and raw relative mouse deltas from evdev, so dragging keeps working at screen edges. The GNOME Shell extension receives those deltas over D-Bus and drives GNOME's own workspace animation internals.

## Build And Test

```bash
make test
make pack
make release
```

The extension zip and reusable release archive are written to `dist/`:

```text
dist/mouse5-workspace-gesture-0.1.11.shell-extension.zip
dist/mouse5-workspace-gesture-0.1.11.tar.gz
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
make install-udev-rule
make install-daemon-service
```

`make install-udev-rule` installs a persistent udev rule that grants the
active graphical session read access to mouse event devices. For a one-off test
without installing a system rule, use `make grant-device-access` instead.

`make install-local` also persists the enable state, so GNOME Shell loads the
extension at the next login. If GNOME does not load the extension immediately,
log out and back in. The daemon service waits for the extension over D-Bus and
does not crash if it is not loaded yet; use `make enable` or
`make daemon-status` afterwards to check.

Open the extension preferences to tune the gesture feel. Mouse button code,
drag threshold, click behavior, and raw motion scale are daemon service
arguments; change `EVDEV_CODE`, `MOTION_SCALE`, or other daemon flags when
installing or running the helper.

## Install From Release Archive

On another GNOME 50 computer:

```bash
tar -xzf mouse5-workspace-gesture-0.1.11.tar.gz
cd mouse5-workspace-gesture-0.1.11
make install-local
make install-udev-rule
make install-daemon-service
```

If GNOME Shell does not pick up the extension immediately, log out and back in;
it will be enabled automatically. Verify with
`make daemon-status` and `make enable`.

## Wayland Global Mouse Capture

GNOME Shell extensions cannot see side-button clicks over ordinary Wayland app windows through `captured-event`. This project therefore uses a small helper daemon for the global input part:

```bash
make grant-device-access
make run-daemon
```

`make install-udev-rule` installs `/etc/udev/rules.d/70-mouse5-workspace-gesture.rules`.
The rule uses `TAG+="uaccess"` so systemd-logind grants the active local
graphical session access to mouse event devices after login, reboot, or replug.
`make grant-device-access` remains available for temporary testing; it uses
`pkexec` to grant the current user read access to detected mouse event devices,
but those ACLs can reset after replugging or rebooting. The detector first tries
`/dev/input/by-id/*event-mouse`, then `/dev/input/by-path/*event-mouse`, then
mouse-like `/dev/input/event*` devices with relative X/Y axes; this covers
systems that do not create `by-id` links for a mouse. `make run-daemon` reads
Mouse5 from evdev and forwards Overview/workspace-swipe commands to the GNOME
Shell extension over the local session bus.

For normal use, install the user service:

```bash
make install-daemon-service
make daemon-status
```

The installed service runs without verbose per-click logging by default. For
diagnostics, use `make run-daemon` in a terminal or install a verbose service
with `make install-daemon-service SERVICE_VERBOSE=1`.

The daemon intentionally uses raw evdev relative deltas instead of GNOME pointer coordinates. This avoids the edge-of-screen bug where the cursor stops moving but the physical mouse is still moving. Tune raw motion with:

```bash
make run-daemon MOTION_SCALE=0.45
make install-daemon-service MOTION_SCALE=0.45
```

By default the daemon scans detected mouse event devices, so switching mice usually does not require editing the service. To pin it to one device, pass `MOUSE_DEVICE=/dev/input/by-id/...` or `MOUSE_DEVICE=/dev/input/eventX` to `make run-daemon`, `make grant-device-access`, and `make install-daemon-service`.

## Gaming

Use the mouse icon in the GNOME top bar to turn Mouse5 gestures on or off. When
the switch is off, daemon requests are ignored, so Mouse5 will not open Overview
or switch workspaces while gaming. The setting is persistent and can also be
changed from the extension preferences.

If you prefer command-line control, stop the daemon while gaming, then start it
again afterwards:

```bash
make pause-daemon
make resume-daemon
```

For launchers or per-game wrappers, run the game through the helper. It stops
the daemon before launch and restores it when the game process exits:

```bash
bin/mouse5-workspace-gesture-game-mode -- steam -applaunch 123456
make run-game GAME='steam -applaunch 123456'
```

In Steam launch options, use the helper before `%command%`:

```text
/home/zjs/.local/src/mouse5-workspace-gesture/bin/mouse5-workspace-gesture-game-mode -- %command%
```

## Gesture Feel

Open the extension preferences and use the `Feel Profile` section to choose a starting point or restore the macOS-like defaults:

- `macOS-like`: the default; keeps GNOME's native release target selection but adds edge rubber-banding and a soft snap-back only at the first and last workspace edges.
- `GNOME Native`: conservative behavior with no visual edge overshoot and no edge rebound.
- `Quick`: higher sensitivity, stronger edge stretch, and long swipes enabled for fast multi-workspace movement.
- `Steady`: lower sensitivity and gentler edge behavior for more controlled movement.
- `Custom`: selected automatically when you manually change any feel parameter.

The exposed tuning values are:

- `Sensitivity`: scales horizontal mouse motion before it reaches the workspace animation.
- `macOS tracking geometry`: uses Mac Mouse Fix's Spaces scaling idea, `originOffsetForOneSpace / (screenWidth + 63)`, where `originOffsetForOneSpace` is `1 + 1 / (workspaceCount - 1)`. This makes the visible desktop follow a normal mouse drag farther than GNOME's raw workspace distance.
- `Tracking boost`: extra drag-follow multiplier after geometry scaling. The macOS-like default is `2.40`, capped internally at `3.20x`, so a large physical mouse movement on a 3840px-wide display can move close to one full workspace.
- `Allow long swipes`: lets one Mouse5 drag cross more than one workspace.
- `Edge resistance`: controls how strongly the first or last workspace resists extra dragging.
- `Maximum edge overshoot`: caps the visible rubber-band stretch beyond the edge workspace.
- `Fallback flick threshold`: used only if GNOME's native release projection is unavailable; lower values make the fallback choose the adjacent workspace more often.

The Shell extension uses GNOME Shell's own `SwipeTracker` projection logic for
release velocity and snap-point selection; it does not add a separate slow-drag
progress threshold on top. Normal workspace switches use a plain cubic release
with no rebound. Rubber-band damping and a softer `EASE_OUT_SINE` snap-back are
used only when pulling beyond the first or last workspace edge.

If GNOME changes the private `SwipeTracker` projection API, the extension keeps
manual dragging available and falls back to conservative nearest-workspace
release logic instead of failing the whole gesture.

On the original Rapoo mouse, `xev` confirmed the upper side button reports X button `9`, which usually maps to evdev `BTN_EXTRA` code `276`. Other mice may report a different evdev code; run the daemon with `--log-buttons` if Mouse5 still does not trigger after device access is fixed.

## Notes

The implementation mirrors the Mac Mouse Fix idea at a system-design level: capture a mouse button, then translate click-and-drag into native navigation gestures. It does not copy macOS event code. On GNOME 50 it uses `Main.wm._workspaceAnimation`, which is an internal Shell API; the extension feature-detects that API and uses conservative fallbacks where possible if GNOME changes internals.
