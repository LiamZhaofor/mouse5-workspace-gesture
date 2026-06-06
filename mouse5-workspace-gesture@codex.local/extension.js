import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Mtk from 'gi://Mtk';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

import {
    DEFAULT_SENSITIVITY,
    EDGE_MAX_OVERSHOOT,
    EDGE_RESISTANCE,
    FEEL_PRESETS,
    SPRING_VELOCITY_THRESHOLD,
    TRACKING_BOOST,
    clampToRange,
    edgeRubberBandProgress,
    finiteOr,
    interpolateSnapProgress,
    nativeSwipeAnimationDuration,
    outsideRange,
    pointerDeltaToSwipeDelta,
    workspaceTrackingMultiplier,
} from './lib/gestureMath.js';

const EDGE_REBOUND_MODE =
    Clutter.AnimationMode.EASE_OUT_SINE ?? Clutter.AnimationMode.EASE_OUT_QUAD;
const NORMAL_RELEASE_MODE = Clutter.AnimationMode.EASE_OUT_CUBIC;
const OVERSHOOT_EPSILON = 0.004;
const EDGE_REBOUND_MIN_DURATION = 220;
const EDGE_REBOUND_MAX_DURATION = 380;
const EDGE_REBOUND_DURATION_MULTIPLIER = 1.45;
const SETTINGS_ENABLED_KEY = 'enabled';

const State = Object.freeze({
    IDLE: 'idle',
    DRAGGING: 'dragging',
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
    <method name="OverviewActive">
      <arg type="b" name="active" direction="out"/>
    </method>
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

const Mouse5Indicator = GObject.registerClass(
class Mouse5Indicator extends PanelMenu.Button {
    _init(extension) {
        super._init(0.0, 'Mouse5 Workspace Gesture');

        this._extension = extension;
        this._settings = extension._settings;
        this._updating = false;

        this._icon = new St.Icon({
            icon_name: 'input-mouse-symbolic',
            style_class: 'system-status-icon',
        });
        this.add_child(this._icon);

        this._toggleItem = new PopupMenu.PopupSwitchMenuItem(
            'Mouse5 Workspace Gesture',
            this._extension._gesturesEnabled());
        this._toggleId = this._toggleItem.connect('toggled', (_item, enabled) => {
            if (this._updating)
                return;

            try {
                this._settings.set_boolean(SETTINGS_ENABLED_KEY, enabled);
            } catch (error) {
                reportError(error, 'Failed to toggle Mouse5 workspace gesture');
                this.sync();
            }
        });
        this.menu.addMenuItem(this._toggleItem);

        this.sync();
    }

    sync() {
        const enabled = this._extension._gesturesEnabled();

        this._updating = true;
        this._toggleItem.setToggleState(enabled);
        this._updating = false;

        this._icon.opacity = enabled ? 255 : 96;
        this.accessible_name = enabled
            ? 'Mouse5 Workspace Gesture enabled'
            : 'Mouse5 Workspace Gesture disabled';
    }

    destroy() {
        if (this._toggleId) {
            this._toggleItem.disconnect(this._toggleId);
            this._toggleId = 0;
        }

        super.destroy();
    }
});

export default class Mouse5WorkspaceGestureExtension extends Extension {
    enable() {
        this._settings = this.getSettings();
        this._state = State.IDLE;
        this._enabledChangedId = this._settings.connect(
            `changed::${SETTINGS_ENABLED_KEY}`,
            () => this._syncEnabledState());
        this._addIndicator();
        this._exportDbus();
        this._logDebug('enabled; Mouse5 input is handled by the evdev daemon');
    }

    disable() {
        this._removeIndicator();
        if (this._enabledChangedId) {
            this._settings.disconnect(this._enabledChangedId);
            this._enabledChangedId = 0;
        }

        this._unexportDbus();
        this._cancelActiveGesture();
        this._settings = null;
    }

    Ping() {
        return '11';
    }

    OpenOverview() {
        if (!this._gesturesEnabled())
            return;

        this._toggleOverview();
    }

    OverviewActive() {
        return Boolean(Main.overview.visible || Main.overview.visibleTarget);
    }

    GetPointer() {
        const [x, y] = global.get_pointer().slice(0, 2);
        return [Number(x), Number(y)];
    }

    BeginSwipe() {
        if (!this._gesturesEnabled())
            return false;

        const [x, y] = global.get_pointer().slice(0, 2);
        const started = this._beginManualWorkspaceSwipeAt(x, y);
        if (started)
            this._state = State.DRAGGING;
        return started;
    }

    UpdateSwipe(pointerDx) {
        if (this._state !== State.DRAGGING)
            return;

        if (!this._gesturesEnabled()) {
            this._cancelActiveGesture();
            return;
        }

        this._updateManualWorkspaceSwipeDelta(Number(pointerDx), Date.now());
    }

    EndSwipe(pointerVelocity) {
        if (this._state === State.DRAGGING)
            this._endManualWorkspaceSwipeWithVelocity(Number(pointerVelocity));

        this._resetGestureState();
    }

    CancelSwipe() {
        this._cancelActiveGesture();
    }

    _addIndicator() {
        if (this._indicator)
            return;

        this._indicator = new Mouse5Indicator(this);
        Main.panel.addToStatusArea(this.metadata.uuid, this._indicator);
    }

    _removeIndicator() {
        this._indicator?.destroy();
        this._indicator = null;
    }

    _syncEnabledState() {
        if (!this._gesturesEnabled())
            this._cancelActiveGesture();

        this._indicator?.sync();
    }

    _beginManualWorkspaceSwipeAt(x, y) {
        const controller = Main.wm?._workspaceAnimation;
        const tracker = this._workspaceSwipeTracker();
        if (!this._controllerSupportsManualGesture(controller)) {
            this._warnOnce('GNOME workspace animation internals are unavailable; Mouse5 drag is disabled.');
            return false;
        }

        const hasNativeProjection = this._trackerSupportsNativeProjection(tracker);
        if (!hasNativeProjection)
            this._warnOnce('GNOME SwipeTracker projection internals are unavailable; using conservative release fallback.');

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
            const allowLongSwipes = this._allowLongSwipes();
            const lower = allowLongSwipes
                ? points[0]
                : points[Math.max(currentIndex - 1, 0)];
            const upper = allowLongSwipes
                ? points[points.length - 1]
                : points[Math.min(currentIndex + 1, points.length - 1)];
            const edgeLower = points[0];
            const edgeUpper = points[points.length - 1];
            const previousAllowLongSwipes = tracker?.allowLongSwipes;

            if (hasNativeProjection) {
                tracker.allowLongSwipes = allowLongSwipes;
                tracker.confirmSwipe(
                    monitorGroup.baseDistance,
                    points,
                    currentProgress,
                    cancelProgress);
            }

            this._manualSwipe = {
                controller,
                tracker: hasNativeProjection ? tracker : null,
                monitorGroup,
                rawProgress: currentProgress,
                nativeProgress: currentProgress,
                visualProgress: currentProgress,
                initialProgress: cancelProgress,
                cancelProgress,
                baseDistance: monitorGroup.baseDistance,
                points,
                lower,
                upper,
                edgeLower,
                edgeUpper,
                edgeResistance: this._edgeResistance(),
                edgeMaxOvershoot: this._edgeMaxOvershoot(),
                springVelocityThreshold: this._springVelocityThreshold(),
                previousAllowLongSwipes,
            };

            this._gestureSensitivity = this._sensitivity() *
                this._workspaceTrackingMultiplier(monitorGroup.baseDistance, monitor);
            this._gestureInvertDirection = this._invertDirection();
        } catch (error) {
            reportError(error, 'Failed to begin manual Mouse5 workspace swipe');
            this._cancelManualWorkspaceSwipe();
            return false;
        }

        return true;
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
        const progressDelta = swipeDelta / swipe.baseDistance;

        swipe.rawProgress += progressDelta;
        swipe.nativeProgress = clampToRange(swipe.rawProgress, swipe.lower, swipe.upper);
        swipe.visualProgress = edgeRubberBandProgress(
            swipe.rawProgress,
            swipe.nativeProgress,
            swipe.edgeLower,
            swipe.edgeUpper,
            {
                resistance: swipe.edgeResistance,
                maxOvershoot: swipe.edgeMaxOvershoot,
            });

        if (swipe.tracker)
            swipe.tracker._progress = swipe.nativeProgress;
        this._applyManualSwipeProgress(swipe, swipe.visualProgress);
    }

    _edgeReboundActive(swipe) {
        return Math.abs(swipe.visualProgress - swipe.nativeProgress) > OVERSHOOT_EPSILON &&
            outsideRange(swipe.rawProgress, swipe.edgeLower, swipe.edgeUpper);
    }

    _edgeReboundDuration(duration) {
        return Math.clamp(
            duration * EDGE_REBOUND_DURATION_MULTIPLIER,
            EDGE_REBOUND_MIN_DURATION,
            EDGE_REBOUND_MAX_DURATION);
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
        const duration = this._manualEndDuration(swipe, endProgress, swipeVelocity);

        try {
            this._animateManualWorkspaceSwipeEnd(swipe, duration, endProgress, swipeVelocity);
        } catch (error) {
            reportError(error, 'Failed to end manual Mouse5 workspace swipe');
            this._cancelManualWorkspaceSwipe();
        } finally {
            this._resetNativeTracker(swipe);
            this._manualSwipe = null;
        }
    }

    _manualEndProgress(swipe, swipeVelocity) {
        const tracker = swipe.tracker;
        if (!tracker)
            return this._fallbackEndProgress(swipe, swipeVelocity);

        tracker._progress = swipe.nativeProgress;

        try {
            return tracker._getEndProgress(swipeVelocity, swipe.baseDistance, true);
        } catch (error) {
            reportError(error, 'Failed to use GNOME SwipeTracker projection');
            return this._fallbackEndProgress(swipe, swipeVelocity);
        }
    }

    _fallbackEndProgress(swipe, swipeVelocity) {
        const velocityProgress = swipeVelocity / swipe.baseDistance;
        if (Math.abs(velocityProgress) > swipe.springVelocityThreshold) {
            const direction = Math.sign(velocityProgress);
            const currentIndex = this._closestPointIndex(swipe.points, swipe.cancelProgress);
            const targetIndex = Math.clamp(
                currentIndex + direction,
                0,
                swipe.points.length - 1);
            return swipe.points[targetIndex];
        }

        return swipe.points[this._closestPointIndex(swipe.points, swipe.nativeProgress)];
    }

    _manualEndDuration(swipe, endProgress, swipeVelocity) {
        const duration = nativeSwipeAnimationDuration({
            progress: swipe.nativeProgress,
            visualProgress: swipe.visualProgress,
            endProgress,
            velocity: swipeVelocity,
            distance: swipe.baseDistance,
        });

        if (this._edgeReboundActive(swipe))
            return this._edgeReboundDuration(duration);

        return duration;
    }

    _animateManualWorkspaceSwipeEnd(swipe, duration, endProgress, swipeVelocity) {
        const switchData = swipe.controller._switchData;
        if (!switchData)
            return;

        switchData.gestureActivated = true;

        const newWorkspace = switchData.baseMonitorGroup.findClosestWorkspace(endProgress);
        const endTime = Clutter.get_current_event_time();
        const mode = this._releaseAnimationMode(swipe);

        for (const monitorGroup of switchData.monitors) {
            monitorGroup.remove_all_transitions();

            const progress = monitorGroup.getWorkspaceProgress(newWorkspace);
            const params = {duration, mode};

            if (monitorGroup.index === Main.layoutManager.primaryIndex) {
                params.onComplete = () => {
                    if (!newWorkspace.active)
                        newWorkspace.activate(endTime);
                    swipe.controller._finishWorkspaceSwitch(switchData);
                };
            }

            monitorGroup.ease_property('progress', progress, params);
        }
    }

    _releaseAnimationMode(swipe) {
        return this._edgeReboundActive(swipe)
            ? EDGE_REBOUND_MODE
            : NORMAL_RELEASE_MODE;
    }

    _applyManualSwipeProgress(swipe, progress) {
        const switchData = swipe.controller._switchData;
        if (!switchData)
            return;

        for (const group of switchData.monitors)
            group.progress = this._interpolateMonitorProgress(progress, swipe.monitorGroup, group);
    }

    _interpolateMonitorProgress(progress, baseGroup, targetGroup) {
        if (targetGroup === baseGroup)
            return progress;

        const basePoints = baseGroup.getSnapPoints();
        const targetPoints = targetGroup.getSnapPoints();
        return interpolateSnapProgress(progress, basePoints, targetPoints);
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
        if (Main.overview.visible || Main.overview.visibleTarget)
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

        this._resetGestureState();
    }

    _cancelManualWorkspaceSwipe() {
        try {
            this._manualSwipe?.controller?.cancelSwitchAnimation();
        } catch (error) {
            reportError(error, 'Failed to cancel manual Mouse5 workspace swipe');
        } finally {
            this._resetNativeTracker(this._manualSwipe);
            this._manualSwipe = null;
        }
    }

    _resetNativeTracker(swipe) {
        const tracker = swipe?.tracker;
        try {
            if (tracker && typeof swipe.previousAllowLongSwipes === 'boolean')
                tracker.allowLongSwipes = swipe.previousAllowLongSwipes;
            tracker?._reset?.();
        } catch (error) {
            reportError(error, 'Failed to reset GNOME SwipeTracker state');
        }
    }

    _resetGestureState() {
        this._state = State.IDLE;
        this._manualSwipe = null;
        this._gestureSensitivity = DEFAULT_SENSITIVITY;
        this._gestureInvertDirection = false;
    }

    _workspaceSwipeTracker() {
        return Main.wm?._workspaceAnimation?._swipeTracker ?? null;
    }

    _controllerSupportsManualGesture(controller) {
        return controller &&
            typeof controller._prepareWorkspaceSwitch === 'function' &&
            typeof controller._findMonitorGroup === 'function' &&
            typeof controller._finishWorkspaceSwitch === 'function';
    }

    _trackerSupportsNativeProjection(tracker) {
        return tracker &&
            typeof tracker.confirmSwipe === 'function' &&
            typeof tracker._getEndProgress === 'function' &&
            typeof tracker._reset === 'function';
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

    _workspaceTrackingMultiplier(baseDistance, monitorIndex) {
        const monitorInfo = Main.layoutManager.monitors[monitorIndex] ??
            Main.layoutManager.primaryMonitor;

        return workspaceTrackingMultiplier({
            workspaceCount: global.workspace_manager.get_n_workspaces(),
            monitorWidth: finiteOr(monitorInfo?.width, global.stage.width),
            baseDistance,
            macosTracking: this._macosTracking(),
            trackingBoost: this._trackingBoost(),
        });
    }

    _warnOnce(message) {
        if (this._lastWarning === message)
            return;

        this._lastWarning = message;
        console.warn(`[${this.metadata.uuid}] ${message}`);
    }

    _logDebug(message) {
        if (this._debugLogging())
            console.warn(`[${this.metadata.uuid}] ${message}`);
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

    _gesturesEnabled() {
        return this._settingValue(SETTINGS_ENABLED_KEY, true,
            (settings, key) => settings.get_boolean(key));
    }

    _feelPreset() {
        const preset = this._settingValue('gesture-preset', 'custom',
            (settings, key) => settings.get_string(key));

        return FEEL_PRESETS[preset] ? preset : 'custom';
    }

    _presetValue(name, fallback) {
        const preset = FEEL_PRESETS[this._feelPreset()];
        const value = preset?.[name];

        return value ?? fallback;
    }

    _sensitivity() {
        return this._presetValue('sensitivity',
            this._settingValue('sensitivity', DEFAULT_SENSITIVITY,
                (settings, key) => settings.get_double(key)));
    }

    _edgeResistance() {
        return this._presetValue('edgeResistance',
            this._settingValue('edge-resistance', EDGE_RESISTANCE,
                (settings, key) => settings.get_double(key)));
    }

    _edgeMaxOvershoot() {
        return this._presetValue('edgeMaxOvershoot',
            this._settingValue('edge-max-overshoot', EDGE_MAX_OVERSHOOT,
                (settings, key) => settings.get_double(key)));
    }

    _springVelocityThreshold() {
        return this._presetValue('springVelocityThreshold',
            this._settingValue('spring-velocity-threshold', SPRING_VELOCITY_THRESHOLD,
                (settings, key) => settings.get_double(key)));
    }

    _allowLongSwipes() {
        return this._presetValue('allowLongSwipes',
            this._settingValue('allow-long-swipes', false,
                (settings, key) => settings.get_boolean(key)));
    }

    _macosTracking() {
        return this._presetValue('macosTracking',
            this._settingValue('macos-tracking', true,
                (settings, key) => settings.get_boolean(key)));
    }

    _trackingBoost() {
        return this._presetValue('trackingBoost',
            this._settingValue('tracking-boost', TRACKING_BOOST,
                (settings, key) => settings.get_double(key)));
    }

    _invertDirection() {
        return this._settingValue('invert-direction', false,
            (settings, key) => settings.get_boolean(key));
    }

    _debugLogging() {
        return this._settingValue('debug-logging', false,
            (settings, key) => settings.get_boolean(key));
    }
}
