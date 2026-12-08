//! FeatherClip engine for Android: one per process, shared by the app UI and the
//! background service. Kotlin talks to it with JSON requests (`call`), binary
//! requests (`bytes` / `put`) and a blocking event queue (`next_event`).

use featherclip_core::{
    devices::{self, Devices, Event, Options, Peer, Request},
    files,
    history::{self, Clip, Kind, Result, Store},
    link_preview, ocr_languages as ocr, storage,
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};

struct Engine {
    data: PathBuf,
    store: Store,
    devices: Option<Devices>,
    name: String,
    previews: VecDeque<CachedPreview>,
}

struct CachedPreview {
    uid: String,
    title: String,
    description: String,
    image: Option<Vec<u8>>,
}

impl CachedPreview {
    fn bytes(&self) -> usize {
        self.uid.len() + self.title.len() + self.description.len() + self.image.as_ref().map_or(0, Vec::len)
    }
}

struct Events {
    sender: Mutex<Sender<String>>,
    receiver: Mutex<Receiver<String>>,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
static CLIPBOARD_IMAGE: Mutex<Option<Vec<u8>>> = Mutex::new(None);
/// The library list after the last online check (the user tapped Check for updates).
static LIBRARIES_CHECKED: Mutex<Option<String>> = Mutex::new(None);

fn events() -> &'static Events {
    static EVENTS: OnceLock<Events> = OnceLock::new();
    EVENTS.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        Events {
            sender: Mutex::new(sender),
            receiver: Mutex::new(receiver),
        }
    })
}

fn emit(event: Value) {
    let _ = events().sender.lock().unwrap().send(event.to_string());
}

pub fn next_event(timeout: Duration) -> String {
    events()
        .receiver
        .lock()
        .unwrap()
        .recv_timeout(timeout)
        .unwrap_or_default()
}

fn peer_json(peer: &Peer, devices: Option<&Devices>) -> Value {
    json!({
        "id": peer.id(),
        "name": peer.name(),
        "platform": peer.platform(),
        "endpoint": peer.endpoint(),
        "lastSeen": devices.and_then(|devices| devices.last_seen(&peer.id())),
        "online": devices.is_some_and(|devices| devices.online(&peer.id())),
        "internet": devices.is_some_and(|devices| devices.via_internet(&peer.id())),
    })
}

fn forward(event: Event) {
    let value = match event {
        Event::Changed => json!({"type": "changed"}),
        Event::Clipboard(clip) => {
            let kind = clip.kind.key();
            if let Some(image) = clip.image {
                *CLIPBOARD_IMAGE.lock().unwrap() = Some(image);
            }
            json!({"type": "clipboard", "kind": kind, "text": clip.body, "private": clip.private})
        }
        Event::Transfer {
            uid,
            received,
            total,
        } => json!({"type": "transfer", "uid": uid, "received": received, "total": total}),
        Event::Paired(peers) => json!({
            "type": "paired",
            "peers": peers.iter().map(|peer| peer_json(peer, None)).collect::<Vec<_>>(),
        }),
        Event::PairingCode { code, link } => json!({
            "type": "pairingCode",
            "code": code,
            "display": devices::display_code(&code),
            "link": link,
            "seconds": devices::CODE_LIFETIME.as_secs(),
        }),
        Event::PairingClosed => json!({"type": "pairingClosed"}),
        Event::AskAllow(name) => json!({"type": "askAllow", "name": name}),
        Event::PairedWith(name) => json!({"type": "pairedWith", "name": name}),
        Event::AwaitingApproval => json!({"type": "awaitingApproval"}),
        Event::PairResult(result) => match result {
            Ok(device) => json!({"type": "pairResult", "ok": true, "name": device.name}),
            Err(error) => json!({"type": "pairResult", "ok": false, "error": error}),
        },
        Event::Status(message) => json!({"type": "status", "message": message}),
    };
    emit(value);
}

fn start_devices(engine: &mut Engine) {
    engine.devices.take();
    let port = devices::configured_port(&engine.store);
    let started = Devices::start(
        &engine.data.join("devices.json"),
        &engine.name,
        port,
        Options::from_store(&engine.store),
        forward,
    );
    match started {
        Ok(devices) => engine.devices = Some(devices),
        Err(error) => emit(json!({"type": "status", "message": format!("Sync could not start: {error}")})),
    }
}

fn start(request: &Value) -> Result<Value> {
    let mut guard = ENGINE.lock().unwrap();
    if guard.is_none() {
        let data = PathBuf::from(text(request, "dataDir")?);
        std::fs::create_dir_all(&data)?;
        // SAFETY: set once at startup before any other thread reads the variable.
        unsafe { std::env::set_var("FEATHERCLIP_DATA_DIR", &data) };
        let store = Store::open(&data.join("history.sqlite3"))?;
        let name = store
            .value("device-name")
            .unwrap_or_else(|| request["name"].as_str().unwrap_or("Android").to_owned());
        let mut engine = Engine {
            data,
            store,
            devices: None,
            name,
            previews: VecDeque::new(),
        };
        let _ = storage::cleanup(&engine.store);
        start_devices(&mut engine);
        *guard = Some(engine);
    }
    Ok(json!({"started": true}))
}

fn text<'a>(request: &'a Value, key: &str) -> Result<&'a str> {
    request[key]
        .as_str()
        .ok_or_else(|| format!("Missing {key}").into())
}

fn number(request: &Value, key: &str) -> Result<i64> {
    request[key]
        .as_i64()
        .ok_or_else(|| format!("Missing {key}").into())
}

fn changed(engine: &Engine) {
    if let Some(devices) = &engine.devices {
        devices.changed();
    }
}

fn image_info(bytes: &[u8]) -> (String, u32, u32) {
    // The history query hands over only the first 24 bytes: enough for the PNG
    // signature and IHDR size, not for the decoder's checksum check.
    if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        return ("PNG".into(), width, height);
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format();
    let Ok(reader) = reader else {
        return (String::new(), 0, 0);
    };
    let format = reader
        .format()
        .and_then(|format| format.extensions_str().first().copied())
        .unwrap_or("")
        .to_uppercase();
    let (width, height) = reader.into_dimensions().unwrap_or((0, 0));
    (format, width, height)
}

/// Re-encodes clipboard and picked images as PNG (EXIF orientation is dropped
/// by the decoder; the picker hands over already-rotated bitmaps).
fn to_png(bytes: &[u8]) -> Result<Vec<u8>> {
    let decoded = history::decode_clip_image(bytes)?;
    let mut png = Vec::new();
    decoded.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)?;
    Ok(png)
}

fn history(engine: &Engine, request: &Value) -> Result<Value> {
    let query = request["query"].as_str().unwrap_or("");
    let filter = request["filter"].as_str().and_then(Kind::from_key);
    let limit = request["limit"].as_i64().unwrap_or(200).clamp(1, 2000);
    let rows = engine.store.search_with_limit(query, filter, limit)?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let (format, width, height) = if row.kind == Kind::Image {
            image_info(&row.image_header)
        } else {
            (String::new(), 0, 0)
        };
        items.push(json!({
            "id": row.id,
            "uid": row.uid,
            "private": row.private,
            "kind": if row.private { "text" } else { row.kind.key() },
            "text": row.text,
            "pinned": row.pinned,
            "savedAt": row.saved_at,
            "chars": row.character_count,
            "imageSize": row.image_size,
            "imageFormat": format,
            "width": width,
            "height": height,
            "fingerprint": row.fingerprint,
            "fileSize": row.file_size,
            "fileReady": row.file_ready,
            "fileType": if row.kind == Kind::File { files::type_label(&row.text) } else { "" },
        }));
    }
    Ok(Value::Array(items))
}

fn clip_json(clip: &Clip) -> Value {
    json!({
        "private": clip.private,
        "kind": clip.kind.key(),
        "body": clip.body,
        "searchText": clip.search_text,
        "pinned": clip.favorite,
        "file": clip.file.as_ref().map(|file| json!({
            "size": file.size,
            "path": file.path,
            "ready": file.ready,
            "type": files::type_label(&clip.body),
        })),
    })
}

fn preference_keys() -> &'static [(&'static str, &'static str)] {
    &[
        ("autostart", "1"),
        ("screenshots", "0"),
        ("sync-sound", "1"),
        (featherclip_core::sound::PREFERENCE, featherclip_core::sound::DEFAULT),
        (devices::INTERNET_PREFERENCE, "1"),
        ("clear-phone-clipboard", "1"),
        (storage::CLEANUP_EVERYWHERE, "0"),
        ("auto-ocr", "1"),
        ("cleanup-age", "0"),
        ("cleanup-size", "0"),
        ("keep-images-days", "7"),
        ("storage-limit", "2048"),
        ("storage-free", "20"),
        ("theme-mode", "1"),
        ("file-limit-mb", "512"),
        ("sync-port", "24940"),
        ("text-clip-limit", "8"),
        ("image-clip-limit", "48"),
        (featherclip_core::history::PRIVATE_SYNC, "0"),
        (featherclip_core::history::PRIVATE_KEEP, "60"),
        // Copy one-time codes from text messages (off until the person turns it on).
        ("otp-copy", "0"),
    ]
}

fn preferences(engine: &Engine) -> Value {
    let mut values = serde_json::Map::new();
    for &(key, default) in preference_keys() {
        values.insert(
            key.into(),
            json!(engine.store.value(key).unwrap_or_else(|| default.into())),
        );
    }
    values.insert("theme-mode".into(), json!(featherclip_core::preferences::theme_mode(&engine.store).to_string()));
    values.insert("files-folder".into(), json!(files::folder(&engine.store).to_string_lossy()));
    values.insert("device-name".into(), json!(engine.name));
    Value::Object(values)
}

fn set_preference(engine: &mut Engine, key: &str, value: &str) -> Result<()> {
    let numeric = |min: i64, max: i64| {
        value
            .parse::<i64>()
            .ok()
            .filter(|number| (min..=max).contains(number))
            .ok_or("Value out of range")
    };
    match key {
        "autostart" | "screenshots" | "sync-sound" | "cleanup-age" | "cleanup-size" | "clear-phone-clipboard"
        | "otp-copy" | featherclip_core::history::PRIVATE_SYNC
        | devices::INTERNET_PREFERENCE | storage::CLEANUP_EVERYWHERE => {
            if !matches!(value, "0" | "1") {
                return Err("Invalid switch value".into());
            }
            engine.store.set_value(key, value)?;
            if key == devices::INTERNET_PREFERENCE
                && let Some(devices) = &engine.devices
            {
                devices.set_options(devices::Options::from_store(&engine.store));
            }
        }
        "auto-ocr" => engine.store.set_auto_ocr(value == "1")?,
        "keep-images-days" => engine.store.set_value(key, &numeric(1, 365)?.to_string())?,
        featherclip_core::sound::PREFERENCE => {
            if featherclip_core::sound::normalize(value) != value {
                return Err("Unknown sound".into());
            }
            engine.store.set_value(key, value)?;
        }
        featherclip_core::history::PRIVATE_KEEP => {
            let seconds = numeric(0, 86_400)?;
            if !featherclip_core::history::PRIVATE_KEEP_CHOICES.contains(&seconds) {
                return Err("Value out of range".into());
            }
            engine.store.set_value(key, &seconds.to_string())?;
        }
        "storage-limit" => engine.store.set_value(key, &numeric(64, 8192)?.to_string())?,
        "storage-free" => engine.store.set_value(key, &numeric(5, 90)?.to_string())?,
        "theme-mode" => engine.store.set_value(key, &numeric(0, 2)?.to_string())?,
        "file-limit-mb" => engine.store.set_value(key, &numeric(1, 512)?.to_string())?,
        "text-clip-limit" => engine.store.set_value(key, &numeric(1, 8)?.to_string())?,
        "image-clip-limit" => engine.store.set_value(key, &numeric(1, 48)?.to_string())?,
        "sync-port" => {
            let port = numeric(1024, 65535)? as u16;
            if port != devices::configured_port(&engine.store) {
                engine.devices.take();
                devices::check_port(port)?;
                engine.store.set_value(key, &port.to_string())?;
                start_devices(engine);
            }
            return Ok(());
        }
        "files-folder" => files::set_folder(&engine.store, Path::new(value))?,
        "device-name" => {
            if !devices::valid_name(value) {
                return Err("Use 1 to 32 visible characters".into());
            }
            engine.store.set_value(key, value)?;
            engine.name = value.into();
            if let Some(devices) = &engine.devices {
                devices.rename(value)?;
            }
            return Ok(());
        }
        _ => return Err(format!("Unknown setting {key}").into()),
    }
    if matches!(key, "cleanup-age" | "cleanup-size" | "keep-images-days" | "storage-limit" | "storage-free")
        && storage::cleanup(&engine.store)? > 0
    {
        changed(engine);
    }
    Ok(())
}

fn statistics(engine: &Engine) -> Result<Value> {
    let rows = storage::statistics(&engine.store, false)?;
    let pinned = storage::statistics(&engine.store, true)?;
    let (files_count, files_size): (i64, i64) = engine.store.file_totals()?;
    Ok(json!({
        "kinds": rows.iter().map(|(kind, count, size)| json!({
            "kind": kind.map_or("all", Kind::key), "count": count, "size": size,
        })).collect::<Vec<_>>(),
        "pinned": pinned[0].1,
        "files": {"count": files_count, "size": files_size},
    }))
}

fn qr(text: &str) -> Result<Value> {
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::H)
        .map_err(|error| format!("{error:?}"))?;
    let width = code.width();
    let modules: String = code
        .to_colors()
        .iter()
        .map(|color| if *color == qrcode::Color::Dark { '1' } else { '0' })
        .collect();
    Ok(json!({"size": width, "modules": modules}))
}

fn with_engine<T>(body: impl FnOnce(&mut Engine) -> Result<T>) -> Result<T> {
    let mut guard = ENGINE.lock().unwrap();
    let engine = guard.as_mut().ok_or("FeatherClip is not running")?;
    body(engine)
}

fn request_devices(engine: &Engine, request: Request) -> Result<()> {
    engine
        .devices
        .as_ref()
        .ok_or("Sync is not running")?
        .request(request)?;
    Ok(())
}

fn dispatch(request: &Value) -> Result<Value> {
    let op = text(request, "op")?;
    match op {
        "start" => return start(request),
        "linkPreview" => return link_preview_for(request),
        "downloadOcr" => {
            let language = ocr::language(text(request, "code")?).ok_or("Unknown language")?;
            ocr::download(language)?;
            return Ok(json!({"ok": true}));
        }
        "parseLink" => {
            let link = text(request, "text")?;
            return Ok(json!({
                "ok": devices::parse_pair_link(link).is_some(),
                "old": devices::is_old_pair_link(link),
            }));
        }
        "qr" => return qr(text(request, "text")?),
        "about" => return Ok(json!({"description": featherclip_core::about::DESCRIPTION})),
        "security" => {
            return Ok(json!(featherclip_core::about::SECURITY.iter().map(|(title, items)| json!({
                "title": title,
                "items": items.iter().map(|(name, detail)| json!({"name": name, "detail": detail})).collect::<Vec<_>>(),
            })).collect::<Vec<_>>()));
        }
        "libraries" => {
            let built = include_str!("../../libraries.json");
            if request["check"].as_bool() == Some(true) {
                let checked = featherclip_core::about::check_libraries(built)
                    .ok_or("Could not reach crates.io or Maven. Check the connection and try again.")?;
                *LIBRARIES_CHECKED.lock().unwrap() = Some(checked);
            }
            let checked = LIBRARIES_CHECKED.lock().unwrap().clone();
            return Ok(json!(featherclip_core::about::libraries(checked.as_deref().unwrap_or(built), "android")
                .into_iter()
                .map(|(title, libraries)| json!({
                    "title": title,
                    "libraries": libraries.into_iter().map(|library| json!({
                        "name": library.name, "detail": library.detail, "status": library.status,
                    })).collect::<Vec<_>>(),
                }))
                .collect::<Vec<_>>()));
        }
        _ => {}
    }
    with_engine(|engine| {
        let value = match op {
            "stop" => {
                engine.devices.take();
                json!({"stopped": true})
            }
            "resume" => {
                if engine.devices.is_none() {
                    start_devices(engine);
                }
                json!({"running": true})
            }
            "history" => history(engine, request)?,
            "clip" => {
                let clip = engine
                    .store
                    .get(number(request, "id")? as i32)?
                    .ok_or("This clip was deleted")?;
                let id = number(request, "id")? as i32;
                let mut value = clip_json(&clip);
                value["ocr"] = json!(engine.store.ocr_text(id)?);
                if clip.kind == Kind::Image {
                    value["fileName"] = json!(clip.image_file_name(engine.store.saved_at(id)?));
                }
                value
            }
            // A text message arrived: when Settings › Copy one-time codes is on and it holds a
            // code, keep the code as private text for 10 minutes and hand it to the clipboard.
            "smsCode" => {
                if engine.store.value("otp-copy").as_deref() != Some("1") {
                    return Ok(json!({"code": null}));
                }
                let code = featherclip_core::otp::one_time_code(text(request, "text")?);
                if let Some(code) = &code
                    && engine.store.capture(&Clip::private_text(code.clone(), Some(featherclip_core::otp::KEEP_SECONDS)))?
                {
                    changed(engine);
                }
                json!({"code": code})
            }
            "removeExpired" => {
                let texts = engine.store.remove_expired()?;
                if !texts.is_empty() {
                    changed(engine);
                }
                json!({"texts": texts, "next": engine.store.next_expiry()})
            }
            "pin" => {
                engine.store.toggle_pin(number(request, "id")? as i32)?;
                changed(engine);
                json!({"ok": true})
            }
            "delete" => {
                engine.store.remove(number(request, "id")? as i32)?;
                changed(engine);
                json!({"ok": true})
            }
            "edit" => {
                engine
                    .store
                    .edit(number(request, "id")? as i32, text(request, "body")?.to_owned())?;
                changed(engine);
                json!({"ok": true})
            }
            "captureText" => {
                let body = text(request, "text")?;
                // Private text (marked sensitive by its app, or a one-time code with its own
                // `keep` seconds).
                let private = request["private"].as_bool().unwrap_or(false);
                let clip = if private {
                    Clip::private_text(body.to_owned(), request["keep"].as_i64())
                } else {
                    Clip::text(body.to_owned())
                };
                if body.trim().is_empty()
                    || devices::is_pairing_code(&clip)
                    || body.len() as i64 > engine.store.number("text-clip-limit", 8, 1, 8) * 1_048_576
                {
                    return Ok(json!({"added": false}));
                }
                let added = engine.store.capture(&clip)?;
                if added {
                    changed(engine);
                }
                json!({"added": added})
            }
            "use" => {
                // Copy from history: moves the clip to the top on every device.
                let clip = engine
                    .store
                    .get(number(request, "id")? as i32)?
                    .ok_or("This clip was deleted")?;
                if clip.kind != Kind::File && engine.store.capture(&clip)? {
                    changed(engine);
                }
                clip_json(&clip)
            }
            "addFile" => {
                let added = files::add(
                    &engine.store,
                    Path::new(text(request, "path")?),
                    request["name"].as_str(),
                )?;
                if added {
                    changed(engine);
                }
                json!({"added": added})
            }
            "devices" => {
                let devices = engine.devices.as_ref();
                let peers: Vec<Value> = devices
                    .map(|devices| devices.peers().iter().map(|peer| peer_json(peer, Some(devices))).collect())
                    .unwrap_or_default();
                json!({
                    "name": engine.name,
                    "platform": devices::platform_name(),
                    "port": devices.map(Devices::port),
                    "addresses": devices::local_ipv4_addresses(),
                    "running": devices.is_some(),
                    "peers": peers,
                })
            }
            "probe" => {
                if let Some(devices) = &engine.devices {
                    devices.probe();
                }
                json!({"ok": true})
            }
            "openPairing" => {
                request_devices(engine, Request::OpenPairing)?;
                json!({"ok": true})
            }
            "closePairing" => {
                request_devices(engine, Request::ClosePairing)?;
                json!({"ok": true})
            }
            "join" => {
                request_devices(engine, Request::Join(text(request, "target")?.to_owned()))?;
                json!({"ok": true})
            }
            "newCode" => {
                request_devices(engine, Request::NewCode)?;
                json!({"ok": true})
            }
            "allow" => {
                let allow = request.get("allow").and_then(|value| value.as_bool()).unwrap_or(false);
                request_devices(engine, Request::Allow(allow))?;
                json!({"ok": true})
            }
            "typedCode" => json!({"ok": true, "code": devices::typed_code(text(request, "text")?)}),
            "cancelJoin" => {
                request_devices(engine, Request::CancelJoin)?;
                json!({"ok": true})
            }
            "forget" => {
                request_devices(engine, Request::Forget(text(request, "id")?.to_owned()))?;
                json!({"ok": true})
            }
            "preferences" => preferences(engine),
            "sounds" => json!({
                "default": featherclip_core::sound::DEFAULT,
                "sounds": featherclip_core::sound::SOUNDS
                    .iter()
                    .map(|(id, name, description)| json!({"id": id, "name": name, "description": description}))
                    .collect::<Vec<_>>(),
            }),
            "setPreference" => {
                set_preference(engine, text(request, "key")?, text(request, "value")?)?;
                preferences(engine)
            }
            "statistics" => statistics(engine)?,
            "clearUnpinned" => {
                let removed = storage::clear_unpinned(&engine.store)?;
                changed(engine);
                json!({"removed": removed})
            }
            "removeSyncedFiles" => json!({"removed": engine.store.remove_local_files()?}),
            "ocrLanguages" => {
                let order = ocr::configured_languages(&engine.store);
                json!({
                    "order": ocr::language_codes(&order),
                    "languages": ocr::LANGUAGES.iter().map(|language| json!({
                        "code": language.code,
                        "name": language.name,
                        "available": language.is_available(),
                    })).collect::<Vec<_>>(),
                    "directory": ocr::model_directory()?.parent().map(|path| path.to_string_lossy().into_owned()),
                })
            }
            "setOcrOrder" => {
                let value = text(request, "order")?;
                ocr::parse_order(value).ok_or("Unknown OCR language")?;
                engine.store.set_value("ocr-languages", value)?;
                json!({"ok": true})
            }
            "nextOcrJob" => json!({"job": engine.store.next_image_ocr_job()?}),
            "finishOcr" => {
                let indexed = engine
                    .store
                    .finish_image_ocr(number(request, "job")?, text(request, "text")?)?;
                json!({"indexed": indexed})
            }
            "setOcrText" => {
                engine
                    .store
                    .set_ocr_text(number(request, "id")? as i32, text(request, "text")?)?;
                json!({"ok": true})
            }
            _ => return Err(format!("Unknown request {op}").into()),
        };
        Ok(value)
    })
}

/// Cache key of a link preview: the clip id and its content, so an edited link (which keeps
/// its id) gets a new preview.
fn preview_key(request: &Value) -> Result<String> {
    let uid = text(request, "uid")?;
    let fingerprint = request.get("fingerprint").and_then(Value::as_str).unwrap_or_default();
    Ok(format!("{uid}:{fingerprint}"))
}

fn link_preview_for(request: &Value) -> Result<Value> {
    let uid = preview_key(request)?;
    let url = with_engine(|engine| {
        if let Some(p) = engine.previews.iter().find(|p| p.uid == uid) {
            return Ok(Err(json!({"title": p.title, "description": p.description, "image": p.image.is_some()})));
        }
        let clip = engine.store.get(number(request, "id")? as i32)?.ok_or("Clip deleted")?;
        // Only links, and never private text: its address must not be fetched.
        if clip.kind != Kind::Link || clip.private {
            return Ok(Err(json!({"title": "", "description": "", "image": false})));
        }
        Ok(Ok(clip.body))
    })?;
    let url = match url {
        Ok(url) => url,
        Err(cached) => return Ok(cached),
    };
    let preview = link_preview::fetch(&url);
    let (title, description, image) = match preview {
        Some(preview) => {
            let png = preview.image.and_then(|image| {
                let mut png = Vec::new();
                image::DynamicImage::ImageRgba8(image)
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                    .ok()?;
                Some(png)
            });
            (preview.title, preview.description, png)
        }
        None => (String::new(), String::new(), None),
    };
    let value = json!({"title": title, "description": description, "image": image.is_some()});
    with_engine(|engine| {
        engine.previews.retain(|p| p.uid != uid);
        engine.previews.push_back(CachedPreview { uid, title, description, image });
        let mut bytes: usize = engine.previews.iter().map(CachedPreview::bytes).sum();
        while (bytes > 8 * 1024 * 1024 || engine.previews.len() > 300)
            && let Some(oldest) = engine.previews.pop_front()
        {
            bytes -= oldest.bytes();
        }
        Ok(())
    })?;
    Ok(value)
}

pub fn call(request: &str) -> String {
    let result = serde_json::from_str::<Value>(request)
        .map_err(|error| error.into())
        .and_then(|request| dispatch(&request));
    match result {
        Ok(value) => json!({"ok": value}).to_string(),
        Err(error) => json!({"error": error.to_string()}).to_string(),
    }
}

/// Binary results: images and link preview pictures. Empty when unavailable.
pub fn bytes(request: &str) -> Vec<u8> {
    let Ok(request) = serde_json::from_str::<Value>(request) else {
        return Vec::new();
    };
    let result: Result<Option<Vec<u8>>> = (|| match text(&request, "op")? {
        "clipboardImage" => Ok(CLIPBOARD_IMAGE.lock().unwrap().take()),
        // A sync sound by id (Settings › Notification sound); the default when none is given.
        "chime" => Ok(Some(featherclip_core::sound::wav(
            request.get("sound").and_then(Value::as_str).unwrap_or(featherclip_core::sound::DEFAULT),
        ))),
        op => with_engine(|engine| match op {
            "image" => engine.store.preview_png(
                number(&request, "id")? as i32,
                text(&request, "fingerprint")?,
            ),
            "linkImage" => {
                let uid = preview_key(&request)?;
                Ok(engine.previews.iter().find(|p| p.uid == uid).and_then(|p| p.image.clone()))
            }
            "ocrImage" => {
                featherclip_core::history::Store::image_for_ocr(
                    &engine.data.join("history.sqlite3"),
                    number(&request, "job")?,
                )
            }
            _ => Err("Unknown binary request".into()),
        }),
    })();
    result.ok().flatten().unwrap_or_default()
}

/// Binary input: clipboard images and picked photos.
pub fn put(request: &str, data: Vec<u8>) -> String {
    let result: Result<Value> = (|| {
        let request: Value = serde_json::from_str(request)?;
        let op = text(&request, "op")?;
        if !matches!(op, "captureImage" | "addImage") {
            return Err("Unknown binary request".into());
        }
        let limit = with_engine(|engine| Ok(engine.store.number("image-clip-limit", 48, 1, 48) as usize * 1_048_576))?;
        if data.len() > limit {
            return Ok(json!({"added": false}));
        }
        // Decoding and encoding happen outside the engine lock, so the history and sync
        // calls do not wait for a large image.
        let png = to_png(&data)?;
        with_engine(|engine| {
            match op {
                "captureImage" | "addImage" => {
                    // Picked photos keep their file name; clipboard images and screenshots are
                    // named after the moment they were taken.
                    let name = request
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|name| featherclip_core::files::valid_name(name))
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            let taken = request.get("taken").and_then(Value::as_i64);
                            history::screenshot_name(taken.unwrap_or_else(history::now_seconds))
                        });
                    let clip = Clip::image(png, "Image".into()).named(name);
                    let added = if op == "captureImage" {
                        engine.store.capture(&clip)?
                    } else {
                        engine.store.insert(&clip)?
                    };
                    if added {
                        changed(engine);
                    }
                    Ok(json!({"added": added}))
                }
                _ => Err("Unknown binary request".into()),
            }
        })
    })();
    match result {
        Ok(value) => json!({"ok": value}).to_string(),
        Err(error) => json!({"error": error.to_string()}).to_string(),
    }
}
