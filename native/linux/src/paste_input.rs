use crate::{desktop, drag, gnome};
use ashpd::desktop::{
    Session,
    remote_desktop::{DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions},
};
use std::{
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT},
        xtest::ConnectionExt as _,
    },
};

pub enum PasteTarget {
    X11(desktop::X11Focus),
    X11Drop(drag::X11Drop),
    Gnome(gnome::FocusTarget),
}

pub fn is_terminal(app_id: &str) -> bool {
    let app_id = app_id.to_ascii_lowercase();
    let app_id = app_id.strip_suffix(".desktop").unwrap_or(&app_id);
    include_str!("../gnome-extension/terminal-apps.txt")
        .split_whitespace()
        .any(|terminal| terminal == app_id)
}

pub fn portal_available(wayland_session: bool, gnome_session: bool) -> bool {
    wayland_session && !gnome_session
}

#[derive(Default)]
pub struct PasteInput {
    session: Option<(RemoteDesktop, Session<RemoteDesktop>)>,
}

impl PasteInput {
    pub fn insert(
        &mut self,
        target: Option<PasteTarget>,
        allow_portal: bool,
    ) -> crate::history::Result<bool> {
        match target {
            Some(PasteTarget::X11(target)) => return paste_x11(target).map(|()| true),
            Some(PasteTarget::X11Drop(drop)) => {
                let target = desktop::focus_x11_drop(drop)?;
                return paste_x11(target).map(|()| true);
            }
            Some(PasteTarget::Gnome(target)) => {
                // XWayland sends the updated clipboard offer to native Wayland clients asynchronously.
                thread::sleep(Duration::from_millis(50));
                return target.paste();
            }
            None if !allow_portal => return Ok(false),
            None => {}
        }
        let Some((portal, session)) = &self.session else {
            return Ok(false);
        };
        // The portal has no window identifier for the restored focus.
        thread::sleep(Duration::from_millis(150));
        let result = futures_lite::future::block_on(paste_wayland(portal, session));
        if result.is_err() {
            let _ = self.set_wayland_access(false);
        }
        result.map(|()| true)
    }

    pub fn has_wayland_access(&self) -> bool {
        self.session.is_some()
    }

    pub fn set_wayland_access(&mut self, enabled: bool) -> crate::history::Result<()> {
        if enabled && self.session.is_none() {
            self.session = Some(futures_lite::future::block_on(request_keyboard_access())?);
        } else if !enabled && let Some((_, session)) = self.session.take() {
            futures_lite::future::block_on(session.close())?;
        }
        Ok(())
    }
}

async fn request_keyboard_access() -> crate::history::Result<(RemoteDesktop, Session<RemoteDesktop>)>
{
    let portal = RemoteDesktop::new().await?;
    let session = portal.create_session(Default::default()).await?;
    let result = async {
        portal
            .select_devices(
                &session,
                SelectDevicesOptions::default().set_devices(Some(DeviceType::KEYBOARD)),
            )
            .await?
            .response()?;
        if !portal
            .start(&session, None, Default::default())
            .await?
            .response()?
            .devices()
            .contains(DeviceType::KEYBOARD)
        {
            return Err("Keyboard access was declined".into());
        }
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = session.close().await;
    }
    result.map(|()| (portal, session))
}

async fn paste_wayland(
    portal: &RemoteDesktop,
    session: &Session<RemoteDesktop>,
) -> crate::history::Result<()> {
    let control = 0xffe3; // XKB Control_L
    let v = i32::from(b'v');
    portal
        .notify_keyboard_keysym(session, control, KeyState::Pressed, Default::default())
        .await?;
    let down = portal
        .notify_keyboard_keysym(session, v, KeyState::Pressed, Default::default())
        .await;
    let up = portal
        .notify_keyboard_keysym(session, v, KeyState::Released, Default::default())
        .await;
    let release = portal
        .notify_keyboard_keysym(session, control, KeyState::Released, Default::default())
        .await;
    down?;
    up?;
    release?;
    Ok(())
}

fn paste_x11(target: desktop::X11Focus) -> crate::history::Result<()> {
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    let first = connection.setup().min_keycode;
    let count = connection.setup().max_keycode - first + 1;
    let mapping = connection.get_keyboard_mapping(first, count)?.reply()?;
    let modifiers = connection.get_modifier_mapping()?.reply()?;
    let keys_per_modifier = usize::from(modifiers.keycodes_per_modifier());
    let mut conflicting_keys = Vec::new();
    if keys_per_modifier != 0 {
        for (index, keys) in modifiers
            .keycodes
            .chunks_exact(keys_per_modifier)
            .enumerate()
        {
            if matches!(index, 0 | 2 | 3 | 6) {
                conflicting_keys.extend(keys.iter().copied().filter(|key| *key != 0));
            }
        }
    }
    let find_key = |symbol| {
        mapping
            .keysyms
            .chunks_exact(mapping.keysyms_per_keycode as usize)
            .position(|symbols| symbols.contains(&symbol))
            .map(|index| first + index as u8)
            .ok_or("the keyboard does not have a paste key")
    };
    let control = find_key(0xffe3)?;
    let shift = target.terminal.then(|| find_key(0xffe1)).transpose()?;
    let v = find_key(u32::from(b'v'))?;
    // Ctrl may still be held from pasting with a number: leave time to let go of it.
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let focus = connection.get_input_focus()?.reply()?.focus;
        if desktop::top_level(&connection, root, focus) == Some(target.window) {
            let pressed = connection.query_keymap()?.reply()?.keys;
            if !conflicting_keys
                .iter()
                .any(|&key| pressed[usize::from(key / 8)] & (1 << (key % 8)) != 0)
            {
                break;
            }
        }
        if Instant::now() >= deadline {
            return Err(
                "the destination did not regain keyboard focus or a modifier is still held".into(),
            );
        }
        thread::sleep(Duration::from_millis(15));
    }
    let keys = [Some(control), shift, Some(v)];
    let presses = keys.iter().flatten().map(|&key| (KEY_PRESS_EVENT, key));
    let releases = keys
        .iter()
        .rev()
        .flatten()
        .map(|&key| (KEY_RELEASE_EVENT, key));
    let mut sent = Vec::with_capacity(6);
    for (event, key) in presses.chain(releases) {
        sent.push(connection.xtest_fake_input(event, key, 0, root, 0, 0, 0)?);
    }
    connection.flush()?;
    for event in sent {
        event.check()?;
    }
    Ok(())
}
