//! About › Security and About › Libraries, shared by every FeatherClip app.

/// What protects the clips, grouped as shown in About › Security. Keep it true to the code.
/// About: what FeatherClip is, in a few sentences (shown by every app).
pub const DESCRIPTION: &str = "FeatherClip keeps a searchable history of everything you copy (text, links, images and files) and syncs it between your own phones and computers. Clips go straight between your devices, end-to-end encrypted, with no account and no FeatherClip server. Images are read with OCR, so you can find a screenshot by the words in it.";

pub const SECURITY: &[(&str, &[(&str, &str)])] = &[
    (
        "Pairing",
        &[
            (
                "Only while Pairing is open",
                "A device accepts a new device only while its Pairing screen is open, for one device at a time. It closes by itself after 10 minutes.",
            ),
            (
                "One-time code",
                "Scanning the QR code makes this device show an 8-character code that expires after 30 seconds (a new one is a tap away). After a wrong code the next try waits 2 seconds, and 20 wrong codes (or refusals) close pairing.",
            ),
            (
                "Code never sent",
                "The code is checked with SPAKE2, a password-authenticated key exchange, so it never crosses the network and the pairing exchange can't be used to test guesses offline.",
            ),
            (
                "Device keys",
                "Each device creates its own X25519 key pair. Pairing exchanges and pins the public keys; from then on only those devices can connect.",
            ),
        ],
    ),
    (
        "Sync",
        &[
            (
                "End-to-end encrypted",
                "Every connection uses the Noise protocol (X25519, ChaCha20-Poly1305, BLAKE2s). Clips, files and settings go straight between your devices; a relay, when one is used, only passes on encrypted bytes.",
            ),
            (
                "Both sides verified",
                "Each connection proves both device keys before anything is exchanged. Unknown devices are refused.",
            ),
            (
                "Private beacon",
                "Paired devices find each other's new address with packets that look random to everyone else: no name, no key and nothing that links two packets. Old packets are refused.",
            ),
            (
                "Sync over the internet",
                "When no network path reaches a paired device, FeatherClip connects through n0's public iroh relays, trying a direct path through the routers first. The relays see only device-derived endpoint ids, IP addresses and timing, never clips. Only paired devices are let through, the endpoint runs only while a device is out of direct reach, and Settings › Sync turns it off.",
            ),
            (
                "Nearby discovery only while pairing",
                "While a device joins, it asks the local network for the device showing its code, and that device answers. Outside pairing, FeatherClip announces itself only through the private beacon.",
            ),
            (
                "Limits",
                "Size limits on clips, images and files, and a cap on connections per address, protect against oversized or flooding peers.",
            ),
        ],
    ),
    (
        "On this device",
        &[
            (
                "No account, no cloud, no tracking",
                "There is no FeatherClip server and no analytics. Network use is limited to your paired devices (and the relays above), link previews, OCR language downloads and the library check you start in About › Libraries.",
            ),
            (
                "Password managers respected",
                "Text that password managers and apps mark as private is hidden in the history, never searchable, synced only if you allow it, and removed after the time you choose (Settings). Pairing links are never stored.",
            ),
            (
                "Private files",
                "History and device keys are stored in files only your user account can read. They are not encrypted on disk, so keep disk encryption on.",
            ),
            (
                "Safe link previews",
                "Previews skip private-network addresses and links that carry tokens or actions, such as sign-in, reset or unsubscribe links.",
            ),
            (
                "Received files",
                "Files are saved only in the folder you chose, with cleaned-up names, and only after their checksum matches.",
            ),
        ],
    ),
];

pub struct Library {
    pub name: String,
    pub detail: String,
    pub status: String,
}

/// Parses the library list written at build time (tools/libraries.py): versions in this
/// build and whether they were the newest when it was built, or when `check_libraries`
/// last ran (only when the user asks for it).
/// `platform` ("linux", "android", ...) picks the app's own group next to the shared ones.
pub fn libraries(json: &str, platform: &str) -> Vec<(String, Vec<Library>)> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let checked = value["checked"].as_str().unwrap_or("").to_owned();
    value["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|group| group["platform"].as_str().is_none_or(|own| own.is_empty() || own == platform))
        .map(|group| {
            let title = group["title"].as_str().unwrap_or("").to_owned();
            let libraries = group["libraries"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|library| {
                    let version = library["version"].as_str().unwrap_or("?");
                    let latest = library["latest"].as_str().unwrap_or("");
                    let status = if latest.is_empty() {
                        version.to_owned()
                    } else if latest == version || version_key(latest) <= version_key(version) {
                        format!("{version} · up to date")
                    } else {
                        format!("{version} · {latest} available")
                    };
                    Library {
                        name: library["name"].as_str().unwrap_or("").to_owned(),
                        detail: library["purpose"].as_str().unwrap_or("").to_owned(),
                        status,
                    }
                })
                .collect();
            (title, libraries)
        })
        .chain((!checked.is_empty()).then(|| {
            (
                String::new(),
                vec![Library {
                    name: "Checked when this version was built".into(),
                    detail: if value["online"].as_bool() == Some(true) {
                        format!("Compared with the newest releases on {checked}, just now")
                    } else {
                        format!("Compared with the newest releases on {checked}")
                    },
                    status: String::new(),
                }],
            )
        }))
        .collect()
}

const CHECK_AGENT: &str = "FeatherClip (library update check)";

/// Looks up the newest release of every library on crates.io (stable releases) and on
/// Google Maven or Maven Central (betas included) and returns the list with "latest"
/// filled in, for `libraries`. Only library names go out, with a generic User-Agent.
/// `None` when nothing could be reached.
pub fn check_libraries(json: &str) -> Option<String> {
    let mut value: serde_json::Value = serde_json::from_str(json).ok()?;
    let mut jobs: Vec<(usize, usize, String, bool)> = Vec::new();
    for (g, group) in value["groups"].as_array()?.iter().enumerate() {
        for (l, library) in group["libraries"].as_array().into_iter().flatten().enumerate() {
            match library["coordinate"].as_str() {
                Some(coordinate) => jobs.push((g, l, coordinate.to_owned(), true)),
                None => jobs.push((g, l, library["name"].as_str().unwrap_or("").to_owned(), false)),
            }
        }
    }
    let queue = std::sync::Mutex::new(jobs.into_iter());
    let found = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                loop {
                    let Some((g, l, name, maven)) = queue.lock().unwrap().next() else {
                        return;
                    };
                    let latest = if maven { newest_maven(&name) } else { newest_crate(&name) };
                    if let Some(latest) = latest {
                        found.lock().unwrap().push((g, l, latest));
                    }
                }
            });
        }
    });
    let found = found.into_inner().unwrap();
    if found.is_empty() {
        return None;
    }
    for (g, l, latest) in found {
        value["groups"][g]["libraries"][l]["latest"] = latest.into();
    }
    value["checked"] = today().into();
    value["online"] = true.into();
    serde_json::to_string(&value).ok()
}

fn fetch(url: &str, limit: usize) -> Option<Vec<u8>> {
    let url = url::Url::parse(url).ok()?;
    crate::http::get_as(url, limit, std::time::Duration::from_secs(10), &|url| {
        url.scheme() == "https" && matches!(url.host_str(), Some("crates.io" | "dl.google.com" | "repo1.maven.org"))
    }, CHECK_AGENT).map(|(_, body)| body)
}

fn newest_crate(name: &str) -> Option<String> {
    if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_') {
        return None;
    }
    let body = fetch(&format!("https://crates.io/api/v1/crates/{name}?include="), 64 * 1024)?;
    let value: serde_json::Value = serde_json::from_slice(&body).ok()?;
    value["crate"]["default_version"].as_str().map(str::to_owned)
}

fn newest_maven(coordinate: &str) -> Option<String> {
    let (group, artifact) = coordinate.split_once(':')?;
    let valid = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(&byte));
    if !valid(group) || !valid(artifact) {
        return None;
    }
    let path = format!("{}/{artifact}/maven-metadata.xml", group.replace('.', "/"));
    ["https://dl.google.com/android/maven2/", "https://repo1.maven.org/maven2/"]
        .iter()
        .find_map(|base| {
            let body = fetch(&format!("{base}{path}"), 512 * 1024)?;
            let xml = String::from_utf8(body).ok()?;
            xml.split("<version>")
                .skip(1)
                .filter_map(|part| part.split_once("</version>").map(|(version, _)| version.trim().to_owned()))
                .max_by(|a, b| version_key(a).cmp(&version_key(b)))
        })
}

/// 1.7.0 > 1.7.0-rc01 > 1.7.0-beta02 > 1.7.0-alpha03 (same order as tools/libraries.py).
fn version_key(version: &str) -> (Vec<u64>, u8, Vec<u64>) {
    let (main, suffix) = version.split_once('-').unwrap_or((version, ""));
    let numbers = main.split('.').map(|part| part.parse().unwrap_or(0)).collect();
    let kind: String = suffix.chars().take_while(char::is_ascii_alphabetic).collect::<String>().to_lowercase();
    let rank = match kind.as_str() {
        "" => 4,
        "rc" => 3,
        "beta" => 2,
        "alpha" => 1,
        _ => 0,
    };
    let tail = suffix
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect();
    (numbers, rank, tail)
}

/// Today's date (UTC) as YYYY-MM-DD.
fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() / 86_400) as i64;
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod library_tests {
    use super::*;

    #[test]
    fn orders_versions_like_the_build_script() {
        assert!(version_key("1.7.0") > version_key("1.7.0-rc01"));
        assert!(version_key("1.7.0-rc01") > version_key("1.7.0-beta02"));
        assert!(version_key("1.7.0-beta02") > version_key("1.7.0-alpha03"));
        assert!(version_key("1.10.0") > version_key("1.9.9"));
        assert_eq!(today().len(), 10);
    }

    /// Needs internet access.
    #[test]
    #[ignore]
    fn checks_libraries_online() {
        let checked = check_libraries(include_str!("../../libraries.json")).unwrap();
        let groups = libraries(&checked, "android");
        assert!(groups.iter().any(|(_, list)| list.iter().any(|library| library.status.contains("up to date"))));
        for (title, list) in groups {
            for library in list {
                println!("{title}: {} {}", library.name, library.status);
            }
        }
    }
}
