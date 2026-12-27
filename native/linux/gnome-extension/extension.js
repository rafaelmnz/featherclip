import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

const BUS_NAME = 'io.github.featherclip.Gnome';
const BUS_PATH = '/io/github/featherclip/Gnome';
const APP_NAME = 'io.github.featherclip.Native';
const APP_PATH = '/io/github/featherclip/Native';
const INTERFACE = `<node>
  <interface name="${BUS_NAME}">
    <method name="CaptureTarget">
      <arg type="u" direction="out"/>
      <arg type="i" direction="out"/>
      <arg type="i" direction="out"/>
      <arg type="i" direction="out"/>
      <arg type="i" direction="out"/>
    </method>
    <method name="BeginDrag">
      <arg type="b" direction="out"/>
    </method>
    <method name="EndDrag"/>
    <method name="DragPointer">
      <arg type="i" direction="out"/>
      <arg type="i" direction="out"/>
      <arg type="i" direction="out"/>
      <arg type="i" direction="out"/>
      <arg type="b" direction="out"/>
    </method>
    <method name="CaptureDropTarget">
      <arg type="i" direction="in"/>
      <arg type="i" direction="in"/>
      <arg type="u" direction="out"/>
    </method>
    <method name="Paste">
      <arg type="u" direction="in"/>
      <arg type="b" direction="out"/>
    </method>
    <method name="TargetApp">
      <arg type="u" direction="in"/>
      <arg type="s" direction="out"/>
    </method>
    <method name="WatchFocus">
      <arg type="b" direction="in"/>
    </method>
    <method name="SetTrayIcon">
      <arg type="b" direction="in"/>
      <arg type="b" direction="out"/>
    </method>
    <method name="SlideDock">
      <arg type="b" direction="in"/>
      <arg type="u" direction="in"/>
      <arg type="b" direction="out"/>
    </method>
  </interface>
</node>`;

const MODIFIERS = Clutter.ModifierType.SHIFT_MASK | Clutter.ModifierType.CONTROL_MASK |
    Clutter.ModifierType.MOD1_MASK | Clutter.ModifierType.MOD4_MASK |
    Clutter.ModifierType.SUPER_MASK | Clutter.ModifierType.META_MASK;

export default class FeatherClipIntegration extends Extension {
    enable() {
        this._token = 0;
        const [, content] = this.dir.get_child('terminal-apps.txt').load_contents(null);
        this._terminals = new Set(new TextDecoder().decode(content).trim().split(/\s+/));
        const [, managers] = this.dir.get_child('file-managers.txt').load_contents(null);
        this._fileManagers = new Set(new TextDecoder().decode(managers).trim().split(/\s+/));
        this._focusWatch = 0;
        this._fileManagerFocused = null;
        this._bus = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._bus.export(Gio.DBus.session, BUS_PATH);
        this._name = Gio.bus_own_name_on_connection(Gio.DBus.session, BUS_NAME,
            Gio.BusNameOwnerFlags.NONE, null, null);
        // Track the app's unique name so each call is authorised without a
        // blocking GetNameOwner round trip on the Shell's main loop.
        this._appOwner = null;
        this._appWatch = Gio.bus_watch_name_on_connection(Gio.DBus.session, APP_NAME,
            Gio.BusNameWatcherFlags.NONE, (_connection, _name, owner) => {
                this._appOwner = owner;
            }, () => {
                this._appOwner = null;
                this._stopFocusWatch();
                this._stopDragWatch();
                this._dragCancelled = false;
                this._destroyTray();
            });
        this._dragActivation = global.display.connect('accelerator-activated', (_display, action) => {
            if (action === this._dragAction) {
                this._dragCancelled = true;
                this._stopDragWatch();
            }
        });
    }

    disable() {
        this._stopDragWatch();
        this._dragCancelled = false;
        global.display.disconnect(this._dragActivation);
        if (this._timeout)
            GLib.source_remove(this._timeout);
        this._finishPaste(false);
        this._target = null;
        this._keyboard = null;
        this._pointer = null;
        this._terminals = null;
        this._stopFocusWatch();
        this._fileManagers = null;
        Gio.bus_unwatch_name(this._appWatch);
        this._appOwner = null;
        this._destroyTray();
        this._bus.unexport();
        Gio.bus_unown_name(this._name);
        this._bus = null;
    }

    SetTrayIconAsync(_params, invocation) {
        if (!this._isFeatherClip(invocation)) {
            invocation.return_value(new GLib.Variant('(b)', [false]));
            return;
        }
        try {
            if (!this._tray)
                this._createTray();
            const file = this.dir.get_child('tray-color.svg');
            this._trayIcon.gicon = new Gio.FileIcon({file});
            invocation.return_value(new GLib.Variant('(b)', [true]));
        } catch (error) {
            this._destroyTray();
            invocation.return_dbus_error(`${BUS_NAME}.TrayFailed`, error.message);
        }
    }

    // The history dock slides in the compositor, at the display's own refresh rate: the
    // app puts its window at the final place and the Shell eases the window's picture
    // up from (or down to) the screen edge. Moving the window itself every frame through
    // Xwayland can't keep up with a 60 or 120 Hz display.
    SlideDockAsync([open, duration], invocation) {
        const actor = this._isFeatherClip(invocation) && this._dockActor();
        if (!actor) {
            invocation.return_value(new GLib.Variant('(b)', [false]));
            return;
        }
        if (actor._featherclipMoved) {
            actor.meta_window.disconnect(actor._featherclipMoved);
            actor._featherclipMoved = 0;
        }
        actor.remove_transition('translation-y');
        if (!actor._featherclipClip) {
            // Keep the part pushed below the screen edge off any monitor underneath.
            actor._featherclipClip = actor.connect('notify::translation-y', () => {
                const shown = Math.max(0, actor.height - actor.translation_y);
                actor.set_clip(0, 0, actor.width, shown);
            });
        }
        const ease = () => actor.ease({
            translation_y: open ? 0 : actor.height,
            duration: Math.min(duration, 1000),
            mode: open ? Clutter.AnimationMode.EASE_OUT_CUBIC : Clutter.AnimationMode.EASE_IN_CUBIC,
            onStopped: () => {
                if (open && actor.translation_y === 0)
                    actor.remove_clip();
            },
        });
        if (open && actor.translation_y === 0) {
            // Shown off screen a moment ago: start below the edge, and once the app's move
            // to the final place lands (or very soon anyway), slide up.
            actor.translation_y = actor.height;
            const start = () => {
                if (actor._featherclipMoved)
                    actor.meta_window.disconnect(actor._featherclipMoved);
                actor._featherclipMoved = 0;
                ease();
            };
            actor._featherclipMoved = actor.meta_window.connect('position-changed', start);
            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 60, () => {
                if (actor._featherclipMoved)
                    start();
                return GLib.SOURCE_REMOVE;
            });
        } else {
            ease();
        }
        invocation.return_value(new GLib.Variant('(b)', [true]));
    }

    _dockActor() {
        return global.get_window_actors().find(actor =>
            actor.meta_window?.get_title() === 'FeatherClip Search' && !actor.is_destroyed?.()) ?? null;
    }

    _createTray() {
        const button = new PanelMenu.Button(0.5, 'FeatherClip');
        button.add_style_class_name('featherclip-panel-button');
        this._tray = button;
        this._trayIcon = new St.Icon({style_class: 'system-status-icon', icon_size: 22});
        button.add_child(this._trayIcon);
        button.menu.addAction('Open FeatherClip', () => this._callApp('OpenMain'));
        button.menu.addAction('Clipboard History', () => this._callApp('ShowHistory'));
        button.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        button.menu.addAction('Quit', () => this._callApp('Quit'));
        button.connect('captured-event', (_actor, event) => {
            const type = event.type();
            if (type !== Clutter.EventType.BUTTON_PRESS && type !== Clutter.EventType.BUTTON_RELEASE)
                return Clutter.EVENT_PROPAGATE;
            const mouseButton = event.get_button();
            if (mouseButton !== Clutter.BUTTON_PRIMARY && mouseButton !== Clutter.BUTTON_SECONDARY)
                return Clutter.EVENT_PROPAGATE;
            if (type === Clutter.EventType.BUTTON_PRESS) {
                if (mouseButton === Clutter.BUTTON_PRIMARY) {
                    button.menu.close();
                    this._callApp('ToggleHistory');
                } else {
                    button.menu.toggle();
                }
            }
            return Clutter.EVENT_STOP;
        });
        Main.panel.addToStatusArea('featherclip', button);
    }

    _destroyTray() {
        this._tray?.destroy();
        this._tray = null;
        this._trayIcon = null;
    }

    _callApp(method, parameters = null) {
        Gio.DBus.session.call(APP_NAME, APP_PATH, APP_NAME, method, parameters, null,
            Gio.DBusCallFlags.NO_AUTO_START, 700, null, (bus, result) => {
                try {
                    bus.call_finish(result);
                } catch (error) {
                    console.error(error);
                }
            });
    }

    _isFeatherClip(invocation) {
        const sender = invocation.get_sender();
        if (this._appOwner)
            return this._appOwner === sender;
        // The watcher has not reported an owner yet: ask the bus once.
        try {
            const reply = Gio.DBus.session.call_sync('org.freedesktop.DBus',
                '/org/freedesktop/DBus', 'org.freedesktop.DBus', 'GetNameOwner',
                new GLib.Variant('(s)', [APP_NAME]), null, Gio.DBusCallFlags.NONE, 100, null);
            const [owner] = reply.deepUnpack();
            if (owner === sender)
                this._appOwner = owner;
            return owner === sender;
        } catch {
            return false;
        }
    }

    CaptureTargetAsync(_params, invocation) {
        const window = global.display.focus_window;
        const monitor = window && Main.layoutManager.monitors[window.get_monitor()];
        if (!this._isFeatherClip(invocation) || !monitor || Main.sessionMode.isLocked ||
            Main.overview.visible) {
            invocation.return_value(new GLib.Variant('(uiiii)', [0, 0, 0, 0, 0]));
            return;
        }

        this._token = (this._token + 1) >>> 0 || 1;
        this._target = {window, sender: invocation.get_sender()};
        const x = Math.floor(monitor.x + monitor.width / 2);
        const y = Math.floor(monitor.y + monitor.height / 2);
        invocation.return_value(new GLib.Variant('(uiiii)',
            [this._token, x, y, global.screen_width, global.screen_height]));
    }

    BeginDragAsync(_params, invocation) {
        if (!this._isFeatherClip(invocation) || Main.sessionMode.isLocked || Main.overview.visible) {
            invocation.return_value(new GLib.Variant('(b)', [false]));
            return;
        }
        this._stopDragWatch();
        this._dragCancelled = false;
        this._dragAction = global.display.grab_accelerator('Escape', Meta.KeyBindingFlags.NONE);
        if (this._dragAction) {
            Main.wm.allowKeybinding(
                Meta.external_binding_name_for_action(this._dragAction), Shell.ActionMode.NORMAL);
            this._dragLastPoll = GLib.get_monotonic_time();
            // Release the temporary grab if the drag stops checking in.
            this._dragLease = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 1, () => {
                if (GLib.get_monotonic_time() - this._dragLastPoll < 3_000_000)
                    return GLib.SOURCE_CONTINUE;
                this._dragLease = 0;
                this._dragCancelled = true;
                this._stopDragWatch();
                return GLib.SOURCE_REMOVE;
            });
        }
        invocation.return_value(new GLib.Variant('(b)', [true]));
    }

    EndDragAsync(_params, invocation) {
        if (this._isFeatherClip(invocation)) {
            this._stopDragWatch();
            this._dragCancelled = false;
        }
        invocation.return_value(null);
    }

    _stopDragWatch() {
        if (this._dragLease) {
            GLib.source_remove(this._dragLease);
            this._dragLease = 0;
        }
        if (this._dragAction) {
            Main.wm.allowKeybinding(
                Meta.external_binding_name_for_action(this._dragAction), Shell.ActionMode.NONE);
            global.display.ungrab_accelerator(this._dragAction);
            this._dragAction = 0;
        }
    }

    DragPointerAsync(_params, invocation) {
        if (!this._isFeatherClip(invocation) || this._dragCancelled ||
            Main.sessionMode.isLocked || Main.overview.visible) {
            invocation.return_value(new GLib.Variant('(iiiib)', [0, 0, 0, 0, false]));
            return;
        }
        this._dragLastPoll = GLib.get_monotonic_time();
        const [x, y, buttons] = global.get_pointer();
        invocation.return_value(new GLib.Variant('(iiiib)', [
            x, y, global.screen_width, global.screen_height,
            Boolean(buttons & Clutter.ModifierType.BUTTON1_MASK),
        ]));
    }

    CaptureDropTargetAsync([x, y], invocation) {
        const [pointerX, pointerY, buttons] = global.get_pointer();
        let token = 0;
        if (this._isFeatherClip(invocation) && !this._dragCancelled && !Main.sessionMode.isLocked &&
            !Main.overview.visible && !this._pending &&
            !(buttons & Clutter.ModifierType.BUTTON1_MASK) &&
            Math.abs(pointerX - x) <= 3 && Math.abs(pointerY - y) <= 3) {
            const window = this._windowUnderPointer(pointerX, pointerY);
            if (window) {
                token = this._token = (this._token + 1) >>> 0 || 1;
                this._target = {window, sender: invocation.get_sender(), point: [pointerX, pointerY]};
            }
        }
        invocation.return_value(new GLib.Variant('(u)', [token]));
    }

    _windowUnderPointer(x, y) {
        // Reactive picking respects the application's input shape and shell overlays.
        for (let actor = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
            actor; actor = actor.get_parent()) {
            const window = actor.meta_window ?? actor.get_meta_window?.();
            if (!window)
                continue;
            if (window.is_override_redirect() || window.minimized ||
                [Meta.WindowType.DESKTOP, Meta.WindowType.DOCK].includes(window.get_window_type()))
                return null;
            return window;
        }
        return null;
    }

    _dropStillTargets(window, [x, y]) {
        const [pointerX, pointerY, buttons] = global.get_pointer();
        return Math.abs(pointerX - x) <= 3 && Math.abs(pointerY - y) <= 3 &&
            !(buttons & Clutter.ModifierType.BUTTON1_MASK) &&
            this._windowUnderPointer(pointerX, pointerY) === window;
    }

    // The app ids of a captured target (desktop id, WM class and instance, one per line),
    // so the app can offer a file manager the image as a file only.
    // While FeatherClip offers a copied image, it is told (directly, not broadcast) whether
    // a file manager is in front, so it can offer the image there as a named file only.
    WatchFocusAsync([enable], invocation) {
        if (this._isFeatherClip(invocation)) {
            if (!enable) {
                this._stopFocusWatch();
            } else if (!this._focusWatch) {
                this._fileManagerFocused = null;
                this._focusWatch = global.display.connect('notify::focus-window',
                    () => this._reportFocus());
                this._reportFocus();
            }
        }
        invocation.return_value(null);
    }

    _stopFocusWatch() {
        if (this._focusWatch)
            global.display.disconnect(this._focusWatch);
        this._focusWatch = 0;
        this._fileManagerFocused = null;
    }

    _reportFocus() {
        const window = global.display.focus_window;
        let focused = false;
        if (window) {
            const app = Shell.WindowTracker.get_default().get_window_app(window);
            focused = [app?.get_id(), window.get_wm_class(), window.get_wm_class_instance()]
                .some(id => id && this._fileManagers.has(id.toLowerCase().replace(/\.desktop$/, '')));
        }
        if (focused === this._fileManagerFocused)
            return;
        this._fileManagerFocused = focused;
        this._callApp('FileManagerFocused', new GLib.Variant('(b)', [focused]));
    }

    TargetAppAsync([token], invocation) {
        let ids = '';
        if (this._isFeatherClip(invocation) && this._target && token === this._token &&
            this._target.sender === invocation.get_sender()) {
            const window = this._target.window;
            const app = Shell.WindowTracker.get_default().get_window_app(window);
            ids = [app?.get_id(), window.get_wm_class(), window.get_wm_class_instance()]
                .filter(id => id).join('\n');
        }
        invocation.return_value(new GLib.Variant('(s)', [ids]));
    }

    PasteAsync([token], invocation) {
        if (!this._isFeatherClip(invocation) || this._pending || !this._target ||
            this._target.sender !== invocation.get_sender() || token !== this._token) {
            invocation.return_value(new GLib.Variant('(b)', [false]));
            return;
        }
        const {window, point} = this._target;
        this._target = null;
        if (point && (Main.sessionMode.isLocked || Main.overview.visible ||
            !this._dropStillTargets(window, point))) {
            invocation.return_value(new GLib.Variant('(b)', [false]));
            return;
        }
        if (point && global.display.focus_window !== window)
            window.activate(global.get_current_time());
        this._pending = invocation;
        let needsClick = Boolean(point);

        // Wait for focus to settle before moving the caret or sending paste, and for held keys
        // (Ctrl, after pasting with a number) to be let go. FeatherClip waits 700 ms for the
        // answer (desktop.rs): stay below that, or it reports a failure and this still pastes.
        const deadline = GLib.get_monotonic_time() + 650_000;
        this._timeout = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 15, () => {
            if (this._token !== token || Main.sessionMode.isLocked || Main.overview.visible ||
                GLib.get_monotonic_time() >= deadline) {
                this._finishPaste(false);
                return GLib.SOURCE_REMOVE;
            }
            if (point && !this._dropStillTargets(window, point)) {
                this._finishPaste(false);
                return GLib.SOURCE_REMOVE;
            }
            if (global.display.focus_window !== window || global.get_pointer()[2] & MODIFIERS)
                return GLib.SOURCE_CONTINUE;
            try {
                if (!this._isFeatherClip(invocation)) {
                    this._finishPaste(false);
                } else if (needsClick) {
                    needsClick = false;
                    this._clickPointer();
                    // Let the target process the click and establish its caret.
                    return GLib.SOURCE_CONTINUE;
                } else {
                    this._paste(window);
                    this._finishPaste(true);
                }
            } catch (error) {
                console.error(error);
                this._finishPaste(false);
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    _finishPaste(pasted) {
        this._timeout = 0;
        this._pending?.return_value(new GLib.Variant('(b)', [pasted]));
        this._pending = null;
    }

    _virtualDevice(type) {
        // Newer Mutter versions get the Clutter backend from the stage's context.
        const backend = global.stage.context?.get_backend?.() ?? Clutter.get_default_backend();
        return backend.get_default_seat().create_virtual_device(type);
    }

    _clickPointer() {
        this._pointer ??= this._virtualDevice(Clutter.InputDeviceType.POINTER_DEVICE);
        const time = GLib.get_monotonic_time();
        this._pointer.notify_button(time, Clutter.BUTTON_PRIMARY, Clutter.ButtonState.PRESSED);
        this._pointer.notify_button(time, Clutter.BUTTON_PRIMARY, Clutter.ButtonState.RELEASED);
    }

    _paste(window) {
        this._keyboard ??= this._virtualDevice(Clutter.InputDeviceType.KEYBOARD_DEVICE);
        const app = Shell.WindowTracker.get_default().get_window_app(window);
        const shift = [app?.get_id(), window.get_wm_class(), window.get_wm_class_instance()]
            .some(id => id && this._terminals.has(id.toLowerCase().replace(/\.desktop$/, '')));
        const time = GLib.get_monotonic_time();
        this._keyboard.notify_keyval(time, Clutter.KEY_Control_L, Clutter.KeyState.PRESSED);
        try {
            if (shift)
                this._keyboard.notify_keyval(time, Clutter.KEY_Shift_L, Clutter.KeyState.PRESSED);
            try {
                this._keyboard.notify_keyval(time, Clutter.KEY_v, Clutter.KeyState.PRESSED);
                this._keyboard.notify_keyval(time, Clutter.KEY_v, Clutter.KeyState.RELEASED);
            } finally {
                if (shift)
                    this._keyboard.notify_keyval(time, Clutter.KEY_Shift_L, Clutter.KeyState.RELEASED);
            }
        } finally {
            this._keyboard.notify_keyval(time, Clutter.KEY_Control_L, Clutter.KeyState.RELEASED);
        }
    }
}
