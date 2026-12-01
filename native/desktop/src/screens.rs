use crate::{RowAction, Screen, SettingGroup, SettingRow, history::Store};
use slint::{Color, ModelRc, VecModel};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

/// The library list after the last online check, and whether one is running.
pub static CHECKED_LIBRARIES: Mutex<Option<String>> = Mutex::new(None);
pub static CHECKING_LIBRARIES: AtomicBool = AtomicBool::new(false);

pub const BLUE: u32 = 0x1a73e8;
const PURPLE: u32 = 0x8430ce;
const GREEN: u32 = 0x1e8e3e;
const AMBER: u32 = 0xe37400;
const ROSE: u32 = 0xd93025;

pub fn title(screen: Screen) -> &'static str {
    match screen {
        Screen::Devices => "Devices",
        Screen::Device => "Device details",
        Screen::AddDevice => "Add device manually",
        Screen::Pairing => "Pairing",
        Screen::Settings => "Settings",
        Screen::Appearance => "Appearance",
        Screen::SyncPort => "Sync port",
        Screen::Sounds => "Notification sound",
        Screen::Storage => "Storage",
        Screen::Files => "Files",
        Screen::Ocr => "OCR",
        Screen::StorageDirectory => "Storage directory",
        Screen::Shortcuts => "Shortcuts",
        Screen::About => "About",
        Screen::Security => "Security",
        Screen::Libraries => "Libraries",
        Screen::Changelog => "Change log",
    }
}

pub fn parent(screen: Screen) -> Option<Screen> {
    match screen {
        Screen::Device | Screen::AddDevice => Some(Screen::Devices),
        Screen::Appearance
        | Screen::Storage
        | Screen::Files
        | Screen::Shortcuts
        | Screen::SyncPort
        | Screen::Sounds => Some(Screen::Settings),
        Screen::StorageDirectory => Some(Screen::Storage),
        Screen::Security | Screen::Libraries => Some(Screen::About),
        _ => None,
    }
}

/// What the settings pages show about the platform.
/// Settings key of the automatic-paste switch.
pub const PASTE_ACCESS_KEY: &str = "paste-access";

pub struct PlatformRows {
    /// Settings › Device › Platform.
    pub system: String,
    pub launch_at_login: bool,
    /// The history shortcut as shown in Settings.
    pub shortcut: String,
    /// `None` hides the automatic-paste switch.
    pub paste_access: Option<bool>,
    /// Label and description of the automatic-paste switch.
    pub paste_label: (&'static str, &'static str),
    /// Platform rows on the Shortcuts page, above the key shortcut.
    pub shortcut_rows: Vec<SettingRow>,
    /// About › Libraries group of this app in `libraries.json`.
    pub library_group: &'static str,
}

pub fn groups(screen: Screen, store: &Store, platform: &PlatformRows) -> ModelRc<SettingGroup> {
    let groups = match screen {
        Screen::Device => vec![group(
            "This device",
            [
                info("Platform", &platform.system, "info", BLUE),
                info(
                    "IP addresses",
                    &crate::devices::local_ipv4_addresses(),
                    "devices",
                    BLUE,
                ),
                info(
                    "Connection port",
                    &crate::devices::configured_port(store).to_string(),
                    "info",
                    BLUE,
                ),
            ],
        )],
        Screen::Settings => {
            let mut general = vec![
                open("Appearance", "Theme and search window", "palette", PURPLE, Screen::Appearance),
                SettingRow {
                    trailing: platform.shortcut.as_str().into(),
                    ..open("Shortcuts", "Show or hide the search window", "keyboard", BLUE, Screen::Shortcuts)
                },
                SettingRow {
                    action: RowAction::Toggle,
                    key: "autostart".into(),
                    checked: platform.launch_at_login,
                    ..info("Launch at startup", "Start in the background at login", "rocket", ROSE)
                },
            ];
            if let Some(checked) = platform.paste_access {
                general.push(SettingRow {
                    action: RowAction::Toggle,
                    key: PASTE_ACCESS_KEY.into(),
                    checked,
                    ..info(platform.paste_label.0, platform.paste_label.1, "keyboard", BLUE)
                });
            }
            vec![
                group("General", general),
                group(
                    "Clipboard",
                    [
                        open("Storage", "Statistics, size limits, automatic cleanup", "storage", AMBER, Screen::Storage),
                        open("Files", "Save folder, size limit, synced files", "folder", BLUE, Screen::Files),
                    ],
                ),
                group(
                    "Passwords and other private text",
                    [
                        SettingRow {
                            description: "Text that password managers and apps mark as private. Off: it stays on this device".into(),
                            ..toggle(store, "Sync private text", featherclip_core::history::PRIVATE_SYNC, "shield", GREEN, false)
                        },
                        SettingRow {
                            description: "Then it is removed from the history and the clipboard".into(),
                            ..choice(
                                "Keep private text for",
                                featherclip_core::history::PRIVATE_KEEP,
                                "shield",
                                PURPLE,
                                private_keep_index(store),
                                &["1 min", "5 min", "1 hour", "1 day", "Always"],
                            )
                        },
                    ],
                ),
                group(
                    "Sync",
                    [
                        SettingRow {
                            description: "Not while Do Not Disturb is on".into(),
                            ..toggle(store, "Sound when a clip arrives", "sync-sound", "notifications", GREEN, true)
                        },
                        SettingRow {
                            trailing: sound_name(store).into(),
                            ..open("Notification sound", "Pick a sound and hear it", "notifications", GREEN, Screen::Sounds)
                        },
                        SettingRow {
                            description: "Through public relays when devices are on different networks; clips stay end-to-end encrypted".into(),
                            ..toggle(store, "Sync over the internet", featherclip_core::devices::INTERNET_PREFERENCE, "link", BLUE, true)
                        },
                        SettingRow {
                            trailing: crate::devices::configured_port(store).to_string().into(),
                            ..open("Port", "Used for encrypted sync", "devices", PURPLE, Screen::SyncPort)
                        },
                    ],
                ),
            ]
        }
        Screen::Appearance => vec![
            group(
                "",
                [
                    choice(
                        "Theme",
                        "theme-mode",
                        "palette",
                        PURPLE,
                        theme_mode(store),
                        &["Light", "System", "Dark"],
                    ),
                ],
            ),
            group(
                "Search window",
                [
                    SettingRow {
                        action: RowAction::Slider,
                        ..number(
                            store,
                            "Window height",
                            "dock-height",
                            "search",
                            BLUE,
                            354,
                            290,
                            460,
                            1,
                            " px",
                        )
                    },
                    SettingRow {
                        action: RowAction::Slider,
                        ..number(
                            store,
                            "Scroll sensitivity",
                            "scroll-sensitivity",
                            "up",
                            BLUE,
                            crate::SCROLL_SENSITIVITY_DEFAULT,
                            crate::SCROLL_SENSITIVITY_MIN,
                            crate::SCROLL_SENSITIVITY_MAX,
                            5,
                            "%",
                        )
                    },
                    SettingRow {
                        description: "A row of the characters you picked last, first in Emoji and Symbols".into(),
                        ..toggle(store, "Show most recent emoji and symbols", crate::characters::RECENTS_PREFERENCE, "emoji", BLUE, true)
                    },
                ],
            ),
        ],
        Screen::Files => {
            let (count, bytes) = store.file_totals().unwrap_or_default();
            vec![
                group(
                    "Save folder",
                    [command(
                        "Folder",
                        &crate::files::folder(store).display().to_string(),
                        "folder",
                        BLUE,
                        "choose-files-folder",
                    )],
                ),
                group(
                    "Limits",
                    [
                        number(
                            store,
                            "Largest file",
                            "file-limit-mb",
                            "storage",
                            AMBER,
                            512,
                            1,
                            512,
                            16,
                            " MB",
                        ),
                        info(
                            "Adding files",
                            "Files join sync only through the + button in the search window, never by copy or cut. Deleting a file clip deletes the saved file on every device.",
                            "info",
                            BLUE,
                        ),
                    ],
                ),
                group(
                    "Synced files",
                    [
                        SettingRow {
                            trailing: format!(
                                "{count} {} · {:.1} MB",
                                if count == 1 { "file" } else { "files" },
                                bytes as f64 / 1_048_576.0
                            )
                            .into(),
                            ..info("On this device", "", "storage", PURPLE)
                        },
                        command(
                            "Remove synced files",
                            "Free space here; other devices keep theirs",
                            "delete",
                            ROSE,
                            "remove-local-files",
                        ),
                    ],
                ),
            ]
        }
        Screen::Storage => {
            let location = crate::history::data_path()
                .ok()
                .and_then(|path| path.parent().map(|parent| parent.display().to_string()))
                .unwrap_or_default();
            let retention = store.number("keep-images-days", 7, 1, 365);
            vec![
                group(
                    "Storage directory",
                    [open(
                        "Change directory",
                        &location,
                        "storage",
                        AMBER,
                        Screen::StorageDirectory,
                    )],
                ),
                group(
                    "Size limits",
                    [
                        number(
                            store,
                            "Text clip limit",
                            "text-clip-limit",
                            "text",
                            BLUE,
                            8,
                            1,
                            8,
                            1,
                            " MiB",
                        ),
                        number(
                            store,
                            "Image clip limit",
                            "image-clip-limit",
                            "image",
                            GREEN,
                            48,
                            1,
                            48,
                            1,
                            " MiB",
                        ),
                    ],
                ),
                group(
                    "Automatic cleanup",
                    [
                        SettingRow {
                            description: "Also applies to Clear unpinned. Saved files stay on the other devices".into(),
                            ..toggle(store, "Remove cleaned-up clips on other devices", featherclip_core::storage::CLEANUP_EVERYWHERE, "devices", PURPLE, false)
                        },
                        toggle(
                            store,
                            "Clean up by age",
                            "cleanup-age",
                            "storage",
                            AMBER,
                            false,
                        ),
                        choice(
                            "Keep images for",
                            "image-retention",
                            "image",
                            GREEN,
                            match retention {
                                1 => 0,
                                7 => 1,
                                _ => 2,
                            },
                            &["1 day", "1 week", "1 month"],
                        ),
                        toggle(
                            store,
                            "Clean up by storage size",
                            "cleanup-size",
                            "delete",
                            ROSE,
                            false,
                        ),
                        number(
                            store,
                            "Storage limit",
                            "storage-limit",
                            "storage",
                            BLUE,
                            2048,
                            64,
                            8192,
                            64,
                            " MiB",
                        ),
                        number(
                            store,
                            "Amount to free each time",
                            "storage-free",
                            "storage",
                            AMBER,
                            20,
                            5,
                            90,
                            5,
                            " %",
                        ),
                    ],
                ),
            ]
        }
        Screen::Shortcuts => vec![group(
            "Window",
            platform.shortcut_rows.iter().cloned().chain([command(
                "Show or hide search window",
                &platform.shortcut,
                "",
                BLUE,
                "edit-shortcut",
            )]).collect::<Vec<_>>(),
        )],
        Screen::About => vec![
            group("", [info("What is FeatherClip?", featherclip_core::about::DESCRIPTION, "feather", BLUE)]),
            group(
                "",
                [
                    info(
                        "FeatherClip",
                        concat!("Version ", env!("CARGO_PKG_VERSION")),
                        "info",
                        BLUE,
                    ),
                    info("License", "GNU AGPL v3", "info", BLUE),
                    info("Updates", "Install and update FeatherClip from your app store or package manager", "update", BLUE),
                ],
            ),
            group(
                "",
                [
                    open("Security", "How your clips are protected", "shield", GREEN, Screen::Security),
                    open("Libraries", "Open-source components and their versions", "extension", PURPLE, Screen::Libraries),
                ],
            ),
        ],
        Screen::Security => featherclip_core::about::SECURITY
            .iter()
            .map(|(title, rows)| {
                group(
                    title,
                    rows.iter().map(|(label, text)| info(label, text, "shield", GREEN)).collect::<Vec<_>>(),
                )
            })
            .collect(),
        Screen::Libraries => std::iter::once((
            String::new(),
            vec![featherclip_core::about::Library {
                name: String::new(),
                detail: String::new(),
                status: String::new(),
            }],
        ))
        .chain(featherclip_core::about::libraries(
            CHECKED_LIBRARIES.lock().unwrap().as_deref().unwrap_or(include_str!("../../libraries.json")),
            platform.library_group,
        ))
        .enumerate()
        .map(|(index, group)| (index == 0, group))
            .map(|(first, (title, libraries))| {
                if first {
                    let checking = CHECKING_LIBRARIES.load(std::sync::atomic::Ordering::Relaxed);
                    return group(
                        "",
                        [command(
                            if checking { "Checking…" } else { "Check for updates" },
                            "Compare with the newest releases on crates.io and Maven",
                            "update",
                            PURPLE,
                            "check-libraries",
                        )],
                    );
                }
                group(
                    &title,
                    libraries
                        .into_iter()
                        .map(|library| SettingRow {
                            trailing: library.status.into(),
                            ..info(&library.name, &library.detail, "extension", PURPLE)
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect(),
        Screen::Sounds => {
            let current = selected_sound(store);
            vec![group(
                "Tap a sound to hear it",
                featherclip_core::sound::SOUNDS.iter().map(|(id, name, description)| SettingRow {
                    action: RowAction::Radio,
                    key: format!("{SOUND_KEY_PREFIX}{id}").into(),
                    checked: *id == current,
                    ..info(name, description, "", BLUE)
                }).collect::<Vec<_>>(),
            )]
        }
        _ => Vec::new(),
    };
    model(groups)
}

pub fn releases() -> ModelRc<crate::ChangelogRelease> {
    let releases = include_str!("../../linux/CHANGELOG.md")
        .split("\n## ")
        .skip(1)
        .filter_map(|release| {
            let (version, changes) = release.split_once('\n')?;
            Some(crate::ChangelogRelease {
                version: version.trim().into(),
                changes: model(
                    changes
                        .lines()
                        .filter_map(|line| line.strip_prefix("- "))
                        .map(Into::into)
                        .collect(),
                ),
            })
        })
        .collect();
    model(releases)
}

pub fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(items)).into()
}

fn group(title: &str, rows: impl Into<Vec<SettingRow>>) -> SettingGroup {
    SettingGroup {
        title: title.into(),
        rows: model(rows.into()),
    }
}

fn info(label: &str, description: &str, icon: &str, tint: u32) -> SettingRow {
    SettingRow {
        label: label.into(),
        description: description.into(),
        icon: icon.into(),
        tint: Color::from_rgb_u8((tint >> 16) as u8, (tint >> 8) as u8, tint as u8),
        ..Default::default()
    }
}

fn open(label: &str, description: &str, icon: &str, tint: u32, target: Screen) -> SettingRow {
    SettingRow {
        action: RowAction::Open,
        target,
        ..info(label, description, icon, tint)
    }
}

fn command(label: &str, description: &str, icon: &str, tint: u32, key: &str) -> SettingRow {
    SettingRow {
        action: RowAction::Command,
        key: key.into(),
        ..info(label, description, icon, tint)
    }
}

pub fn toggle(
    store: &Store,
    label: &str,
    key: &str,
    icon: &str,
    tint: u32,
    default: bool,
) -> SettingRow {
    SettingRow {
        action: RowAction::Toggle,
        key: key.into(),
        checked: store.preference(key, default),
        ..info(label, "", icon, tint)
    }
}

pub fn theme_mode(store: &Store) -> i64 {
    if store.preference("dark", false) {
        store.number("theme-mode", 2, 0, 2)
    } else {
        store.number("theme-mode", 1, 0, 2)
    }
}

/// Settings › Notification sound: rows are keyed with this prefix and the sound's id.
pub const SOUND_KEY_PREFIX: &str = "sound:";

/// The sound picked in Settings, or the default.
pub fn selected_sound(store: &Store) -> &'static str {
    featherclip_core::sound::normalize(&store.value(featherclip_core::sound::PREFERENCE).unwrap_or_default())
}

fn sound_name(store: &Store) -> &'static str {
    let current = selected_sound(store);
    featherclip_core::sound::SOUNDS.iter().find(|sound| sound.0 == current).map_or("", |sound| sound.1)
}

pub const FONT_FAMILY: &str = "Liberation Sans";

/// Settings › Keep private text for: the selected choice.
fn private_keep_index(store: &Store) -> i64 {
    use featherclip_core::history::{PRIVATE_KEEP, PRIVATE_KEEP_CHOICES, PRIVATE_KEEP_DEFAULT};
    let seconds = store.value(PRIVATE_KEEP).and_then(|value| value.parse().ok()).unwrap_or(PRIVATE_KEEP_DEFAULT);
    PRIVATE_KEEP_CHOICES.iter().position(|choice| *choice == seconds).unwrap_or(0) as i64
}

fn choice(
    label: &str,
    key: &str,
    icon: &str,
    tint: u32,
    selected: i64,
    labels: &[&str],
) -> SettingRow {
    SettingRow {
        action: RowAction::Choice,
        key: key.into(),
        number: selected as i32,
        minimum: 0,
        maximum: labels.len() as i32 - 1,
        choices: ModelRc::new(VecModel::from(
            labels
                .iter()
                .map(|value| (*value).into())
                .collect::<Vec<_>>(),
        )),
        ..info(label, "", icon, tint)
    }
}

#[allow(clippy::too_many_arguments)] // One settings row: every argument is a visible part of it.
pub fn number(
    store: &Store,
    label: &str,
    key: &str,
    icon: &str,
    tint: u32,
    default: i32,
    min: i32,
    max: i32,
    step: i32,
    unit: &str,
) -> SettingRow {
    SettingRow {
        action: RowAction::Number,
        key: key.into(),
        unit: unit.into(),
        minimum: min,
        maximum: max,
        step,
        number: store.number(key, default.into(), min.into(), max.into()) as i32,
        ..info(label, "", icon, tint)
    }
}

pub fn statistics(store: &Store, pinned: bool) -> crate::history::Result<ModelRc<crate::StatsRow>> {
    let mut rows = crate::storage::statistics(store, pinned)?;
    rows.sort_by_key(|row| match row.0 {
        None => 0,
        Some(crate::Kind::Text) => 1,
        Some(crate::Kind::Link) => 2,
        Some(crate::Kind::Html) => 3,
        Some(crate::Kind::Image) => 4,
        Some(crate::Kind::File) => 5,
    });
    Ok(ModelRc::new(VecModel::from(
        rows.into_iter()
            .map(|(kind, count, size)| {
                let (label, icon, tint) = match kind {
                    None => ("Clipboard", "clipboard", BLUE),
                    Some(crate::Kind::Text) => ("Text", "text", BLUE),
                    Some(crate::Kind::Link) => ("Link", "link", GREEN),
                    Some(crate::Kind::Html) => ("HTML", "html", AMBER),
                    Some(crate::Kind::Image) => ("Image", "image", ROSE),
                    Some(crate::Kind::File) => ("File", "file", PURPLE),
                };
                crate::StatsRow {
                    label: label.into(),
                    icon: icon.into(),
                    tint: info("", "", "", tint).tint,
                    count: count.to_string().into(),
                    size: crate::storage::format_size(size).into(),
                }
            })
            .collect::<Vec<_>>(),
    )))
}

