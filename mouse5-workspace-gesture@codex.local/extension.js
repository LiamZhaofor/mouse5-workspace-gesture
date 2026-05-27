import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import Mtk from 'gi://Mtk';
import Shell from 'gi://Shell';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {
    DEFAULT_BUTTON_NUMBER,
    DEFAULT_DRAG_THRESHOLD,
    DEFAULT_SENSITIVITY,
    DragDecision,
    appendSample,
    decideDrag,
    finiteOr,
    pointerDeltaToSwipeDelta,
    releaseProgressForDrag,
    trimSamples,
    velocityFromSamples,
} from './lib/gestureMath.js';

const State = Object.freeze({
    IDLE: 'idle',
    PRESSED: 'pressed',
    DRAGGING: 'dragging',
    IGNORED: 'ignored',
});

const DBUS_NAME = 'local.codex.Mouse5WorkspaceGesture';
const DBUS_PATH = '/local/codex/Mouse5WorkspaceGesture';
const DBUS_XML = `
<node>
  <interface name="${DBUS_NAME}">
    <method name="Ping">
      <arg type="s" name="version" direction="out"/>
    </method>
    <method name="OpenOverview"/>
    <method name="GetPointer">
      <arg type="d" name="x" direction="out"/>
      <arg type="d" name="y" direction="out"/>
    </method>
    <method name="BeginSwipe">
      <arg type="b" name="started" direction="out"/>
    </method>
    <method name="UpdateSwipe">
      <arg type="d" name="pointer_dx" direction="in"/>
    </method>
    <method name="EndSwipe">
      <arg type="d" name="swipe_velocity" direction="in"/>
    </method>
    <method name="CancelSwipe"/>
  </interface>
</node>`;

function reportError(error, message) {
    if (typeof globalThis.logError === 'function')
        globalThis.logError(error, message);
    else
        console.error(`${message}: ${error}`);
}

export default class Mouse5WorkspaceGestureExtension extends Extension {
    enable() {
        this._settings = this.getSettings();
        this._state = State.IDLE;
        this._eventId = 0;
        this._exportDbus();
        this._logDebug('enabled; Mouse5 input is handled by the evdev daemon');
    }

    disable() {
        if (this._eventId) {
            global.stage.disconnect(this._eventId);
            this._eventId = 0;
        }

        this._unexportDbus();
        this._cancelActiveGesture();
        this._settings = null;
    }

    Ping() {
        return '4';
    }

    OpenOverview() {
        this._toggleOverview();
    }

    GetPointer() {
        const [x, y] = global.get_pointer().slice(0, 2);
        return [Number(x), Number(y)];
    }

    BeginSwipe() {
        const [x, y] = global.get_pointer().slice(0, 2);
        const started = this._beginManualWorkspaceSwipeAt(x, y);
        if (started)
            this._state = State.DRAGGING;
        return started;
    }

    UpdateSwipe(pointerDx) {
        if (this._state !== State.DRAGGING)
            return;

        this._updateManualWorkspaceSwipeDelta(Number(pointerDx), Date.now());
    }

    EndSwipe(pointerVelocity) {
        if (this._state === State.DRAGGING)
            this._endManualWorkspaceSwipeWithVelocity(Number(pointerVelocity));

        this._resetGestureState();
        this._popGrab();
    }

    CancelSwipe() {
        this._cancelActiveGesture();
    }

    _onCapturedEvent(_actor, event) {
        const type = event.type();

        if (type === Clutter.EventType.BUTTON_PRESS) {
            this._logButtonEvent('button-press', event);
            return this._handleButtonPress(event);
        }

        if (this._state === State.IDLE)
            return Clutter.EVENT_PROPAGATE;

        if (type === Clutter.EventType.MOTION)
            return this._handleMotion(event);

        if (type === Clutter.EventType.BUTTON_RELEASE) {
            this._logButtonEvent('button-release', event);
            return this._handleButtonRelease(event);
        }

        return Clutter.EVENT_STOP;
    }

    _handleButtonPress(event) {
        if (this._state !== State.IDLE)
            return Clutter.EVENT_STOP;

        if (this._eventButton(event) !== this._buttonNumber())
            return Clutter.EVENT_PROPAGATE;

        const [x, y] = this._eventCoords(event);
        const time = this._eventTime(event);

        this._state = State.PRESSED;
        this._pressX = x;
        this._pressY = y;
        this._lastX = x;
        this._lastY = y;
        this._pressTime = time;
        this._pushGrab();

        return Clutter.EVENT_STOP;
    }

    _handleMotion(event) {
        const [x, y] = this._eventCoords(event);

        if (this._state === State.PRESSED) {
            const totalDx = x - this._pressX;
            const totalDy = y - this._pressY;
            const threshold = this._dragThreshold();
            const {decision} = decideDrag(totalDx, totalDy, threshold);

            if (decision === DragDecision.PENDING)
                return Clutter.EVENT_STOP;

            if (decision === DragDecision.IGNORE_VERTICAL) {
                this._state = State.IGNORED;
                return Clutter.EVENT_STOP;
            }

            if (!this._beginWorkspaceSwipeAt(x, y, this._eventTime(event))) {
                this._state = State.IGNORED;
                return Clutter.EVENT_STOP;
            }

            this._state = State.DRAGGING;

            const activationX = this._pressX + Math.sign(totalDx) * threshold;
            this._lastX = activationX;
            this._lastY = y;
            this._updateWorkspaceSwipeDelta(x - activationX, this._eventTime(event));

            return Clutter.EVENT_STOP;
        }

        if (this._state === State.DRAGGING) {
            const dx = x - this._lastX;
            this._lastX = x;
            this._lastY = y;
            this._updateWorkspaceSwipeDelta(dx, this._eventTime(event));
        }

        return Clutter.EVENT_STOP;
    }

    _handleButtonRelease(event) {
        if (this._eventButton(event) !== this._buttonNumber())
            return Clutter.EVENT_STOP;

        const shouldOpenOverview =
            this._state === State.PRESSED && this._clickOpensOverview();

        if (this._state === State.DRAGGING)
            this._endWorkspaceSwipe(event);

        this._resetGestureState();
        this._popGrab();

        if (shouldOpenOverview)
            this._toggleOverview();

        return Clutter.EVENT_STOP;
    }

    _beginWorkspaceSwipeAt(x, y, time) {
        const tracker = this._workspaceSwipeTracker();

        if (!this._trackerSupportsMouseGesture(tracker)) {
            this._warnOnce('GNOME workspace swipe internals are unavailable; Mouse5 drag is disabled.');
            return false;
        }

        if (!tracker.enabled || Main.overview.visible) {
            this._warnOnce('Workspace swipe tracker is currently disabled; Mouse5 drag is ignored.');
            return false;
        }

        if (global.workspace_manager.get_n_workspaces() < 2)
            return false;

        try {
            tracker._beginTouchpadGesture(this, time, x, y);
        } catch (error) {
            reportError(error, 'Failed to begin Mouse5 workspace swipe');
            return false;
        }

        this._tracker = tracker;
        this._swipeDistance = this._currentSwipeDistance(tracker);
        this._swipeOffset = 0;
        this._swipeSamples = appendSample([], time, 0);
        this._gestureSensitivity = this._sensitivity();
        this._gestureInvertDirection = this._invertDirection();

        return true;
    }

    _beginManualWorkspaceSwipeAt(x, y) {
        const controller = Main.wm?._workspaceAnimation;
        if (!this._controllerSupportsManualGesture(controller)) {
            this._warnOnce('GNOME workspace animation internals are unavailable; Mouse5 drag is disabled.');
            return false;
        }

        if (Main.overview.visible) {
            this._warnOnce('Overview is visible; Mouse5 drag is ignored.');
            return false;
        }

        const workspaceManager = global.workspace_manager;
        if (workspaceManager.get_n_workspaces() < 2)
            return false;

        const monitor = this._monitorIndexForPoint(x, y);
        if (Meta.prefs_get_workspaces_only_on_primary() &&
            monitor !== Main.layoutManager.primaryIndex)
            return false;

        try {
            if (controller._switchData?.gestureActivated) {
                for (const group of controller._switchData.monitors)
                    group.remove_all_transitions();
            } else {
                controller._prepareWorkspaceSwitch();
            }

            const monitorGroup = controller._findMonitorGroup(monitor) ??
                controller._findMonitorGroup(Main.layoutManager.primaryIndex);
            const currentProgress = monitorGroup.progress;
            const closestWorkspace = monitorGroup.findClosestWorkspace(currentProgress);
            const cancelProgress = monitorGroup.getWorkspaceProgress(closestWorkspace);

            controller._switchData.baseMonitorGroup = monitorGroup;
            for (const group of controller._switchData.monitors)
                group.updateSwipeForMonitor(currentProgress, monitorGroup);

            const points = monitorGroup.getSnapPoints();
            const currentIndex = this._closestPointIndex(points, cancelProgress);

            this._manualSwipe = {
                controller,
                monitorGroup,
                progress: currentProgress,
                initialProgress: cancelProgress,
                cancelProgress,
                baseDistance: monitorGroup.baseDistance,
                points,
                lower: points[Math.max(currentIndex - 1, 0)],
                upper: points[Math.min(currentIndex + 1, points.length - 1)],
            };

            this._swipeOffset = 0;
            this._swipeSamples = appendSample([], Date.now(), 0);
            this._gestureSensitivity = this._sensitivity();
            this._gestureInvertDirection = this._invertDirection();
        } catch (error) {
            reportError(error, 'Failed to begin manual Mouse5 workspace swipe');
            this._cancelManualWorkspaceSwipe();
            return false;
        }

        return true;
    }

    _updateWorkspaceSwipeDelta(pointerDx, time) {
        if (!this._tracker || pointerDx === 0)
            return;

        const swipeDelta = pointerDeltaToSwipeDelta(pointerDx, {
            sensitivity: this._gestureSensitivity,
            invertDirection: this._gestureInvertDirection,
        });

        if (swipeDelta === 0)
            return;

        this._swipeOffset += swipeDelta;
        this._swipeSamples = appendSample(this._swipeSamples, time, this._swipeOffset);

        try {
            this._tracker._updateTouchpadGesture(
                this,
                time,
                swipeDelta,
                this._swipeDistance);
        } catch (error) {
            reportError(error, 'Failed to update Mouse5 workspace swipe');
            this._state = State.IGNORED;
            this._cancelActiveGesture();
        }
    }

    _updateManualWorkspaceSwipeDelta(pointerDx, time) {
        if (!this._manualSwipe || pointerDx === 0)
            return;

        const swipeDelta = pointerDeltaToSwipeDelta(pointerDx, {
            sensitivity: this._gestureSensitivity,
            invertDirection: this._gestureInvertDirection,
        });

        if (swipeDelta === 0)
            return;

        const swipe = this._manualSwipe;
        swipe.progress = Math.clamp(
            swipe.progress + swipeDelta / swipe.baseDistance,
            swipe.lower,
            swipe.upper);

        for (const group of swipe.controller._switchData.monitors)
            group.updateSwipeForMonitor(swipe.progress, swipe.monitorGroup);

        this._swipeOffset += swipeDelta;
        this._swipeSamples = appendSample(this._swipeSamples, time, this._swipeOffset);
    }

    _endWorkspaceSwipe(event) {
        if (!this._tracker)
            return;

        const time = this._eventTime(event);
        const samples = trimSamples(this._swipeSamples, time);
        const velocity = velocityFromSamples(samples);
        this._endWorkspaceSwipeWithVelocity(velocity);
    }

    _endWorkspaceSwipeWithVelocity(velocity) {
        if (!this._tracker)
            return;

        try {
            if (typeof this._tracker._endGesture === 'function')
                this._tracker._endGesture(velocity, this._swipeDistance, true);
            else
                this._tracker._endTouchpadGesture(this, time, this._swipeDistance);
        } catch (error) {
            reportError(error, 'Failed to end Mouse5 workspace swipe');
        }
    }

    _endManualWorkspaceSwipeWithVelocity(pointerVelocity) {
        if (!this._manualSwipe)
            return;

        const swipe = this._manualSwipe;
        const swipeVelocity = pointerDeltaToSwipeDelta(pointerVelocity, {
            sensitivity: this._gestureSensitivity,
            invertDirection: this._gestureInvertDirection,
        });
        const endProgress = this._manualEndProgress(swipe, swipeVelocity);
        const duration = this._manualEndDuration(swipe.progress, endProgress, swipeVelocity);

        try {
            swipe.controller._switchWorkspaceEnd(null, duration, endProgress);
        } catch (error) {
            reportError(error, 'Failed to end manual Mouse5 workspace swipe');
            this._cancelManualWorkspaceSwipe();
        } finally {
            this._manualSwipe = null;
        }
    }

    _manualEndProgress(swipe, swipeVelocity) {
        return releaseProgressForDrag({
            points: swipe.points,
            initialProgress: swipe.initialProgress,
            progress: swipe.progress,
            velocity: swipeVelocity,
        });
    }

    _manualEndDuration(progress, endProgress, swipeVelocity) {
        if (progress === endProgress)
            return 120;

        const progressVelocity = Math.abs(swipeVelocity / this._manualSwipe.baseDistance);
        if (progressVelocity > 0)
            return Math.clamp(Math.abs((progress - endProgress) / progressVelocity) * 3, 100, 300);

        return 180;
    }

    _exportDbus() {
        this._dbus = Gio.DBusExportedObject.wrapJSObject(DBUS_XML, this);
        this._dbus.export(Gio.DBus.session, DBUS_PATH);
        this._dbusNameId = Gio.bus_own_name_on_connection(
            Gio.DBus.session,
            DBUS_NAME,
            Gio.BusNameOwnerFlags.REPLACE,
            null,
            null);
    }

    _toggleOverview() {
        if (Main.overview.visibleTarget)
            Main.overview.hide();
        else
            Main.overview.show();
    }

    _unexportDbus() {
        if (this._dbusNameId) {
            Gio.bus_unown_name(this._dbusNameId);
            this._dbusNameId = 0;
        }

        if (this._dbus) {
            this._dbus.unexport();
            this._dbus = null;
        }
    }

    _cancelActiveGesture() {
        if (this._state === State.DRAGGING && this._manualSwipe)
            this._cancelManualWorkspaceSwipe();

        if (this._state === State.DRAGGING && this._tracker) {
            try {
                if (typeof this._tracker._interrupt === 'function')
                    this._tracker._interrupt();
                else
                    this._tracker._endGesture?.(0, this._swipeDistance, true);
            } catch (error) {
                reportError(error, 'Failed to cancel Mouse5 workspace swipe');
            }
        }

        this._resetGestureState();
        this._popGrab();
    }

    _cancelManualWorkspaceSwipe() {
        try {
            this._manualSwipe?.controller?.cancelSwitchAnimation();
        } catch (error) {
            reportError(error, 'Failed to cancel manual Mouse5 workspace swipe');
        } finally {
            this._manualSwipe = null;
        }
    }

    _resetGestureState() {
        this._state = State.IDLE;
        this._pressX = 0;
        this._pressY = 0;
        this._lastX = 0;
        this._lastY = 0;
        this._pressTime = 0;
        this._tracker = null;
        this._swipeDistance = 1;
        this._swipeOffset = 0;
        this._swipeSamples = [];
        this._manualSwipe = null;
        this._gestureSensitivity = DEFAULT_SENSITIVITY;
        this._gestureInvertDirection = false;
    }

    _pushGrab() {
        if (this._grab)
            return;

        try {
            this._grab = Main.pushModal(global.stage, {
                actionMode: Shell.ActionMode.NORMAL,
            });
        } catch (error) {
            reportError(error, 'Failed to grab pointer for Mouse5 gesture');
            this._grab = null;
        }
    }

    _popGrab() {
        if (!this._grab)
            return;

        try {
            Main.popModal(this._grab);
        } catch (error) {
            reportError(error, 'Failed to release Mouse5 gesture pointer grab');
        } finally {
            this._grab = null;
        }
    }

    _workspaceSwipeTracker() {
        return Main.wm?._workspaceAnimation?._swipeTracker ?? null;
    }

    _trackerSupportsMouseGesture(tracker) {
        return tracker &&
            typeof tracker._beginTouchpadGesture === 'function' &&
            typeof tracker._updateTouchpadGesture === 'function' &&
            (typeof tracker._endGesture === 'function' ||
                typeof tracker._endTouchpadGesture === 'function');
    }

    _controllerSupportsManualGesture(controller) {
        return controller &&
            typeof controller._prepareWorkspaceSwitch === 'function' &&
            typeof controller._findMonitorGroup === 'function' &&
            typeof controller._switchWorkspaceEnd === 'function';
    }

    _closestPointIndex(points, progress) {
        let index = 0;
        let distance = Infinity;

        for (let i = 0; i < points.length; i++) {
            const pointDistance = Math.abs(points[i] - progress);
            if (pointDistance < distance) {
                index = i;
                distance = pointDistance;
            }
        }

        return index;
    }

    _monitorIndexForPoint(x, y) {
        const rect = new Mtk.Rectangle({
            x: Math.round(x),
            y: Math.round(y),
            width: 1,
            height: 1,
        });
        return global.display.get_monitor_index_for_rect(rect);
    }

    _currentSwipeDistance(tracker) {
        const trackerDistance = Number(tracker.distance);
        if (Number.isFinite(trackerDistance) && trackerDistance > 0)
            return trackerDistance;

        const [pointerX, pointerY] = global.get_pointer();
        const rect = new Mtk.Rectangle({
            x: pointerX,
            y: pointerY,
            width: 1,
            height: 1,
        });
        const monitor = global.display.get_monitor_index_for_rect(rect);
        const monitorInfo = Main.layoutManager.monitors[monitor] ??
            Main.layoutManager.primaryMonitor;

        return Math.max(1, finiteOr(monitorInfo?.width, global.stage.width));
    }

    _warnOnce(message) {
        if (this._lastWarning === message)
            return;

        this._lastWarning = message;
        console.warn(`[${this.metadata.uuid}] ${message}`);
    }

    _logButtonEvent(label, event) {
        if (!this._debugLogging())
            return;

        const [x, y] = this._eventCoords(event);
        console.warn(`[${this.metadata.uuid}] ${label}: button=${this._eventButton(event)} x=${Math.round(x)} y=${Math.round(y)} state=${this._state} target=${this._buttonNumber()}`);
    }

    _logDebug(message) {
        if (this._debugLogging())
            console.warn(`[${this.metadata.uuid}] ${message}`);
    }

    _eventButton(event) {
        try {
            return event.get_button();
        } catch {
            return 0;
        }
    }

    _eventCoords(event) {
        try {
            return event.get_coords();
        } catch {
            return global.get_pointer().slice(0, 2);
        }
    }

    _eventTime(event) {
        try {
            return finiteOr(event.get_time(), Clutter.get_current_event_time());
        } catch {
            return Clutter.get_current_event_time();
        }
    }

    _settingValue(key, fallback, getter) {
        if (!this._settings)
            return fallback;

        try {
            const schema = this._settings.settings_schema;
            if (schema?.has_key && !schema.has_key(key))
                return fallback;

            return getter(this._settings, key);
        } catch (error) {
            this._warnOnce(`Settings key "${key}" is unavailable; using the built-in default.`);
            return fallback;
        }
    }

    _buttonNumber() {
        return this._settingValue('button-number', DEFAULT_BUTTON_NUMBER,
            (settings, key) => settings.get_int(key));
    }

    _dragThreshold() {
        return this._settingValue('drag-threshold', DEFAULT_DRAG_THRESHOLD,
            (settings, key) => settings.get_int(key));
    }

    _sensitivity() {
        return this._settingValue('sensitivity', DEFAULT_SENSITIVITY,
            (settings, key) => settings.get_double(key));
    }

    _invertDirection() {
        return this._settingValue('invert-direction', false,
            (settings, key) => settings.get_boolean(key));
    }

    _clickOpensOverview() {
        return this._settingValue('click-opens-overview', true,
            (settings, key) => settings.get_boolean(key));
    }

    _debugLogging() {
        return this._settingValue('debug-logging', false,
            (settings, key) => settings.get_boolean(key));
    }
}
