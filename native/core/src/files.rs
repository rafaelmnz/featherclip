//! File clips: added only with the + button, saved in the chosen folder,
//! transferred between devices by the sync engine.

use crate::history::{Clip, FileInfo, Kind, MAX_FILE_BYTES, Result, Store};
use rusqlite::Connection;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const DEFAULT_LIMIT_MB: i64 = 512;
const SEARCHABLE_TEXT_BYTES: u64 = 1024 * 1024;
const MAX_NAME_BYTES: usize = 255;

/// Default save folder: Downloads/FeatherClip.
pub fn default_folder() -> PathBuf {
    if let Some(folder) = std::env::var_os("FEATHERCLIP_FILES_DIR") {
        return PathBuf::from(folder);
    }
    #[cfg(target_os = "android")]
    {
        PathBuf::from("/storage/emulated/0/Download/FeatherClip")
    }
    #[cfg(not(target_os = "android"))]
    {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        home.join("Downloads").join("FeatherClip")
    }
}

pub fn folder(store: &Store) -> PathBuf {
    store
        .value("files-folder")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(default_folder)
}

pub fn set_folder(store: &Store, folder: &Path) -> Result<()> {
    if !folder.is_absolute() {
        return Err("Choose a complete folder path".into());
    }
    fs::create_dir_all(folder)?;
    store.set_value(
        "files-folder",
        folder.to_str().ok_or("Choose a folder with a UTF-8 path")?,
    )
}

pub fn limit_mb(store: &Store) -> i64 {
    store.number("file-limit-mb", DEFAULT_LIMIT_MB, 1, DEFAULT_LIMIT_MB)
}

pub(crate) fn limit_bytes(connection: &Connection) -> u64 {
    let mb = connection
        .query_row(
            "SELECT value FROM preferences WHERE key='file-limit-mb'",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(DEFAULT_LIMIT_MB)
        .clamp(1, DEFAULT_LIMIT_MB);
    (mb as u64 * 1024 * 1024).min(MAX_FILE_BYTES)
}

/// Adds a file to the history (the + > Add file action) and to the sync pool.
/// The file is copied into the save folder unless it is already there.
/// Returns `false` when the same file is already in the history.
pub fn add(store: &Store, source: &Path, display_name: Option<&str>) -> Result<bool> {
    let metadata = fs::metadata(source)?;
    if !metadata.is_file() {
        return Err("Choose a file".into());
    }
    let limit = limit_bytes(&store.connection);
    if metadata.len() > limit {
        return Err(format!(
            "Files larger than {} MB are not added. Change the limit in Settings › Files.",
            limit / (1024 * 1024)
        )
        .into());
    }
    let name = sanitize_name(
        display_name
            .map(str::to_owned)
            .or_else(|| source.file_name().map(|name| name.to_string_lossy().into_owned()))
            .as_deref()
            .unwrap_or("file"),
    );
    let folder = folder(store);
    fs::create_dir_all(&folder)?;
    // A link in the save folder is copied like any outside file: the clip then points
    // at a file of its own, not at whatever the link may point to later.
    let link = fs::symlink_metadata(source)?.file_type().is_symlink();
    let inside = !link && source
        .parent()
        .zip(fs::canonicalize(&folder).ok())
        .is_some_and(|(parent, folder)| fs::canonicalize(parent).ok() == Some(folder));
    let mut staged = if inside { None } else { Some(tempfile::NamedTempFile::new_in(&folder)?) };
    let (hash, size) = match &mut staged {
        Some(file) => hash_and_copy(source, file, limit)?,
        None => hash_and_copy(source, &mut io::sink(), limit)?,
    };
    let known: bool = store.connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM history WHERE kind='file' AND fingerprint=?1)",
        [&hash[..]],
        |row| row.get(0),
    )?;
    if known {
        return Ok(false);
    }
    let destination = match staged {
        Some(file) => publish(file.into_temp_path(), &folder, &name)?,
        None => source.to_path_buf(),
    };
    let clip = Clip {
        private: false,
        keep: None,
        source: crate::history::Source::Here,
        kind: Kind::File,
        search_text: search_text(&name, &destination),
        body: name,
        image: None,
        favorite: false,
        file: Some(FileInfo {
            size,
            hash,
            path: Some(destination.to_string_lossy().into_owned()),
            ready: true,
        }),
    };
    match store.insert(&clip) {
        Ok(true) => Ok(true),
        other => {
            if !inside {
                let _ = fs::remove_file(&destination);
            }
            other
        }
    }
}

pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= MAX_NAME_BYTES
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|character| matches!(character, '/' | '\\' | '\0') || character.is_control())
}

/// Makes a received or picked name safe to create in the save folder.
pub fn sanitize_name(name: &str) -> String {
    let mut clean: String = name
        .chars()
        .map(|character| {
            if matches!(character, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                || character.is_control()
            {
                '_'
            } else {
                character
            }
        })
        .collect();
    // Direction overrides can disguise an extension ("photo\u{202e}gpj.exe").
    clean.retain(|character| {
        !matches!(character, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    });
    // Windows drops trailing dots and spaces, so the file would get another name.
    clean = clean.trim().trim_start_matches('.').trim_end_matches(['.', ' ']).to_owned();
    // Device names Windows reserves in every folder (with any extension).
    let stem = clean.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        clean.insert(0, '_');
    }
    while clean.len() > 200 {
        let (stem, extension) = split_extension(&clean);
        let mut stem = stem.to_owned();
        stem.pop();
        clean = format!("{stem}{extension}");
        if stem.is_empty() {
            clean.truncate(200);
            break;
        }
    }
    if clean.is_empty() { "file".into() } else { clean }
}

fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(index) if index > 0 && name.len() - index <= 12 => name.split_at(index),
        _ => (name, ""),
    }
}

/// Publish complete bytes without replacing an existing file or following a name collision.
pub(crate) fn publish(mut staged: tempfile::TempPath, folder: &Path, name: &str) -> Result<PathBuf> {
    let name = sanitize_name(name);
    let (stem, extension) = split_extension(&name);
    for number in 1..=10_000 {
        let destination = if number == 1 {
            folder.join(&name)
        } else {
            folder.join(format!("{stem} ({number}){extension}"))
        };
        match staged.persist_noclobber(&destination) {
            Ok(_) => return Ok(destination),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => staged = error.path,
            Err(error) => return Err(error.error.into()),
        }
    }
    Err("Too many files with the same name in the save folder".into())
}

pub(crate) fn hash_and_copy(path: &Path, output: &mut impl Write, limit: u64) -> Result<([u8; 32], u64)> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        size += read as u64;
        if size > limit {
            return Err("File exceeds the configured size limit".into());
        }
        output.write_all(&buffer[..read])?;
        hasher.update(&buffer[..read]);
    }
    Ok((*hasher.finalize().as_bytes(), size))
}

pub(crate) fn remove_saved(paths: &[PathBuf]) {
    for path in paths {
        if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file()) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Short type name shown on file cards and indexed for search.
pub fn type_label(name: &str) -> &'static str {
    let extension = extension(name);
    match extension.as_str() {
        "pdf" => "PDF document",
        "doc" | "docx" | "odt" | "rtf" | "pages" => "Document",
        "xls" | "xlsx" | "ods" | "csv" | "numbers" => "Spreadsheet",
        "ppt" | "pptx" | "odp" | "key" => "Presentation",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "heif" | "bmp" | "tif" | "tiff"
        | "svg" | "avif" => "Image",
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "3gp" => "Video",
        "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus" | "aac" => "Audio",
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" => "Archive",
        "apk" | "dmg" | "exe" | "msi" | "deb" | "rpm" | "appimage" | "pkg" => "App package",
        _ if is_text_extension(&extension) => "Text file",
        _ => "File",
    }
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn is_text_extension(extension: &str) -> bool {
    matches!(
        extension,
        "txt" | "md" | "markdown" | "csv" | "tsv" | "json" | "xml" | "html" | "htm" | "css"
            | "js" | "ts" | "tsx" | "jsx" | "rs" | "py" | "kt" | "kts" | "java" | "c" | "h"
            | "cpp" | "hpp" | "cc" | "go" | "swift" | "sh" | "zsh" | "bash" | "ps1" | "bat"
            | "yaml" | "yml" | "toml" | "ini" | "conf" | "cfg" | "log" | "sql" | "srt" | "vtt"
            | "tex" | "rb" | "php" | "lua" | "dart" | "gradle" | "properties" | "env" | "svg"
    )
}

/// Search text for a file clip: its name, type, and for text-based files the
/// first megabyte of the contents. PDF and Office files are found by name and type.
fn search_text(name: &str, path: &Path) -> String {
    let label = type_label(name);
    let mut text = format!("{name}\n{label}");
    let extension = extension(name);
    if label != "File" && !is_text_extension(&extension) {
        return text;
    }
    let Ok(file) = File::open(path) else {
        return text;
    };
    let mut contents = Vec::new();
    if file
        .take(SEARCHABLE_TEXT_BYTES)
        .read_to_end(&mut contents)
        .is_err()
    {
        return text;
    }
    let sniffed = !contents.is_empty()
        && !contents[..contents.len().min(8192)].contains(&0)
        && std::str::from_utf8(&contents[..contents.len().min(8192)]).is_ok_or_truncated();
    if is_text_extension(&extension) || (label == "File" && sniffed) {
        let body = String::from_utf8_lossy(&contents);
        text.push('\n');
        text.push_str(&body);
    }
    text
}

trait Utf8Prefix {
    fn is_ok_or_truncated(&self) -> bool;
}

impl Utf8Prefix for std::result::Result<&str, std::str::Utf8Error> {
    /// A prefix cut in the middle of a character still counts as text.
    fn is_ok_or_truncated(&self) -> bool {
        match self {
            Ok(_) => true,
            Err(error) => error.error_len().is_none(),
        }
    }
}


// The test makes a symlink (Unix only).
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn sanitized_names_are_safe_on_every_platform() {
        assert_eq!(sanitize_name("photo\u{202e}gpj.exe"), "photogpj.exe");
        assert_eq!(sanitize_name("notes. . "), "notes");
        assert_eq!(sanitize_name("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_name("lpt1"), "_lpt1");
        assert_eq!(sanitize_name("com10.txt"), "com10.txt");
        assert_eq!(sanitize_name("a:b*c?.txt"), "a_b_c_.txt");
        assert_eq!(sanitize_name("..."), "file");
    }

    #[test]
    fn publishes_a_complete_file_without_following_a_name_collision() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let existing = dir.path().join("other");
        fs::write(&existing, b"original")?;
        std::os::unix::fs::symlink(&existing, dir.path().join("report.txt"))?;
        let mut staged = tempfile::NamedTempFile::new_in(dir.path())?;
        staged.write_all(b"new")?;
        let path = publish(staged.into_temp_path(), dir.path(), "report.txt")?;
        assert_eq!(path, dir.path().join("report (2).txt"));
        assert_eq!(fs::read(path)?, b"new");
        assert_eq!(fs::read(existing)?, b"original");
        Ok(())
    }
}
