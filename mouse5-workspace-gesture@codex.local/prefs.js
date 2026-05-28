import Adw from 'gi://Adw';
import Gtk from 'gi://Gtk';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

import {FEEL_PRESETS} from './lib/gestureMath.js';

const PRESET_KEYS = Object.keys(FEEL_PRESETS);
const PRESET_LABELS = PRESET_KEYS.map(key => FEEL_PRESETS[key].label);

function addDoubleSpinRow(group, settings, key, title, subtitle, lower, upper, step, {
    digits = 2,
    onUserChange = null,
} = {}) {
    const row = new Adw.ActionRow({title, subtitle});
    let updating = false;
    const adjustment = new Gtk.Adjustment({
        lower,
        upper,
        step_increment: step,
        page_increment: step * 5,
    });
    const spin = new Gtk.SpinButton({
        adjustment,
        digits,
        numeric: true,
        valign: Gtk.Align.CENTER,
    });

    spin.set_value(settings.get_double(key));
    spin.connect('value-changed', () => {
        if (updating)
            return;

        onUserChange?.();
        settings.set_double(key, spin.get_value());
    });
    settings.connect(`changed::${key}`, () => {
        updating = true;
        spin.set_value(settings.get_double(key));
        updating = false;
    });

    row.add_suffix(spin);
    row.activatable_widget = spin;
    group.add(row);
}

function addSwitchRow(group, settings, key, title, subtitle, {
    onUserChange = null,
} = {}) {
    const row = new Adw.SwitchRow({title, subtitle});
    let updating = false;

    row.active = settings.get_boolean(key);
    row.connect('notify::active', () => {
        if (updating)
            return;

        onUserChange?.();
        settings.set_boolean(key, row.active);
    });
    settings.connect(`changed::${key}`, () => {
        updating = true;
        row.active = settings.get_boolean(key);
        updating = false;
    });

    group.add(row);
}

function addButtonRow(group, title, subtitle, label, onClicked) {
    const row = new Adw.ActionRow({title, subtitle});
    const button = new Gtk.Button({
        label,
        valign: Gtk.Align.CENTER,
    });

    button.connect('clicked', onClicked);
    row.add_suffix(button);
    row.activatable_widget = button;
    group.add(row);
}

function applyPreset(settings, presetName) {
    const preset = FEEL_PRESETS[presetName];
    if (!preset || presetName === 'custom')
        return;

    if (Number.isFinite(preset.sensitivity))
        settings.set_double('sensitivity', preset.sensitivity);
    if (Number.isFinite(preset.edgeResistance))
        settings.set_double('edge-resistance', preset.edgeResistance);
    if (Number.isFinite(preset.edgeMaxOvershoot))
        settings.set_double('edge-max-overshoot', preset.edgeMaxOvershoot);
    if (Number.isFinite(preset.slowSwipeThreshold))
        settings.set_double('slow-swipe-threshold', preset.slowSwipeThreshold);
    if (Number.isFinite(preset.springVelocityThreshold))
        settings.set_double('spring-velocity-threshold', preset.springVelocityThreshold);
    if (typeof preset.macosTracking === 'boolean')
        settings.set_boolean('macos-tracking', preset.macosTracking);
    if (Number.isFinite(preset.trackingBoost))
        settings.set_double('tracking-boost', preset.trackingBoost);
    if (typeof preset.allowLongSwipes === 'boolean')
        settings.set_boolean('allow-long-swipes', preset.allowLongSwipes);
}

function resetToPreset(settings, presetName) {
    settings.set_string('gesture-preset', presetName);
    applyPreset(settings, presetName);
}

function addPresetRow(group, settings, applyingPreset) {
    const row = new Adw.ComboRow({
        title: 'Preset',
        subtitle: 'Start from GNOME-native, macOS-like, quick, or steady gesture behavior.',
        model: Gtk.StringList.new(PRESET_LABELS),
    });

    row.selected = Math.max(0, PRESET_KEYS.indexOf(settings.get_string('gesture-preset')));
    row.connect('notify::selected', () => {
        const presetName = PRESET_KEYS[row.selected] ?? 'custom';
        applyingPreset.value = true;
        settings.set_string('gesture-preset', presetName);
        applyPreset(settings, presetName);
        applyingPreset.value = false;
    });
    settings.connect('changed::gesture-preset', () => {
        const index = PRESET_KEYS.indexOf(settings.get_string('gesture-preset'));
        if (index >= 0)
            row.selected = index;
    });

    group.add(row);
}

function addRestorePresetRow(group, settings, applyingPreset) {
    addButtonRow(
        group,
        'Restore macOS-like defaults',
        'Reset motion, edge behavior, and fallback flick values to the default preset.',
        'Restore',
        () => {
            applyingPreset.value = true;
            resetToPreset(settings, 'macos');
            applyingPreset.value = false;
        });
}

export default class Mouse5WorkspaceGesturePreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = this.getSettings();
        window._mouse5WorkspaceGestureSettings = settings;
        const applyingPreset = {value: false};
        const markCustomPreset = () => {
            if (!applyingPreset.value && settings.get_string('gesture-preset') !== 'custom')
                settings.set_string('gesture-preset', 'custom');
        };

        const page = new Adw.PreferencesPage({
            title: 'Mouse5 Gesture',
            icon_name: 'input-mouse-symbolic',
        });

        const daemonGroup = new Adw.PreferencesGroup({
            title: 'Daemon Input',
            description: 'Input capture is handled by the evdev daemon, not live extension settings.',
        });
        page.add(daemonGroup);
        daemonGroup.add(new Adw.ActionRow({
            title: 'Service-owned button settings',
            subtitle: 'Mouse button code, drag threshold, click behavior, and motion scale are configured when installing or restarting the daemon service.',
        }));

        const profileGroup = new Adw.PreferencesGroup({
            title: 'Feel Profile',
            description: 'Choose a starting point or restore the default macOS-like feel.',
        });
        page.add(profileGroup);

        addPresetRow(profileGroup, settings, applyingPreset);
        addRestorePresetRow(profileGroup, settings, applyingPreset);

        const motionGroup = new Adw.PreferencesGroup({
            title: 'Motion',
            description: 'Tune normal workspace switching. These values do not add rebound.',
        });
        page.add(motionGroup);

        addDoubleSpinRow(
            motionGroup,
            settings,
            'sensitivity',
            'Sensitivity',
            'Multiplier applied to horizontal mouse movement.',
            0.1,
            5.0,
            0.05,
            {onUserChange: markCustomPreset});

        addSwitchRow(
            motionGroup,
            settings,
            'macos-tracking',
            'macOS tracking geometry',
            'Scale drag distance using Mac Mouse Fix Spaces geometry so the desktop follows the mouse farther.',
            {onUserChange: markCustomPreset});

        addDoubleSpinRow(
            motionGroup,
            settings,
            'tracking-boost',
            'Tracking boost',
            'Extra multiplier for drag-follow distance. Higher values make the desktop move farther for the same mouse movement.',
            0.5,
            6.0,
            0.05,
            {onUserChange: markCustomPreset});

        addSwitchRow(
            motionGroup,
            settings,
            'allow-long-swipes',
            'Allow long swipes',
            'Allow one drag to cross more than one workspace.',
            {onUserChange: markCustomPreset});

        addDoubleSpinRow(
            motionGroup,
            settings,
            'slow-swipe-threshold',
            'Slow swipe distance',
            'How far a slow drag must travel before switching. Lower values need less distance.',
            0.15,
            0.5,
            0.01,
            {onUserChange: markCustomPreset});

        addSwitchRow(
            motionGroup,
            settings,
            'invert-direction',
            'Invert direction',
            'Reverse the mapping between mouse movement and workspace movement.');

        const edgeGroup = new Adw.PreferencesGroup({
            title: 'Edge Behavior',
            description: 'Used only when pulling beyond the first or last workspace.',
        });
        page.add(edgeGroup);

        addDoubleSpinRow(
            edgeGroup,
            settings,
            'edge-resistance',
            'Edge resistance',
            'Damping strength at the first and last workspace edges.',
            0.0,
            2.0,
            0.02,
            {onUserChange: markCustomPreset});

        addDoubleSpinRow(
            edgeGroup,
            settings,
            'edge-max-overshoot',
            'Maximum edge overshoot',
            'How far the workspace view can visually stretch past the outer edge.',
            0.0,
            0.6,
            0.01,
            {onUserChange: markCustomPreset});

        const advancedGroup = new Adw.PreferencesGroup({
            title: 'Advanced Fallback',
            description: 'Only used if GNOME Shell changes its native swipe projection API.',
        });
        page.add(advancedGroup);

        addDoubleSpinRow(
            advancedGroup,
            settings,
            'spring-velocity-threshold',
            'Fallback flick threshold',
            'Lower values make fallback releases choose the adjacent workspace more often.',
            0.05,
            3.0,
            0.05,
            {onUserChange: markCustomPreset});

        const troubleshootingGroup = new Adw.PreferencesGroup({
            title: 'Troubleshooting',
            description: 'Use this only while diagnosing extension-side issues.',
        });
        page.add(troubleshootingGroup);

        addSwitchRow(
            troubleshootingGroup,
            settings,
            'debug-logging',
            'Debug logging',
            'Log extension lifecycle details to the GNOME Shell journal. Use make run-daemon for raw button-event logs.');

        window.add(page);
    }
}
