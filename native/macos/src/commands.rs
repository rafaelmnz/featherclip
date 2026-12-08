//! Single instance: the running FeatherClip listens on a Unix socket (0600, in the per-user
//! temporary folder, named after the data folder) for "OpenMain", "ToggleHistory" and "Ping"
//! from later launches (`MACOS.md` §2).
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    time::Duration,
};

pub const OPEN_MAIN: &str = "OpenMain";
pub const TOGGLE_HISTORY: &str = "ToggleHistory";
pub const PING: &str = "Ping";

/// One socket per data folder, so a test copy with `FEATHERCLIP_DATA_DIR` runs on its own.
/// The temporary folder keeps the path short (Unix socket paths are limited to 104 bytes).
fn socket_path() -> Option<PathBuf> {
    let data = featherclip_core::history::data_path().ok()?;
    let tag = blake3::hash(data.as_os_str().as_encoded_bytes()).to_hex();
    let folder = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(|| "/tmp".into());
    Some(folder.join(format!("featherclip-{}.sock", &tag[..16])))
}

/// Sends a command to a running FeatherClip; `false` when none answers.
pub fn send(command: &str) -> bool {
    let Some(path) = socket_path() else {
        return false;
    };
    let Ok(mut stream) = UnixStream::connect(path) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    if writeln!(stream, "{command}").is_err() {
        return false;
    }
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).is_ok() && answer.trim() == "OK"
}

/// Serves commands on a thread of its own; `handle` runs there for each known command.
pub fn serve(handle: impl Fn(&str) + Send + 'static) -> std::io::Result<()> {
    let path = socket_path().ok_or_else(|| std::io::Error::other("No data folder"))?;
    // A socket left by a crash: nobody answered `send`, so it is stale.
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            // Commands are a few bytes: never buffer more than a line's worth.
            let mut reader = BufReader::new((&stream).take(256));
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let command = line.trim();
            let known = [OPEN_MAIN, TOGGLE_HISTORY, PING].contains(&command);
            if known && command != PING {
                handle(command);
            }
            let _ = writeln!(&stream, "{}", if known { "OK" } else { "Unknown command" });
        }
    });
    Ok(())
}
