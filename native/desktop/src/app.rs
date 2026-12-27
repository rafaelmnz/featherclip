//! The desktop app: window state and every screen's behaviour, shared by all desktop
//! platforms. Moved from the Linux `main.rs`; what only an OS can do goes through `Platform`.
use crate::{
    DragGeometry, EventMessage, Events, FeatherClip, FeatherClipTray, HistoryRow,
    HistoryWindow, LaunchMode, OcrLanguageRow, Palette, PasteDetail, PeerRow, Platform, RowAction, Screen,
    SettingRow, Shortcut as _, characters, devices, files, history, images, preferences, previews, screens,
    storage,
};
use devices::{Devices, Event as DeviceEvent, Request as DeviceRequest};
use featherclip_core::ocr_languages as ocr;
use history::{Clip, HISTORY_PAGE_SIZE, Kind, Store};
use slint::{ComponentHandle, Model, SharedString};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::{HashMap, HashSet},
    path::Path,
    rc::Rc,
    sync::mpsc,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct App<P: Platform> {
    main: slint::Weak<FeatherClip>,
    tray: RefCell<Option<FeatherClipTray>>,
    store: RefCell<Store>,
    picker_events: mpsc::SyncSender<EventMessage<P::Shortcut>>,
    choosing_path: Cell<bool>,
    pairing_open: Cell<bool>,
    last_sound: Cell<Option<std::time::Instant>>,
    pending_shortcut: RefCell<Option<P::Shortcut>>,
    devices: Option<Devices>,
    history: RefCell<Option<HistoryWindow>>,
    detail: RefCell<Option<PasteDetail>>,
    query: RefCell<String>,
    filter: Cell<i32>,
    history_limit: Cell<i64>,
    marked_clips: RefCell<HashSet<i32>>,
    explicit_selection: Cell<bool>,
    selection_anchor: Cell<Option<i32>>,
    previews: OnceCell<previews::Previews>,
    automatic_ocr_job: Cell<Option<i64>>,
    pending_manual_ocr: Cell<Option<i32>>,
    /// The image "Copy text" is reading, to keep its text for search.
    manual_ocr_image: Cell<Option<i32>>,
    dark: Cell<bool>,
    system_dark: Cell<bool>,
    paste_access: Cell<Option<bool>>,
    sync_port: Option<u16>,
    platform: P,
}

impl<P: Platform> App<P> {
    pub fn action(self: &Rc<Self>, action: impl Fn(&Rc<Self>) + 'static) -> impl Fn() + 'static {
        let app = Rc::downgrade(self);
        move || {
            if let Some(app) = app.upgrade() {
                action(&app);
            }
        }
    }

    pub fn handler<T>(
        self: &Rc<Self>,
        action: impl Fn(&Rc<Self>, T) + 'static,
    ) -> impl Fn(T) + 'static {
        let app = Rc::downgrade(self);
        move |value| {
            if let Some(app) = app.upgrade() {
                action(&app, value);
            }
        }
    }

    fn navigate(&self, screen: Screen) {
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        if screen == Screen::AddDevice {
            ui.set_join_code("".into());
            ui.set_join_code_chars(Default::default());
            if ui.get_devices_available() {
                ui.set_device_notice("".into());
            }
        }
        ui.set_screen(screen);
        ui.set_heading(screens::title(screen).into());
        ui.set_status("".into());
        ui.set_can_go_back(screens::parent(screen).is_some());
        ui.set_devices_open(matches!(
            screen,
            Screen::Devices | Screen::Device | Screen::AddDevice
        ));
        if screen == Screen::Devices {
            watch_peers();
        }
        ui.set_settings_open(matches!(
            screen,
            Screen::Settings
                | Screen::Appearance
                | Screen::Storage
                | Screen::StorageDirectory
                | Screen::Files
                | Screen::Shortcuts
                | Screen::SyncPort
                | Screen::Sounds
        ));
        // New devices are accepted only while the Pairing screen is open.
        if screen == Screen::Pairing {
            self.open_pairing();
        } else if self.pairing_open.replace(false) {
            self.device_request(DeviceRequest::ClosePairing);
            ui.set_shown_code(Default::default());
            ui.set_allow_name("".into());
        }
        if screen == Screen::Ocr {
            self.update_ocr_languages(&ui);
            ui.set_automatic_ocr(self.store.borrow().preference("auto-ocr", true));
        }
        if screen == Screen::SyncPort {
            ui.set_sync_port(
                devices::configured_port(&self.store.borrow())
                    .to_string()
                    .into(),
            );
        }
        self.update_settings();
    }

    fn open_pairing(&self) {
        if let Some(ui) = self.main.upgrade() {
            ui.set_code_notice("".into());
            ui.set_shown_code(Default::default());
        }
        if self.device_request(DeviceRequest::OpenPairing) {
            self.pairing_open.set(true);
        }
    }

    fn update_settings(&self) {
        if let Some(ui) = self.main.upgrade() {
            let store = self.store.borrow();
            let rows = screens::PlatformRows {
                system: self.platform.system_name(),
                launch_at_login: self.platform.launch_at_login(),
                shortcut: P::Shortcut::saved(store.value(crate::SHORTCUT_PREFERENCE).as_deref())
                    .map(|binding| binding.label())
                    .or_else(|| self.platform.shortcut_summary(&store))
                    .unwrap_or_else(|| "Not set".to_owned()),
                paste_access: self.paste_access.get(),
                paste_label: P::PASTE_ACCESS_LABEL,
                shortcut_rows: self.platform.shortcut_rows(&store),
                library_group: P::LIBRARY_GROUP,
            };
            ui.set_groups(screens::groups(ui.get_screen(), &store, &rows));
            drop(store);
            if ui.get_screen() == Screen::Storage {
                self.update_statistics();
            }
        }
    }

    fn update_statistics(&self) {
        if let Some(ui) = self.main.upgrade() {
            match screens::statistics(&self.store.borrow(), ui.get_pinned_stats()) {
                Ok(rows) => ui.set_storage_stats(rows),
                Err(error) => self.set_status(error.to_string()),
            }
        }
    }

    /// Settings shared with a device on first pairing.
    fn apply_device_options(&self) {
        if let Some(devices) = &self.devices {
            devices.set_options(devices::Options::from_store(&self.store.borrow()));
        }
    }

    fn adjust_setting(&self, row: SettingRow, value: i32) {
        let value = value.clamp(row.minimum, row.maximum);
        let key = row.key.as_str();
        let (stored_key, stored_value) = if key == "image-retention" {
            ("keep-images-days", [1, 7, 30][value as usize].to_string())
        } else if key == featherclip_core::history::PRIVATE_KEEP {
            (key, featherclip_core::history::PRIVATE_KEEP_CHOICES[value as usize].to_string())
        } else {
            (key, value.to_string())
        };
        let result = self.store.borrow().set_value(stored_key, &stored_value);
        if let Err(error) = result {
            self.set_status(error.to_string());
            return;
        }
        match key {
            "theme-mode" => self.apply_theme(),
            "scroll-sensitivity" => {
                if let Some(history) = self.history.borrow().as_ref() {
                    history.set_scroll_sensitivity(value);
                }
            }
            "storage-limit" | "storage-free" | "image-retention" => self.cleanup_storage(),
            _ => {}
        }
        self.platform.preference_changed(key, &self.store.borrow());
        // Leave the slider model intact while its release callback completes.
        if row.action != RowAction::Slider {
            self.update_settings();
        }
    }

    fn apply_font(&self) {
        let font = screens::FONT_FAMILY;
        if let Some(ui) = self.main.upgrade() {
            ui.set_font_family(font.into());
        }
        if let Some(ui) = self.history.borrow().as_ref() {
            ui.set_font_family(font.into());
        }
        if let Some(ui) = self.detail.borrow().as_ref() {
            ui.set_font_family(font.into());
        }
    }

    /// Removes private text whose time is up, here and (when it still holds it) from the
    /// clipboard.
    fn remove_expired_private(&self) {
        let removed = self.store.borrow().remove_expired();
        match removed {
            Ok(texts) if !texts.is_empty() => {
                self.platform.clear_private_text(&texts);
                // An open detail window showing expired private text closes with it.
                if let Some(detail) = self.detail.borrow().as_ref()
                    && texts.iter().any(|text| detail.get_content().as_str() == text)
                {
                    let _ = detail.hide();
                }
                self.update_history();
            }
            Ok(_) => {}
            Err(error) => self.set_status(error.to_string()),
        }
    }

    fn cleanup_storage(&self) {
        let result = storage::cleanup(&self.store.borrow());
        match result {
            Ok(removed) if removed > 0 => {
                self.store.borrow().shrink_memory();
                self.update_history();
            }
            Ok(_) => {}
            Err(error) => self.set_status(error.to_string()),
        }
    }

    fn set_status(&self, status: impl Into<SharedString>) {
        let status = status.into();
        if let Some(ui) = self.main.upgrade() {
            ui.set_status(status.clone());
        }
        if let Some(history) = self.history.borrow().as_ref() {
            history.set_notice(status);
        }
    }

    fn on_setting(self: &Rc<Self>, row: SettingRow) {
        match row.action {
            RowAction::Open => self.navigate(row.target),
            RowAction::Command => self.command(row.key.as_str()),
            RowAction::Radio => {
                if let Some(id) = row.key.as_str().strip_prefix(screens::SOUND_KEY_PREFIX) {
                    let id = featherclip_core::sound::normalize(id);
                    if let Err(error) = self.store.borrow().set_value(featherclip_core::sound::PREFERENCE, id) {
                        self.set_status(error.to_string());
                        return;
                    }
                    P::play_sound(id, true);
                    self.update_settings();
                }
            }
            RowAction::Toggle => {
                let key = row.key.as_str();
                if key == screens::PASTE_ACCESS_KEY {
                    if let Err(error) = self.platform.set_paste_access(!row.checked) {
                        self.set_status(error);
                    }
                    return;
                }
                if key == "autostart" {
                    if let Err(error) = self.platform.set_launch_at_login(!row.checked) {
                        self.set_status(format!("Could not change launch at startup: {error}"));
                    } else {
                        self.set_status("");
                    }
                    self.update_settings();
                    return;
                }
                if let Err(error) = self.store.borrow().set_preference(key, !row.checked) {
                    self.set_status(error.to_string());
                    return;
                }
                if key == "dark" {
                    self.set_dark(!row.checked);
                }
                if key == devices::INTERNET_PREFERENCE {
                    self.apply_device_options();
                }
                if matches!(key, "cleanup-age" | "cleanup-size") {
                    self.cleanup_storage();
                }
                self.platform.preference_changed(key, &self.store.borrow());
                self.update_settings();
            }
            _ => {}
        }
    }

    fn system_theme_changed(&self, dark: bool) {
        self.system_dark.set(dark);
        self.apply_theme();
    }

    fn apply_theme(&self) {
        let mode = screens::theme_mode(&self.store.borrow());
        self.set_dark(theme_is_dark(mode, self.system_dark.get()));
    }

    fn set_dark(&self, dark: bool) {
        self.dark.set(dark);
        if let Some(ui) = self.main.upgrade() {
            ui.global::<Palette>().set_dark(dark);
        }
        if let Some(ui) = self.history.borrow().as_ref() {
            ui.global::<Palette>().set_dark(dark);
        }
        if let Some(ui) = self.detail.borrow().as_ref() {
            ui.global::<Palette>().set_dark(dark);
        }
    }

    fn command(self: &Rc<Self>, key: &str) {
        match key {
            "history" => self.toggle_history(),
            "edit-shortcut" => {
                if let Some(ui) = self.main.upgrade() {
                    self.pending_shortcut.borrow_mut().take();
                    ui.set_shortcut_candidate("".into());
                    ui.set_shortcut_error("".into());
                    ui.set_shortcut_dialog(true);
                }
            }
            "open-pairing" => self.open_pairing(),
            "new-code" => {
                if let Some(ui) = self.main.upgrade() {
                    ui.set_code_notice("".into());
                }
                self.device_request(DeviceRequest::NewCode);
            }
            "allow" | "deny" => {
                let allow = key == "allow";
                if let Some(ui) = self.main.upgrade() {
                    ui.set_allow_name("".into());
                }
                self.device_request(DeviceRequest::Allow(allow));
            }
            "cancel-join" => {
                self.device_request(DeviceRequest::CancelJoin);
                if let Some(ui) = self.main.upgrade() {
                    ui.set_pairing(false);
                }
            }
            "clear-unpinned" => {
                let result = storage::clear_unpinned(&self.store.borrow());
                match result {
                    Ok(count) => {
                        self.update_history();
                        self.set_status(format!("Removed {count} unpinned items"));
                    }
                    Err(error) => self.set_status(error.to_string()),
                }
            }
            "choose-files-folder" => self.choose_path(true),
            "check-libraries" => self.check_libraries(),
            "remove-local-files" => {
                let result = self.store.borrow().remove_local_files();
                match result {
                    Ok(count) => {
                        self.update_history();
                        self.update_settings();
                        self.set_status(format!("Removed {count} synced files from this device"));
                    }
                    Err(error) => self.set_status(error.to_string()),
                }
            }
            _ => {}
        }
    }

    /// Asks crates.io and Maven for the newest library versions (only when the user taps it).
    fn check_libraries(&self) {
        use std::sync::atomic::Ordering;
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        if screens::CHECKING_LIBRARIES.swap(true, Ordering::Relaxed) {
            return;
        }
        self.update_settings();
        let weak = ui.as_weak();
        let spawned = std::thread::Builder::new().name("library-check".into()).spawn(move || {
            let checked = featherclip_core::about::check_libraries(include_str!("../../libraries.json"));
            let found = checked.is_some();
            if found {
                *screens::CHECKED_LIBRARIES.lock().unwrap() = checked;
            }
            screens::CHECKING_LIBRARIES.store(false, Ordering::Relaxed);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_status(if found { "" } else { "Could not reach crates.io or Maven" }.into());
                if ui.get_screen() == Screen::Libraries {
                    ui.invoke_go(Screen::Libraries);
                }
            });
        });
        if spawned.is_err() {
            screens::CHECKING_LIBRARIES.store(false, Ordering::Relaxed);
            self.update_settings();
        }
    }

    fn peer_model(&self, peers: impl IntoIterator<Item = devices::Peer>) -> slint::ModelRc<PeerRow> {
        let rows = peers
            .into_iter()
            .map(|peer| {
                let id = peer.id();
                let (online, status) = match &self.devices {
                    Some(devices) if devices.via_internet(&id) => (true, "Online · over the internet".to_owned()),
                    Some(devices) if devices.online(&id) => (true, format!("Online · {}", peer.endpoint())),
                    Some(devices) => (false, seen_ago(devices.last_seen(&id))),
                    None => (false, peer.endpoint()),
                };
                PeerRow {
                    icon: platform_icon(peer.platform()).into(),
                    id: id.into(),
                    name: peer.name().into(),
                    endpoint: peer.endpoint().into(),
                    online,
                    status: status.into(),
                }
            })
            .collect::<Vec<_>>();
        slint::ModelRc::new(slint::VecModel::from(rows))
    }

    /// Keeps the online dots current while the Devices page is on screen; `probe` also
    /// asks every paired device for a sign of life.
    fn refresh_peers(&self, probe: bool) {
        let (Some(ui), Some(devices)) = (self.main.upgrade(), &self.devices) else {
            return;
        };
        if probe {
            devices.probe();
        }
        ui.set_paired_devices(self.peer_model(devices.peers()));
    }

    fn device_request(&self, request: DeviceRequest) -> bool {
        let Some(devices) = &self.devices else {
            return false;
        };
        match devices.request(request) {
            Ok(()) => true,
            Err(error) => {
                if let Some(ui) = self.main.upgrade() {
                    ui.set_device_notice(error.into());
                }
                false
            }
        }
    }

    /// Join the device showing this code (found on the local network, or over the internet).
    fn join_device(&self, code: &str) {
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        let Some(code) = devices::canonical_code(code) else {
            ui.set_device_notice("Enter the 8-character code shown on the other device.".into());
            return;
        };
        if self.device_request(DeviceRequest::Join(code)) {
            ui.set_device_notice("Looking for the device…".into());
            ui.set_pairing(true);
        }
    }

    fn device_event(self: &Rc<Self>, event: DeviceEvent) {
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        match event {
            DeviceEvent::Paired(peers) => ui.set_paired_devices(self.peer_model(peers)),
            DeviceEvent::AwaitingApproval => {
                ui.set_device_notice("Accept the request on the other device.".into());
            }
            DeviceEvent::AskAllow(Some(name)) => {
                ui.set_allow_name(name.into());
                if ui.get_screen() != Screen::Pairing {
                    self.navigate(Screen::Pairing);
                }
                self.show_main();
            }
            DeviceEvent::AskAllow(None) => {
                ui.set_allow_name("".into());
                ui.set_code_notice("".into());
            }
            DeviceEvent::PairResult(result) => {
                ui.set_pairing(false);
                match result {
                    Ok(devices::PairedDevice { name, settings }) => {
                        let adopted = match settings {
                            Some(settings) => self.inherit_preferences(&settings),
                            None => Ok(false),
                        };
                        if ui.get_screen() == Screen::AddDevice {
                            self.navigate(Screen::Devices);
                        }
                        let notice = match adopted {
                            Ok(true) => format!("Paired with {name} and copied its settings"),
                            Ok(false) => format!("Paired with {name}"),
                            Err(error) => {
                                format!("Paired with {name}. Could not copy settings: {error}")
                            }
                        };
                        ui.set_device_notice(notice.into());
                    }
                    Err(error) => ui.set_device_notice(error.into()),
                }
            }
            DeviceEvent::PairingCode { code, link } => {
                ui.set_pairing_qr(pairing_qr(&link));
                ui.set_shown_code(screens::model(code.chars().map(|c| c.to_string().into()).collect()));
                ui.set_code_seconds(devices::CODE_LIFETIME.as_secs() as i32);
            }
            DeviceEvent::PairedWith(name) => {
                self.pairing_open.set(false);
                ui.set_allow_name("".into());
                ui.set_code_notice("".into());
                ui.set_device_notice(format!("Paired with {name}").into());
                self.navigate(Screen::Devices);
            }
            DeviceEvent::PairingClosed => {
                self.pairing_open.set(false);
                ui.set_allow_name("".into());
                ui.set_pairing_qr(Default::default());
                ui.set_shown_code(Default::default());
                ui.set_code_seconds(0);
                ui.set_code_notice("Pairing closed after too many wrong codes.".into());
            }
            // Another device changed the shared history (new clips, pins, edits, deletions).
            DeviceEvent::Changed => self.refresh_history(),
            // A clip copied on another device: ready to paste here. Always on, never re-recorded.
            DeviceEvent::Clipboard(clip) => {
                self.sync_sound();
                if let Err(error) = self.platform.copy_quietly(clip) {
                    self.set_status(error);
                }
            }
            DeviceEvent::Transfer { received, total, .. } => {
                if received >= total {
                    self.sync_sound();
                    self.refresh_history();
                }
            }
            DeviceEvent::Status(message) => {
                ui.set_device_notice(message.clone().into());
                self.set_status(message);
            }
        }
    }

    fn inherit_preferences(
        self: &Rc<Self>,
        settings: &preferences::Portable,
    ) -> history::Result<bool> {
        if !self.store.borrow_mut().inherit_preferences(settings)? {
            return Ok(false);
        }
        let automatic_ocr = self.store.borrow().preference("auto-ocr", true);
        self.apply_theme();
        self.apply_device_options();
        if let Some(ui) = self.main.upgrade() {
            ui.set_automatic_ocr(automatic_ocr);
            self.update_ocr_languages(&ui);
        }
        self.update_settings();
        self.advance_ocr();
        Ok(true)
    }

    fn update_ocr_languages(&self, ui: &FeatherClip) {
        let selected = ocr::configured_languages(&self.store.borrow());
        let language_row = |language: &ocr::Language| OcrLanguageRow {
            code: language.code.into(),
            name: language.name.into(),
            available: P::ocr_available(language),
        };
        ui.set_active_ocr_languages(screens::model(
            selected
                .iter()
                .map(|language| language_row(language))
                .collect(),
        ));
        ui.set_ocr_languages(screens::model(
            ocr::LANGUAGES
                .iter()
                .filter(|language| !selected.iter().any(|active| active.code == language.code))
                .map(language_row)
                .collect(),
        ));
    }

    fn set_automatic_ocr(&self, enabled: bool) {
        let result = self.store.borrow_mut().set_auto_ocr(enabled);
        match result {
            Ok(()) => {
                if let Some(ui) = self.main.upgrade() {
                    ui.set_automatic_ocr(enabled);
                    ui.set_ocr_notice("".into());
                }
                self.apply_device_options();
                self.advance_ocr();
            }
            Err(error) => self.ocr_status(&error.to_string()),
        }
    }

    fn advance_ocr(&self) {
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        if ui.get_ocr_busy() || self.automatic_ocr_job.get().is_some() {
            return;
        }
        if let Some(id) = self.pending_manual_ocr.take() {
            self.copy_image_text(id);
            if ui.get_ocr_busy() {
                return;
            }
        }
        let (job, path) = {
            let store = self.store.borrow();
            match (store.next_image_ocr_job(), store.path()) {
                (Ok(Some(job)), Some(path)) => (job, path),
                (Err(error), _) => {
                    eprintln!("Could not check the OCR queue: {error}");
                    return;
                }
                _ => return,
            }
        };
        let languages = ocr::configured_languages(&self.store.borrow());
        let weak = ui.as_weak();
        self.automatic_ocr_job.set(Some(job));
        if let Err(error) = std::thread::Builder::new()
            .name("ocr-index".into())
            .spawn(move || {
                let (result, retry) = match Store::image_for_ocr(&path, job) {
                    Ok(Some(png)) => (P::recognize_text(&png, &languages), false),
                    Ok(None) => (Ok(String::new()), false),
                    Err(error) => (Err(error), true),
                };
                let (text, error) = match result {
                    Ok(text) => (text, String::new()),
                    Err(error) => (String::new(), error.to_string()),
                };
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.invoke_ocr_index_completed(text.into(), error.into(), retry);
                });
            })
        {
            self.automatic_ocr_job.set(None);
            eprintln!("Could not start automatic OCR: {error}");
        }
    }

    fn finish_automatic_ocr(&self, text: &str, error: &str, retry: bool) {
        let Some(job) = self.automatic_ocr_job.take() else {
            return;
        };
        if !error.is_empty() {
            eprintln!("Automatic OCR: {error}");
        }
        if retry {
            return;
        }
        let result = self.store.borrow_mut().finish_image_ocr(job, text);
        match result {
            Ok(true) => self.refresh_history(),
            Ok(false) => {}
            Err(error) => {
                eprintln!("Could not update the image search index: {error}");
                return;
            }
        }
        self.advance_ocr();
    }

    fn save_ocr_languages(
        &self,
        ui: &FeatherClip,
        languages: &[&ocr::Language],
    ) -> history::Result<()> {
        self.store
            .borrow()
            .set_value("ocr-languages", &ocr::language_codes(languages))?;
        self.apply_device_options();
        self.update_ocr_languages(ui);
        Ok(())
    }

    fn enable_ocr_language(
        &self,
        ui: &FeatherClip,
        language: &'static ocr::Language,
    ) -> history::Result<()> {
        if !P::ocr_available(language) {
            return Err("Download this language pack first.".into());
        }
        let mut languages = ocr::configured_languages(&self.store.borrow());
        if !languages.iter().any(|active| active.code == language.code) {
            languages.push(language);
        }
        self.save_ocr_languages(ui, &languages)
    }

    fn change_ocr_order(&self, index: i32, direction: i32) -> history::Result<()> {
        let Some(ui) = self.main.upgrade() else {
            return Ok(());
        };
        let mut languages = ocr::configured_languages(&self.store.borrow());
        let Ok(index) = usize::try_from(index) else {
            return Ok(());
        };
        if index >= languages.len() {
            return Ok(());
        }
        match direction {
            0 if languages.len() > 1 => {
                languages.remove(index);
            }
            -1 | 1 => {
                if let Some(next) = index.checked_add_signed(direction as isize)
                    && next < languages.len()
                {
                    languages.swap(index, next);
                }
            }
            _ => return Ok(()),
        }
        self.save_ocr_languages(&ui, &languages)
    }

    fn start_ocr_task(
        &self,
        label: &str,
        work: impl FnOnce(slint::Weak<FeatherClip>) + Send + 'static,
    ) {
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        if ui.get_ocr_busy() {
            return;
        }
        ui.set_ocr_busy(true);
        if !label.is_empty() {
            self.ocr_status(label);
        }
        let weak = ui.as_weak();
        if let Err(error) = std::thread::Builder::new()
            .name("ocr".into())
            .spawn(move || work(weak))
        {
            ui.set_ocr_busy(false);
            self.ocr_status(&error.to_string());
        }
    }

    fn ocr_status(&self, message: &str) {
        if let Some(ui) = self.main.upgrade() {
            ui.set_ocr_notice(message.into());
        }
        if let Some(history) = self.history.borrow().as_ref() {
            history.set_notice(message.into());
        }
    }

    fn download_ocr(&self, language: &'static ocr::Language) {
        self.start_ocr_task(&format!("Downloading {}…", language.name), move |weak| {
            let error = P::download_ocr(language)
                .err()
                .map(|error| error.to_string())
                .unwrap_or_default();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.invoke_ocr_download_completed(language.code.into(), error.into());
            });
        });
    }

    fn copy_image_text(&self, id: i32) {
        if self.automatic_ocr_job.get().is_some() {
            self.pending_manual_ocr.set(Some(id));
            return;
        }
        if self.main.upgrade().is_none_or(|ui| ui.get_ocr_busy()) {
            return;
        }
        let png = match self.store.borrow().get(id) {
            Ok(Some(clip)) => clip.image,
            Err(error) => {
                self.ocr_status(&error.to_string());
                return;
            }
            Ok(None) => None,
        };
        let Some(png) = png else {
            self.ocr_status("Clipboard image is no longer available.");
            return;
        };
        // Text the automatic pass already found is copied straight away; otherwise the
        // image is read again, more thoroughly, and the result kept for search.
        let known = self.store.borrow().ocr_text(id).ok().flatten().filter(|text| !text.trim().is_empty());
        if let Some(text) = known {
            self.finish_ocr(text.into(), "");
            return;
        }
        self.manual_ocr_image.set(Some(id));
        let languages = ocr::configured_languages(&self.store.borrow());
        self.start_ocr_task("Reading the text in this image…", move |weak| {
            let (text, error) = match P::recognize_text_thorough(&png, &languages) {
                Ok(text) => (text, String::new()),
                Err(error) => (String::new(), error.to_string()),
            };
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.invoke_ocr_completed(text.into(), error.into());
            });
        });
    }

    fn finish_ocr(&self, text: SharedString, error: &str) {
        if let Some(ui) = self.main.upgrade() {
            ui.set_ocr_busy(false);
        }
        if let Some(id) = self.manual_ocr_image.take()
            && error.is_empty()
            && !text.is_empty()
            && let Err(error) = self.store.borrow().set_ocr_text(id, &text)
        {
            eprintln!("Could not keep the recognized text: {error}");
        }
        if !error.is_empty() {
            self.ocr_status(error);
            return;
        }
        if text.is_empty() {
            self.ocr_status("No text found in this image.");
            return;
        }
        let mut clip = Clip::text(text.into());
        clip.kind = Kind::Text;
        if let Err(error) = self.platform.copy_quietly(clip) {
            self.ocr_status(error);
        }
    }

    fn operate_path(&self, filename: &str) {
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        let path = Path::new(filename.trim());
        let result = match ui.get_screen() {
            Screen::StorageDirectory => history::data_path()
                .and_then(|active| {
                    storage::schedule_directory(
                        path,
                        active.parent().ok_or("Cannot locate current directory")?,
                    )
                })
                .map(|scheduled| {
                    if scheduled {
                        "New directory scheduled. Quit and reopen FeatherClip to switch.".into()
                    } else {
                        "Using the current directory.".into()
                    }
                }),
            Screen::SyncPort => self.save_sync_port(filename.trim(), &ui),
            _ => return,
        };
        match result {
            Ok(message) => {
                self.update_history();
                self.set_status(message);
            }
            Err(error) => self.set_status(error.to_string()),
        }
    }

    fn save_sync_port(&self, value: &str, ui: &FeatherClip) -> history::Result<String> {
        let port = value
            .parse::<u16>()
            .ok()
            .filter(|port| *port >= 1024)
            .ok_or("Enter a port between 1024 and 65535.")?;
        let active = self.sync_port == Some(port);
        if !active {
            devices::check_port(port)
                .map_err(|error| format!("Port {port} is unavailable: {error}"))?;
        }
        let value = port.to_string();
        self.store.borrow().set_value("sync-port", &value)?;
        ui.set_sync_port(value.into());
        Ok(if active {
            format!("FeatherClip is using port {port}.")
        } else {
            format!("Port {port} saved. Quit and reopen FeatherClip to apply it.")
        })
    }

    fn rename_device(&self, name: &str) {
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        let name = name.trim();
        if !devices::valid_name(name) {
            ui.set_status("Enter a device name of 1–32 characters without line breaks.".into());
            return;
        }
        if let Err(error) = self.store.borrow().set_value("device-name", name) {
            ui.set_status(error.to_string().into());
            return;
        }
        ui.set_device_name(name.into());
        let status = match &self.devices {
            Some(devices) => devices.rename(name).err().map_or(
                "Device name saved.",
                |_| "Device name saved. Paired devices see it the next time they connect.",
            ),
            None => "Device name saved.",
        };
        ui.set_status(status.into());
    }

    fn reset_selection(&self) {
        self.marked_clips.borrow_mut().clear();
        self.explicit_selection.set(false);
        self.selection_anchor.set(None);
        if let Some(ui) = self.history.borrow().as_ref() {
            self.show_selection(ui);
        }
    }

    fn show_selection(&self, ui: &HistoryWindow) {
        let marked = self.marked_clips.borrow();
        let marks = if !self.explicit_selection.get() {
            Vec::new()
        } else {
            ui.get_items()
                .iter()
                .map(|row| marked.contains(&row.id))
                .collect()
        };
        ui.set_marks(screens::model(marks));
        ui.set_marked_count(marked.len() as i32);
        let pinned = ui
            .get_items()
            .iter()
            .filter(|row| row.pinned && marked.contains(&row.id))
            .count();
        ui.set_marked_pinned_count(pinned as i32);
        let one_file = marked.len() == 1 && ui.get_items().iter().any(|row| row.kind == "file" && marked.contains(&row.id));
        ui.set_marked_file(one_file);
    }

    fn select_history(&self, index: i32, control: bool, shift: bool) {
        let history = self.history.borrow();
        let Some(ui) = history.as_ref() else { return };
        let rows = ui.get_items();
        let Some(row) = rows.row_data(index as usize) else {
            return;
        };
        let lead = rows
            .row_data(ui.get_selected_index() as usize)
            .map(|row| row.id);
        let mut selected = self.marked_clips.borrow_mut();
        if shift {
            self.explicit_selection.set(true);
            let anchor = self.selection_anchor.get().or(lead).unwrap_or(row.id);
            self.selection_anchor.set(Some(anchor));
            let start = rows
                .iter()
                .position(|row| row.id == anchor)
                .unwrap_or(index as usize);
            let end = index as usize;
            if !control {
                selected.clear();
            }
            selected.extend(
                rows.iter()
                    .skip(start.min(end))
                    .take(start.abs_diff(end) + 1)
                    .map(|row| row.id),
            );
        } else {
            self.selection_anchor.set(Some(row.id));
            if control {
                if !self.explicit_selection.replace(true) {
                    selected.extend(lead);
                }
                if !selected.remove(&row.id) {
                    selected.insert(row.id);
                }
            } else {
                self.explicit_selection.set(false);
                selected.clear();
            }
        }
        drop(selected);
        ui.set_selected_index(index);
        self.show_selection(ui);
    }

    fn remove_clip(&self, id: i32, selection: bool) {
        let result = if selection {
            let mut marked = self.marked_clips.borrow_mut();
            let result = self.store.borrow_mut().remove_many(&marked);
            if result.is_ok() {
                marked.clear();
                self.explicit_selection.set(false);
                self.selection_anchor.set(None);
            }
            result
        } else {
            self.store.borrow().remove(id)
        };
        if let Err(error) = result {
            self.set_status(error.to_string());
        }
        self.update_history();
    }

    fn update_history(&self) {
        // Every local history change (capture, pin, edit, delete, import) goes to paired devices.
        if let Some(devices) = &self.devices {
            devices.changed();
        }
        self.refresh_history();
    }

    /// Shows the history as stored, without waking sync: for search, filters, paging and
    /// changes that came from other devices or stay on this one (OCR).
    fn refresh_history(&self) {
        if self.store.borrow().next_expiry().is_some() {
            watch_private();
        }
        if self
            .main
            .upgrade()
            .is_some_and(|ui| ui.get_screen() == Screen::Storage)
        {
            self.update_statistics();
        }
        if let Some(ui) = self.history.borrow().as_ref()
            && ui.window().is_visible()
        {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            let mut existing: HashMap<_, _> = ui
                .get_items()
                .iter()
                .filter(|row| {
                    row.preview.size().width > 0
                        || !row.link_title.is_empty()
                        || !row.link_description.is_empty()
                })
                .map(|row| (row.id, row))
                .collect();
            let filter = match self.filter.get() {
                1 => Some(Kind::Text),
                2 => Some(Kind::Link),
                3 => Some(Kind::Html),
                4 => Some(Kind::Image),
                5 => Some(Kind::File),
                _ => None,
            };
            let limit = self.history_limit.get();
            let items = self
                .store
                .borrow()
                .search_with_limit(&self.query.borrow(), filter, limit);
            match items {
                Ok(items) => {
                    ui.set_can_load_more(items.len() as i64 == limit);
                    let selected = ui.get_items().row_data(ui.get_selected_index() as usize);
                    let rows: Vec<_> = items
                        .into_iter()
                        .map(|item| {
                            let mut row = history_row(item, now);
                            if let Some(previous) = existing.remove(&row.id)
                                && row.fingerprint == previous.fingerprint
                            {
                                row.preview = previous.preview;
                                row.link_title = previous.link_title;
                                row.link_description = previous.link_description;
                            }
                            row
                        })
                        .collect();
                    ui.set_pinned_count(rows.iter().take_while(|row| row.pinned).count() as i32);
                    let selected_index = selected
                        .and_then(|selected| rows.iter().position(|row| row.id == selected.id));
                    self.marked_clips
                        .borrow_mut()
                        .retain(|id| rows.iter().any(|row| row.id == *id));
                    ui.set_items(screens::model(rows));
                    self.show_selection(ui);
                    if let Some(index) = selected_index {
                        ui.invoke_focus_card(index as i32);
                    }
                    self.request_previews(ui);
                }
                Err(error) => ui.set_notice(error.to_string().into()),
            }
        }
    }

    fn request_previews(&self, ui: &HistoryWindow) {
        if ui.window().is_visible() {
            self.previews
                .get_or_init(|| previews::Previews::new(ui.as_weak()))
                .request(ui);
        }
    }

    fn close_history_then(self: &Rc<Self>, action: impl FnOnce(&Rc<Self>) + 'static) {
        if let Some(ui) = self.history.borrow().as_ref() {
            let app = Rc::downgrade(self);
            self.platform.close_history_window_then(
                ui,
                Box::new(move || {
                    if let Some(app) = app.upgrade() {
                        action(&app);
                    }
                }),
            );
        }
    }

    fn update_tray(self: &Rc<Self>) {
        let native = self.platform.native_tray();
        let mut fallback = self.tray.borrow_mut();
        if native {
            if let Some(tray) = fallback.take() {
                let _ = tray.hide();
            }
        } else if fallback.is_none()
            && let Ok(tray) = FeatherClipTray::new()
        {
            tray.on_show_main(self.action(|app| app.show_main()));
            tray.on_show_history(self.action(|app| app.show_history()));
            tray.on_toggle_history(self.action(|app| app.toggle_history()));
            tray.on_quit(|| {
                let _ = slint::quit_event_loop();
            });
            let _ = tray.show();
            *fallback = Some(tray);
        }
    }

    fn show_history(self: &Rc<Self>) {
        if !self.platform.history_window_open() {
            self.toggle_history();
        }
    }

    fn show_main(&self) {
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        if let Err(error) = ui.show() {
            self.set_status(error.to_string());
            return;
        }
        self.platform.focus_window(ui.window());
        watch_peers();
    }

    fn toggle_history(self: &Rc<Self>) {
        crate::paste_wait::cancel();
        // The expiry timer runs on a clock that pauses during sleep: check on opening too.
        if !self.platform.history_window_open() {
            self.remove_expired_private();
        }
        let result = (|| {
            if self.history.borrow().is_none() {
                let ui = self.platform.create_history_window()?;
                ui.global::<Palette>().set_dark(self.dark.get());
                ui.set_scroll_sensitivity(self.store.borrow().number(
                    "scroll-sensitivity",
                    i64::from(crate::SCROLL_SENSITIVITY_DEFAULT),
                    i64::from(crate::SCROLL_SENSITIVITY_MIN),
                    i64::from(crate::SCROLL_SENSITIVITY_MAX),
                ) as i32);
                ui.set_font_family(screens::FONT_FAMILY.into());
                ui.on_cut(self.handler(|app, id| {
                    let result = app.store.borrow().get(id).and_then(|clip| {
                        app.platform
                            .cut(id, clip.ok_or("Clipboard entry was removed")?)?;
                        Ok(())
                    });
                    if let Err(error) = result {
                        app.set_status(error.to_string());
                    }
                }));
                ui.on_search(self.handler(|app, query: SharedString| {
                    app.reset_selection();
                    *app.query.borrow_mut() = query.to_string();
                    app.history_limit.set(HISTORY_PAGE_SIZE);
                    app.refresh_history();
                }));
                ui.on_filter(self.handler(|app, filter| {
                    app.reset_selection();
                    app.filter.set(filter);
                    app.history_limit.set(HISTORY_PAGE_SIZE);
                    app.refresh_history();
                }));
                ui.on_load_more(self.action(|app| {
                    app.history_limit
                        .set(app.history_limit.get() + HISTORY_PAGE_SIZE);
                    app.refresh_history();
                }));
                ui.on_refresh_previews(self.action(|app| {
                    if let Some(ui) = app.history.borrow().as_ref() {
                        app.request_previews(ui);
                    }
                }));
                // Closed most of the time: the pages the history read needn't stay in memory.
                ui.on_closed(self.action(|app| app.store.borrow().shrink_memory()));
                ui.on_add_file(self.action(|app| app.choose_path(false)));
                let app = Rc::downgrade(self);
                characters::connect(
                    &ui,
                    move |symbols| {
                        app.upgrade().map(|app| characters::recents(&app.store.borrow(), symbols)).unwrap_or_default()
                    },
                    |glyph| P::symbol_font(glyph).map(SharedString::from),
                );
                let insert = self.handler(|app, (value, symbols): (SharedString, bool)| {
                    characters::remember(&app.store.borrow(), symbols, &value);
                    if let Some(ui) = app.history.borrow().as_ref() {
                        ui.set_recent_version(ui.get_recent_version() + 1);
                    }
                    app.paste_clip(Clip::text(value.into()), false);
                });
                ui.on_insert_character(move |value, symbols| insert((value, symbols)));
                ui.on_copy(self.handler(|app, id| {
                    app.copy(id);
                }));
                ui.on_paste(self.handler(|app, id| app.paste(id)));
                let drag = self.handler(|app, (id, geometry)| app.drag(id, geometry));
                ui.on_drag(move |id, geometry| drag((id, geometry)));
                ui.on_detail(self.handler(|app, id| {
                    // Images open in the desktop's image viewer; text opens in the editor.
                    let image = matches!(app.store.borrow().get(id), Ok(Some(clip)) if clip.kind == Kind::Image);
                    if image {
                        app.close_history_then(move |app| app.open_image(id));
                    } else {
                        app.close_history_then(move |app| app.show_detail(id));
                    }
                }));
                ui.on_copy_image_text(self.handler(|app, id| {
                    app.copy_image_text(id);
                }));
                ui.on_toggle_pin(self.handler(|app, id| {
                    if let Err(error) = app.store.borrow().toggle_pin(id) {
                        app.set_status(error.to_string());
                    }
                    app.update_history();
                }));
                let select = self.handler(|app, (index, control, shift)| {
                    app.select_history(index, control, shift);
                });
                ui.on_select_card(move |index, control, shift| select((index, control, shift)));
                let remove = self.handler(|app, (id, selection)| app.remove_clip(id, selection));
                ui.on_remove_item(move |id, selection| remove((id, selection)));
                let weak = ui.as_weak();
                ui.on_unpinned_from(move |start| {
                    let Some(ui) = weak.upgrade() else { return -1 };
                    let items = ui.get_items();
                    (start.max(0) as usize..items.row_count())
                        .find(|&index| items.row_data(index).is_some_and(|row| !row.pinned))
                        .map_or(-1, |index| index as i32)
                });
                ui.on_show_main(self.action(|app| {
                    app.close_history_then(|app| {
                        app.navigate(Screen::Settings);
                        app.show_main();
                    });
                }));
                self.platform.connect_history_window(&ui);
                *self.history.borrow_mut() = Some(ui);
            }
            if !self.platform.history_window_open() {
                self.reset_selection();
            }
            let history = self.history.borrow();
            let ui = history.as_ref().expect("history window initialized");
            let height = self.store.borrow().number("dock-height", 354, 290, 460) as f32;
            self.platform.toggle_history_window(ui, height)
        })();
        if let Err(error) = result {
            self.set_status(error.to_string());
        }
        self.update_history();
    }

    fn show_detail(self: &Rc<Self>, id: i32) {
        let result = (|| -> history::Result<()> {
            let clip = self
                .store
                .borrow()
                .get(id)?
                .ok_or("Clipboard entry was removed")?;
            let ui = PasteDetail::new()?;
            ui.global::<Palette>().set_dark(self.dark.get());
            ui.set_heading(format!("Clipboard entry · {}", clip.kind.key()).into());
            // Private text can be looked at, not edited.
            let editable = clip.kind != Kind::Image && !clip.private;
            ui.set_editable(editable);
            ui.set_font_family(screens::FONT_FAMILY.into());
            ui.set_content(clip.body.into());
            if let Some(png) = clip.image {
                let image = images::decode_image(&png)?;
                let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                    image.as_raw(),
                    image.width(),
                    image.height(),
                );
                ui.set_preview(slint::Image::from_rgba8(pixels));
                ui.set_has_image(true);
            }
            let weak = ui.as_weak();
            let release = self.action(Self::release_detail);
            ui.on_dismiss(move || {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.hide();
                }
                release();
            });
            let release = self.action(Self::release_detail);
            ui.window().on_close_requested(move || {
                release();
                slint::CloseRequestResponse::HideWindow
            });
            let weak = ui.as_weak();
            let save = self.handler(move |app, body: SharedString| {
                let result = app.store.borrow().edit(id, body.into());
                match result {
                    Ok(()) => {
                        app.update_history();
                        if let Some(ui) = weak.upgrade() {
                            let _ = ui.hide();
                        }
                        app.release_detail();
                    }
                    Err(error) => app.set_status(error.to_string()),
                }
            });
            ui.on_save(save);
            if let Some(previous) = self.detail.borrow_mut().replace(ui.clone_strong()) {
                previous.hide()?;
            }
            ui.show()?;
            self.platform.focus_window(ui.window());
            Ok(())
        })();
        if let Err(error) = result {
            self.set_status(error.to_string());
        }
    }

    /// Drops a hidden detail window and its full-size decoded image (up to 48 MiB).
    /// Deferred so the window is never destroyed inside one of its own callbacks.
    fn release_detail(self: &Rc<Self>) {
        let app = Rc::downgrade(self);
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(app) = app.upgrade() {
                let mut detail = app.detail.borrow_mut();
                if detail.as_ref().is_some_and(|ui| !ui.window().is_visible()) {
                    detail.take();
                }
            }
        });
    }

    fn copy(&self, id: i32) -> bool {
        let result = self.store.borrow().get(id).and_then(|entry| {
            let clip = entry.ok_or("Clipboard entry was removed")?;
            self.platform.copy(clip)?;
            Ok(())
        });
        match result {
            Ok(()) => true,
            Err(error) => {
                self.set_status(error.to_string());
                false
            }
        }
    }

    /// A clip ready to leave FeatherClip: images carry the file name they get when pasted
    /// into or dropped on a folder (older clips are named after when they were copied).
    fn outgoing_clip(&self, id: i32) -> history::Result<Option<Clip>> {
        let store = self.store.borrow();
        let Some(mut clip) = store.get(id)? else {
            return Ok(None);
        };
        if clip.kind == Kind::Image {
            clip.body = clip.image_file_name(store.saved_at(id)?);
        }
        Ok(Some(clip))
    }

    fn paste(&self, id: i32) {
        let result = self.outgoing_clip(id);
        match result {
            Ok(Some(clip)) if clip.kind == Kind::File => self.open_file(&clip),
            Ok(Some(clip)) => {
                // Pasting a clip that a remote desktop session brought here must not record
                // it as copied on this device: it would start to sync.
                let record = clip.source == history::Source::Here;
                self.paste_clip(clip, record);
            }
            Ok(None) => self.set_status("Clipboard entry was removed"),
            Err(error) => self.set_status(error.to_string()),
        }
    }

    fn paste_clip(&self, clip: Clip, record: bool) {
        if let Some(ui) = self.history.borrow().as_ref() {
            self.platform.paste(ui, clip, record);
        }
    }

    fn choose_path(self: &Rc<Self>, folder: bool) {
        if self.choosing_path.replace(true) {
            return;
        }
        let start = move |app: &Rc<Self>| {
            let events = app.picker_events.clone();
            let view = app.main.clone();
            if let Err(error) = std::thread::Builder::new()
                .name("file-picker".into())
                .spawn(move || {
                    let result = P::choose_path(folder).map_err(|error| error.to_string());
                    if events.send(EventMessage::PathChosen { folder, result }).is_ok() {
                        let _ = view.upgrade_in_event_loop(|ui| ui.invoke_drain_clipboard());
                    }
                })
            {
                app.choosing_path.set(false);
                app.set_status(error.to_string());
            }
        };
        if folder {
            start(self);
        } else {
            self.close_history_then(start);
        }
    }

    /// Settings › Sync › Sound when a clip arrives. At most one chime every two seconds, and
    /// none while the desktop is in Do Not Disturb.
    fn sync_sound(&self) {
        if !self.store.borrow().preference("sync-sound", true)
            || self.last_sound.get().is_some_and(|last| last.elapsed() < std::time::Duration::from_secs(2))
        {
            return;
        }
        self.last_sound.set(Some(std::time::Instant::now()));
        P::play_sound(screens::selected_sound(&self.store.borrow()), false);
    }

    /// One file from + › Add file: a picture becomes an image clip (named after the file)
    /// when it fits the image limit, anything else a file clip. `Ok(false)`: already there.
    fn add_picked(&self, path: &std::path::Path) -> Result<bool, String> {
        if is_image_file(path)
            && let Ok(clip) = images::image_from_file(path)
        {
            let limit = self.store.borrow().number("image-clip-limit", 48, 1, 48);
            if clip.size() <= limit * history::MIB {
                return self.store.borrow().capture(&clip).map_err(|error| error.to_string());
            }
        }
        files::add(&self.store.borrow(), path, None).map_err(|error| error.to_string())
    }

    /// Opens an image clip in the default image app, from a private copy named like the
    /// clip ("Screenshot <date> <time>.png" or its original file name).
    fn open_image(&self, id: i32) {
        let result = (|| -> history::Result<()> {
            use featherclip_core::private_fs::{self, DirBuilderExt as _, OpenOptionsExt as _};
            let clip = self.outgoing_clip(id)?.ok_or("Clipboard entry was removed")?;
            let png = clip.image.as_deref().ok_or("Missing image")?;
            let directory = P::viewer_directory().ok_or("No cache folder")?;
            std::fs::DirBuilder::new().mode(0o700).recursive(true).create(&directory)?;
            private_fs::set_mode(&directory, 0o700)?;
            let copy = tempfile::Builder::new().prefix("view-").tempdir_in(directory)?;
            private_fs::set_mode(copy.path(), 0o700)?;
            let path = copy.path().join(&clip.body);
            use std::io::Write as _;
            std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600)
                .open(&path)?.write_all(png)?;
            P::open_path(&path)?;
            slint::Timer::single_shot(OPEN_IMAGE_LIFETIME, move || drop(copy));
            Ok(())
        })();
        if let Err(error) = result {
            self.set_status(format!("Could not open the image: {error}"));
        }
    }

    fn open_file(&self, clip: &Clip) {
        let Some(info) = &clip.file else { return };
        match (&info.path, info.ready) {
            (Some(path), true) if std::path::Path::new(path).exists() => {
                if let Err(error) = P::open_path(std::path::Path::new(path)) {
                    self.set_status(format!("Could not open the file: {error}"));
                }
            }
            (_, false) => self.set_status("The file is still being received"),
            _ => self.set_status("The saved file was removed from this device"),
        }
    }

    fn drag(self: &Rc<Self>, id: i32, geometry: DragGeometry) {
        if !self.platform.can_drag() {
            return;
        }
        let result = (|| -> history::Result<()> {
            let clip = self.outgoing_clip(id)?.ok_or("Clipboard entry was removed")?;
            match self.history.borrow().as_ref() {
                Some(ui) => self.platform.drag(ui, clip, geometry),
                None => Ok(()),
            }
        })();
        if let Err(error) = result {
            self.set_status(error.to_string());
        }
    }

    fn show_shortcut(&self, binding: Option<P::Shortcut>) {
        let accelerator = binding
            .as_ref()
            .map_or_else(String::new, P::Shortcut::accelerator);
        if let Err(error) = self
            .store
            .borrow()
            .set_value(crate::SHORTCUT_PREFERENCE, &accelerator)
        {
            self.set_status(format!("Could not save the shortcut: {error}"));
        }
        self.update_settings();
    }

    fn save_shortcut(&self) {
        let Some(ui) = self.main.upgrade() else {
            return;
        };
        match self.platform.set_shortcut(self.pending_shortcut.borrow().clone()) {
            Ok(()) => {
                ui.set_shortcut_saving(true);
                ui.set_shortcut_error("".into());
            }
            Err(error) => ui.set_shortcut_error(error.into()),
        }
    }

    fn clipboard_event(self: &Rc<Self>, event: EventMessage<P::Shortcut>) {
        match event {
            EventMessage::Cut(id, fingerprint) => {
                let result = self.store.borrow().remove_matching(id, &fingerprint);
                if let Err(error) = result {
                    self.set_status(error.to_string());
                }
                self.update_history();
            }
            EventMessage::Captured(clip) => {
                let clip_limit = if clip.kind == Kind::Image {
                    self.store.borrow().number("image-clip-limit", 48, 1, 48)
                } else {
                    self.store.borrow().number("text-clip-limit", 8, 1, 8)
                };
                if devices::is_pairing_code(&clip) || clip.size() > clip_limit * history::MIB {
                    return;
                }
                let result = self.store.borrow().capture(&clip);
                match result {
                    Ok(true) => self.update_history(),
                    Ok(false) => {}
                    Err(error) => self.set_status(error.to_string()),
                }
            }
            EventMessage::PathChosen { folder, result } => {
                self.choosing_path.set(false);
                if !folder {
                    self.show_history();
                }
                let paths = match result {
                    Ok(paths) => paths,
                    Err(error) => return self.set_status(error),
                };
                if folder {
                    if let Some(path) = paths.first() {
                        let outcome = files::set_folder(&self.store.borrow(), path);
                        match outcome {
                            Ok(_) => self.update_settings(),
                            Err(error) => self.set_status(error.to_string()),
                        }
                    }
                    return;
                }
                // Each picked file becomes its own clip, in the order picked.
                let (mut added, mut repeated, mut failed) = (0, 0, None);
                for path in &paths {
                    match self.add_picked(path) {
                        Ok(true) => added += 1,
                        Ok(false) => repeated += 1,
                        Err(error) => failed = Some(error),
                    }
                }
                self.update_history();
                if let Some(error) = failed {
                    self.set_status(error);
                } else if repeated > 0 && added == 0 {
                    self.set_status(if repeated == 1 { "That file is already in your history" } else { "Those files are already in your history" });
                } else if repeated > 0 {
                    self.set_status(format!("Added {added}; {repeated} already in your history"));
                }
            }
            EventMessage::Status(message) => self.set_status(message),
            EventMessage::PasteAccess { enabled, message } => {
                self.paste_access.set(Some(enabled));
                self.update_settings();
                self.set_status(message);
            }
            EventMessage::History => {
                if self
                    .main
                    .upgrade()
                    .is_none_or(|ui| !ui.get_shortcut_dialog())
                {
                    self.toggle_history();
                }
            }
            EventMessage::ShortcutReady(binding) => self.show_shortcut(Some(binding)),
            EventMessage::ShortcutChanged(result) => {
                if let Some(ui) = self.main.upgrade() {
                    ui.set_shortcut_saving(false);
                    match result {
                        Ok((binding, needs_restart)) => {
                            self.show_shortcut(binding);
                            ui.set_shortcut_dialog(false);
                            if needs_restart {
                                self.set_status(
                                    "Reopen FeatherClip to request the shortcut from your desktop.",
                                );
                            }
                        }
                        Err(error) => ui.set_shortcut_error(error.into()),
                    }
                }
            }
        }
    }
}

fn platform_icon(platform: &str) -> &'static str {
    match platform {
        "Android" => "phone",
        "Windows" => "windows",
        "Linux" => "linux",
        _ => "laptop",
    }
}

/// "Seen 5 min ago" for an offline device.
fn seen_ago(seen: Option<i64>) -> String {
    let Some(seen) = seen else {
        return "Offline".into();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64);
    let minutes = (now - seen).max(0) / 60;
    match minutes {
        0 => "Offline · seen just now".into(),
        1..=59 => format!("Offline · seen {minutes} min ago"),
        60..=1439 => format!("Offline · seen {} h ago", minutes / 60),
        _ => format!("Offline · seen {} days ago", minutes / 1440),
    }
}

pub(crate) fn pairing_qr(code: &str) -> slint::Image {
    let Ok(qr) = qrcode::QrCode::new(code.as_bytes()) else {
        return slint::Image::default();
    };
    let modules = qr.width();
    let scale = 6;
    let size = (modules + 8) * scale;
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(size as u32, size as u32);
    for (index, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let x = index % size / scale;
        let y = index / size / scale;
        let dark = (4..modules + 4).contains(&x)
            && (4..modules + 4).contains(&y)
            && qr[(x - 4, y - 4)] == qrcode::Color::Dark;
        let value = if dark { 0 } else { 255 };
        *pixel = slint::Rgba8Pixel::new(value, value, value, 255);
    }
    slint::Image::from_rgba8(pixels)
}

fn history_row(item: history::Summary, now: i64) -> HistoryRow {
    let title = item
        .text
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(80)
        .collect::<String>();
    let title = if item.kind == Kind::Link {
        url::Url::parse(&item.text)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or(title)
    } else {
        title
    };

    let elapsed = (now - item.saved_at).max(0);
    let age = match elapsed {
        0..=59 => "Just now".to_owned(),
        60..=119 => "1 minute ago".to_owned(),
        120..=3599 => format!("{} minutes ago", elapsed / 60),
        3600..=7199 => "1 hour ago".to_owned(),
        7200..=86399 => format!("{} hours ago", elapsed / 3600),
        86400..=172799 => "1 day ago".to_owned(),
        _ => format!("{} days ago", elapsed / 86400),
    };
    let dimensions = if item.image_header.starts_with(b"\x89PNG\r\n\x1a\n")
        && let Some(header) = item.image_header.get(16..24)
    {
        let width = u32::from_be_bytes(header[..4].try_into().unwrap());
        let height = u32::from_be_bytes(header[4..].try_into().unwrap());
        format!("{width} × {height}")
    } else {
        String::new()
    };
    let metadata = if item.kind == Kind::File {
        let size = item.file_size as f64;
        let size = if size >= 1024. * 1024. {
            format!("{:.1} MB", size / (1024. * 1024.))
        } else {
            format!("{:.1} KB", size / 1024.)
        };
        let kind = files::type_label(&item.text);
        if item.file_ready {
            format!("{kind} · {size}")
        } else {
            format!("{kind} · {size} · receiving…")
        }
    } else if item.kind == Kind::Image {
        if item.image_size >= 1024 * 1024 {
            format!("{:.1} MB", item.image_size as f64 / (1024. * 1024.))
        } else if item.image_size >= 1024 {
            format!("{:.1} KB", item.image_size as f64 / 1024.)
        } else {
            format!("{} B", item.image_size)
        }
    } else if item.private {
        "Private · hidden".to_owned()
    } else if item.character_count == 1 {
        "1 character".to_owned()
    } else {
        format!("{} characters", item.character_count)
    };
    HistoryRow {
        id: item.id,
        kind: if item.private { "text".into() } else { item.kind.key().into() },
        title: title.into(),
        detail: item.text.into(),
        pinned: item.pinned,
        age: age.into(),
        dimensions: dimensions.into(),
        metadata: metadata.into(),
        fingerprint: item.fingerprint.into(),
        preview: Default::default(),
        link_title: Default::default(),
        link_description: Default::default(),
    }
}

thread_local! {
    static PEERS_TIMER: slint::Timer = slint::Timer::default();
    static PEERS_START: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    /// Removes private text when its time is up; runs only while some is waiting to expire.
    static PRIVATE_TIMER: slint::Timer = slint::Timer::default();
    static PRIVATE_START: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

fn watch_private() {
    if let Some(start) = PRIVATE_START.with(|slot| slot.borrow().clone()) {
        start();
    }
}

/// Starts the online-status refresh if the Devices page may be showing.
fn watch_peers() {
    if let Some(start) = PEERS_START.with(|slot| slot.borrow().clone()) {
        start();
    }
}

impl<P: Platform> App<P> {
    /// Whether any FeatherClip window is on screen.
    pub fn any_window_visible(&self) -> bool {
        self.main.upgrade().is_some_and(|ui| ui.window().is_visible())
            || self.history.borrow().as_ref().is_some_and(|ui| ui.window().is_visible())
            || self.detail.borrow().as_ref().is_some_and(|ui| ui.window().is_visible())
    }

    /// Whether a file chooser is open.
    pub fn choosing_path(&self) -> bool {
        self.choosing_path.get()
    }
}

fn theme_is_dark(mode: i64, system_dark: bool) -> bool {
    match mode {
        0 => false,
        2 => true,
        _ => system_dark,
    }
}

/// Runs the desktop app until Quit. `start` creates the platform once the main window exists
/// (the platform must already have chosen the Slint backend).
pub fn run<P: Platform>(
    store: Store,
    mode: LaunchMode,
    storage_error: Option<String>,
    start: impl FnOnce(Events<P::Shortcut>, &Store) -> P,
) -> history::Result<()> {
    let main = FeatherClip::new()?;
    purge_expired_viewer_copies::<P>();
    // Also expire young copies left by a previous process that exited during the grace period.
    slint::Timer::single_shot(OPEN_IMAGE_LIFETIME, purge_expired_viewer_copies::<P>);

    let (clipboard_events, messages) = mpsc::sync_channel(4);
    let picker_events = clipboard_events.clone();
    let (shortcut_events, shortcut_messages) = mpsc::channel();
    let platform = start(
        Events { clipboard: clipboard_events, messages: shortcut_events, view: main.as_weak() },
        &store,
    );
    let device = store
        .value("device-name")
        .filter(|value| devices::valid_name(value))
        .or_else(|| P::device_name().filter(|value| devices::valid_name(value)))
        .unwrap_or_else(|| P::DEVICE_FALLBACK.into());
    let (device_sender, device_messages) = mpsc::sync_channel(8);
    let weak = main.as_weak();
    let configured_port = devices::configured_port(&store);
    let devices = match Devices::start(
        &history::data_path()?.with_file_name("peers.json"),
        &device,
        configured_port,
        devices::Options::from_store(&store),
        move |event| {
            if device_sender.send(event).is_ok() {
                let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_drain_devices());
            }
        },
    ) {
        Ok(devices) => Some(devices),
        Err(error) => {
            main.set_device_notice(format!("Device sync is unavailable: {error}").into());
            None
        }
    };
    main.set_devices_available(devices.is_some());
    let system_dark = platform.system_dark();
    let dark = theme_is_dark(screens::theme_mode(&store), system_dark);
    if let Some(directory) = history::data_path()?.parent() {
        main.set_storage_path(directory.display().to_string().into());
    }
    let app = Rc::new(App {
        main: main.as_weak(),
        tray: RefCell::new(None),
        store: RefCell::new(store),
        picker_events,
        choosing_path: Cell::new(false),
        pairing_open: Cell::new(false),
        last_sound: Cell::new(None),
        pending_shortcut: RefCell::new(None),
        sync_port: devices.as_ref().map(|_| configured_port),
        devices,
        history: RefCell::new(None),
        detail: RefCell::new(None),
        query: RefCell::new(String::new()),
        filter: Cell::new(0),
        history_limit: Cell::new(HISTORY_PAGE_SIZE),
        marked_clips: RefCell::new(HashSet::new()),
        explicit_selection: Cell::new(false),
        selection_anchor: Cell::new(None),
        previews: OnceCell::new(),
        automatic_ocr_job: Cell::new(None),
        pending_manual_ocr: Cell::new(None),
        manual_ocr_image: Cell::new(None),
        dark: Cell::new(dark),
        system_dark: Cell::new(system_dark),
        paste_access: Cell::new(platform.paste_access()),
        platform,
    });
    main.set_device_name(device.into());
    main.on_rename_device(app.handler(|app, name: SharedString| app.rename_device(&name)));
    main.set_platform_name(app.platform.platform_label().into());
    main.on_go(app.handler(|app, screen| app.navigate(screen)));
    main.on_back(app.action(|app| {
        if let Some(ui) = app.main.upgrade()
            && let Some(screen) = screens::parent(ui.get_screen())
        {
            app.navigate(screen);
        }
    }));
    main.on_quit(|| {
        let _ = slint::quit_event_loop();
    });
    main.on_history(app.action(|app| {
        if app
            .main
            .upgrade()
            .is_none_or(|ui| !ui.get_shortcut_dialog())
        {
            app.toggle_history();
        }
    }));
    main.on_show_history(app.action(|app| app.show_history()));
    main.on_command(app.handler(|app, key: SharedString| app.command(key.as_str())));
    main.on_operate_path(
        app.handler(|app, filename: SharedString| app.operate_path(filename.as_str())),
    );
    main.set_releases(screens::releases());
    main.on_automatic_ocr_changed(app.handler(|app, enabled| app.set_automatic_ocr(enabled)));
    let indexed = app.handler(
        |app, (text, error, retry): (SharedString, SharedString, bool)| {
            app.finish_automatic_ocr(&text, &error, retry);
        },
    );
    main.on_ocr_index_completed(move |text, error, retry| indexed((text, error, retry)));
    main.on_ocr_select(app.handler(|app, code: SharedString| {
        if let Some(ui) = app.main.upgrade()
            && let Some(language) = ocr::language(&code)
            && let Err(error) = app.enable_ocr_language(&ui, language)
        {
            app.ocr_status(&error.to_string());
        }
    }));
    let reorder = app.handler(|app, (index, direction)| {
        if let Err(error) = app.change_ocr_order(index, direction) {
            app.ocr_status(&error.to_string());
        }
    });
    main.on_ocr_reorder(move |index, direction| reorder((index, direction)));
    main.on_ocr_download(app.handler(|app, code: SharedString| {
        if let Some(language) = ocr::language(&code) {
            app.download_ocr(language);
        }
    }));
    let completed = app.handler(|app, (text, error): (SharedString, SharedString)| {
        app.finish_ocr(text, &error);
        app.advance_ocr();
    });
    main.on_ocr_completed(move |text, error| completed((text, error)));
    let downloaded = app.handler(|app, (code, error): (SharedString, SharedString)| {
        let Some(ui) = app.main.upgrade() else { return };
        ui.set_ocr_busy(false);
        if !error.is_empty() {
            app.ocr_status(&error);
        } else if let Some(language) = ocr::language(&code) {
            match app.enable_ocr_language(&ui, language) {
                Ok(()) => app.ocr_status(&format!("{} downloaded and enabled.", language.name)),
                Err(error) => app.ocr_status(&error.to_string()),
            }
        }
        app.advance_ocr();
    });
    main.on_ocr_download_completed(move |code, error| downloaded((code, error)));
    main.on_setting(app.handler(|app, row| app.on_setting(row)));
    let capture = app.handler(|app, (text, modifiers): (SharedString, [bool; 4])| {
        if let Some(binding) = P::Shortcut::capture(&text, modifiers)
            && let Some(ui) = app.main.upgrade()
        {
            ui.set_shortcut_candidate(binding.label().into());
            ui.set_shortcut_error("".into());
            *app.pending_shortcut.borrow_mut() = Some(binding);
        }
    });
    main.on_shortcut_key(move |text, meta, control, alt, shift| {
        capture((text, [meta, control, alt, shift]))
    });
    main.on_save_shortcut(app.action(|app| app.save_shortcut()));
    let adjust = app.handler(|app, (row, value)| app.adjust_setting(row, value));
    main.on_adjust(move |row, value| adjust((row, value)));
    main.on_refresh_stats(app.action(|app| app.update_statistics()));
    main.on_code_typed(app.handler(|app, text: SharedString| {
        if let Some(ui) = app.main.upgrade() {
            let code = devices::typed_code(&text);
            ui.set_join_code_chars(screens::model(code.chars().map(|c| c.to_string().into()).collect()));
            if code != text.as_str() {
                ui.set_join_code(code.into());
            }
        }
    }));
    main.on_join_device(app.handler(|app, code: SharedString| app.join_device(&code)));
    main.on_forget_device(app.handler(|app, id: SharedString| {
        app.device_request(DeviceRequest::Forget(id.into()));
    }));
    main.on_drain_devices(app.action(move |app| {
        for event in device_messages.try_iter() {
            app.device_event(event);
        }
        app.advance_ocr();
    }));
    main.on_drain_clipboard(app.action(move |app| {
        for message in shortcut_messages.try_iter().chain(messages.try_iter()) {
            app.clipboard_event(message);
        }
        app.advance_ocr();
    }));
    main.on_show_main(app.action(|app| app.show_main()));
    let can_reopen = app.platform.serve_commands(&main, Box::new(app.action(|app| app.update_tray())));
    main.window().on_close_requested(move || {
        if !can_reopen {
            let _ = slint::quit_event_loop();
        }
        slint::CloseRequestResponse::HideWindow
    });

    app.update_tray();

    app.set_dark(dark);
    app.apply_font();
    app.apply_device_options();
    app.navigate(Screen::Devices);
    main.on_system_theme_changed(app.handler(|app, dark| app.system_theme_changed(dark)));
    app.platform.watch_theme(&main);
    let cleanup = slint::Timer::default();
    cleanup.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(60),
        app.action(|app| {
            app.cleanup_storage();
            app.advance_ocr();
        }),
    );
    app.cleanup_storage();
    // Private text leaves at its time: one timer for the next expiry, at most a minute
    // ahead, because Slint's clock pauses while the computer sleeps (a long timer would
    // fire late after waking). Rearmed on every history change and after each run.
    let start_private = app.action(|app| {
        let Some(seconds) = app.store.borrow().next_expiry() else {
            PRIVATE_TIMER.with(|timer| timer.stop());
            return;
        };
        let delay = std::time::Duration::from_secs(seconds.clamp(1, 60) as u64);
        PRIVATE_TIMER.with(|timer| {
            timer.start(
                slint::TimerMode::SingleShot,
                delay,
                app.action(|app| {
                    app.remove_expired_private();
                    watch_private();
                }),
            );
        });
    });
    PRIVATE_START.with(|slot| *slot.borrow_mut() = Some(Rc::new(start_private)));
    app.remove_expired_private();
    if app.store.borrow().next_expiry().is_some() {
        watch_private();
    }
    P::started(&app);
    // Online status: refreshed every few seconds while Devices is visible, with a probe on
    // arrival and every minute after. The timer stops itself when Devices is not showing.
    let start_peers = app.action(|app| {
        PEERS_TIMER.with(|timer| {
            if timer.running() {
                return;
            }
            let ticks = Cell::new(None::<u32>);
            timer.start(
                slint::TimerMode::Repeated,
                std::time::Duration::from_secs(3),
                app.action(move |app| {
                    let showing = app
                        .main
                        .upgrade()
                        .is_some_and(|ui| ui.window().is_visible() && ui.get_screen() == Screen::Devices);
                    if !showing {
                        PEERS_TIMER.with(|timer| timer.stop());
                        return;
                    }
                    let tick = ticks.get().map_or(0, |tick| tick + 1);
                    ticks.set(Some(tick));
                    app.refresh_peers(tick.is_multiple_of(20));
                }),
            );
        });
    });
    PEERS_START.with(|slot| *slot.borrow_mut() = Some(Rc::new(start_peers)));
    watch_peers();
    slint::Timer::single_shot(
        std::time::Duration::ZERO,
        app.action(|app| app.advance_ocr()),
    );
    if let Some(error) = storage_error {
        app.set_status(format!("Could not switch storage directory: {error}"));
    }
    match mode {
        LaunchMode::History => slint::Timer::single_shot(
            std::time::Duration::ZERO,
            app.action(|app| app.toggle_history()),
        ),
        LaunchMode::Background if can_reopen => {}
        LaunchMode::Background | LaunchMode::Main => app.show_main(),
    }
    slint::run_event_loop_until_quit()?;
    Ok(())
}

const OPEN_IMAGE_LIFETIME: std::time::Duration = std::time::Duration::from_secs(600);

fn purge_expired_viewer_copies<P: Platform>() {
    let Some(entries) = P::viewer_directory().and_then(|dir| dir.read_dir().ok()) else { return };
    for entry in entries.flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).ok()
            .and_then(|t| t.elapsed().ok()).is_some_and(|age| age >= OPEN_IMAGE_LIFETIME);
        if old {
            if entry.file_type().is_ok_and(|t| t.is_dir()) && entry.file_name().as_encoded_bytes().starts_with(b"view-") {
                let _ = std::fs::remove_dir_all(entry.path());
            } else {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn is_image_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(extension.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp")
        })
}
