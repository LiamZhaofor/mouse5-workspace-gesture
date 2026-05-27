import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import Gtk from 'gi://Gtk';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

function addIntSpinRow(group, settings, key, title, subtitle, lower, upper) {
    const row = new Adw.ActionRow({title, subtitle});
    const adjustment = new Gtk.Adjustment({
        lower,
        upper,
        step_increment: 1,
        page_increment: 4,
    });
    const spin = new Gtk.SpinButton({
        adjustment,
        digits: 0,
        numeric: true,
        valign: Gtk.Align.CENTER,
    });

    spin.set_value(settings.get_int(key));
    spin.connect('value-changed', () => {
        settings.set_int(key, spin.get_value_as_int());
    });
    settings.connect(`changed::${key}`, () => {
        spin.set_value(settings.get_int(key));
    });

    row.add_suffix(spin);
    row.activatable_widget = spin;
    group.add(row);
}

function addDoubleSpinRow(group, settings, key, title, subtitle, lower, upper, step) {
    const row = new Adw.ActionRow({title, subtitle});
    const adjustment = new Gtk.Adjustment({
        lower,
        upper,
        step_increment: step,
        page_increment: step * 5,
    });
    const spin = new Gtk.SpinButton({
        adjustment,
        digits: 2,
        numeric: true,
        valign: Gtk.Align.CENTER,
    });

    spin.set_value(settings.get_double(key));
    spin.connect('value-changed', () => {
        settings.set_double(key, spin.get_value());
    });
    settings.connect(`changed::${key}`, () => {
        spin.set_value(settings.get_double(key));
    });

    row.add_suffix(spin);
    row.activatable_widget = spin;
    group.add(row);
}

function addSwitchRow(group, settings, key, title, subtitle) {
    const row = new Adw.SwitchRow({title, subtitle});
    settings.bind(key, row, 'active', Gio.SettingsBindFlags.DEFAULT);
    group.add(row);
}

export default class Mouse5WorkspaceGesturePreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = this.getSettings();
        window._mouse5WorkspaceGestureSettings = settings;

        const page = new Adw.PreferencesPage({
            title: 'Mouse5 Gesture',
            icon_name: 'input-mouse-symbolic',
        });

        const inputGroup = new Adw.PreferencesGroup({
            title: 'Input',
            description: 'Choose which mouse side button starts the gesture.',
        });
        page.add(inputGroup);

        addIntSpinRow(
            inputGroup,
            settings,
            'button-number',
            'Mouse button number',
            'Mouse5 is usually 9. Some mice report the same physical button as 8.',
            1,
            32);

        addIntSpinRow(
            inputGroup,
            settings,
            'drag-threshold',
            'Drag threshold',
            'Pixels to move before a click becomes a workspace drag.',
            1,
            128);

        const feelGroup = new Adw.PreferencesGroup({
            title: 'Feel',
            description: 'Tune the follow-the-pointer workspace movement.',
        });
        page.add(feelGroup);

        addDoubleSpinRow(
            feelGroup,
            settings,
            'sensitivity',
            'Sensitivity',
            'Multiplier applied to horizontal mouse movement.',
            0.1,
            5.0,
            0.05);

        addSwitchRow(
            feelGroup,
            settings,
            'invert-direction',
            'Invert direction',
            'Reverse the mapping between mouse movement and workspace movement.');

        addSwitchRow(
            feelGroup,
            settings,
            'click-opens-overview',
            'Click opens Overview',
            'Open GNOME Overview when Mouse5 is clicked without dragging.');

        const troubleshootingGroup = new Adw.PreferencesGroup({
            title: 'Troubleshooting',
            description: 'Use this only while diagnosing mouse button detection.',
        });
        page.add(troubleshootingGroup);

        addSwitchRow(
            troubleshootingGroup,
            settings,
            'debug-logging',
            'Debug logging',
            'Log captured mouse button events to the GNOME Shell journal.');

        window.add(page);
    }
}
