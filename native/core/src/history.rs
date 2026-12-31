use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use crate::private_fs::OpenOptionsExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::BufReader,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const MAX_IMAGE_BYTES: usize = 48 * 1024 * 1024;
pub const MAX_TEXT_BYTES: usize = 8 * 1024 * 1024;
pub const HISTORY_PAGE_SIZE: i64 = 60;
pub const MIB: i64 = 1_048_576;
/// Hard ceiling for one synced file; the user can choose a lower limit.
pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
pub const SCHEMA_VERSION: i32 = 3;
const MAX_BACKUP_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Link,
    Html,
    Image,
    File,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Link => "link",
            Self::Html => "html",
            Self::Image => "image",
            Self::File => "file",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "text" => Some(Self::Text),
            "link" => Some(Self::Link),
            "html" => Some(Self::Html),
            "image" => Some(Self::Image),
            "file" => Some(Self::File),
            _ => None,
        }
    }

    pub fn for_text(text: &str) -> Self {
        let text = text.trim();
        if crate::clipboard_markup::is_html_source(text) {
            return Self::Html;
        }
        if text.contains(char::is_whitespace) {
            return Self::Text;
        }
        match url::Url::parse(text) {
            Ok(url) if matches!(url.scheme(), "http" | "https") && url.host().is_some() => {
                Self::Link
            }
            _ => Self::Text,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Clip {
    pub kind: Kind,
    pub body: String,
    pub search_text: String,
    pub image: Option<Vec<u8>>,
    #[serde(default)]
    pub favorite: bool,
    /// Present for file clips: `body` holds the file name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileInfo>,
    /// Marked private by the app it came from (passwords, one-time codes): hidden in the
    /// history, not searchable, synced only when allowed, and removed after a while.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Seconds to keep this private clip, instead of the "Keep private text" setting
    /// (one-time codes: 10 minutes). 0 keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<i64>,
    /// How a captured clip reached this device's clipboard. Only read by `Store::capture`.
    #[serde(skip)]
    pub source: Source,
}

/// How a clip reached this device's clipboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// Copied on this device.
    #[default]
    Here,
    /// Put there by a remote desktop session: kept in this device's history only. The other
    /// computer's own FeatherClip syncs the clip if it should.
    RemoteDesktop,
    /// Not necessarily a new copy (Apple's Universal Clipboard, or what the clipboard held
    /// before FeatherClip started): a clip the history already has is left as it is.
    Handoff,
}

/// The clipboard format RustDesk adds to everything it copies over from the other computer,
/// under this name on every platform (`RUSTDESK_CLIPBOARD_OWNER_FORMAT` in its source).
pub const RUSTDESK_FORMAT: &str = "dyn.com.rustdesk.owner";

/// Settings for private clips (see `Clip::private`).
pub const PRIVATE_SYNC: &str = "private-sync";
pub const PRIVATE_KEEP: &str = "private-keep";
/// How long private clips stay, in seconds; 0 keeps them until deleted.
pub const PRIVATE_KEEP_CHOICES: [i64; 5] = [60, 5 * 60, 60 * 60, 24 * 60 * 60, 0];
pub const PRIVATE_KEEP_LABELS: [&str; 5] = ["1 minute", "5 minutes", "1 hour", "1 day", "Until I delete them"];
pub const PRIVATE_KEEP_DEFAULT: i64 = 60;
/// What the history shows instead of private text.
pub const PRIVATE_MASK: &str = "••••••••••";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub size: u64,
    /// BLAKE3 of the file contents; doubles as the clip fingerprint.
    pub hash: [u8; 32],
    /// Where the file is saved on this device (absent until it has arrived).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default)]
    pub ready: bool,
}

impl Clip {
    pub fn size(&self) -> i64 {
        (self.body.len() + self.image.as_ref().map_or(0, Vec::len)) as i64
    }

    pub fn text(body: String) -> Self {
        Self {
            kind: Kind::for_text(&body),
            search_text: body.clone(),
            body,
            image: None,
            favorite: false,
            file: None,
            private: false,
            keep: None,
            source: Source::Here,
        }
    }

    /// Text an app marked as private (see `Clip::private`).
    pub fn private_text(body: String, keep: Option<i64>) -> Self {
        Self { private: true, keep, ..Self::text(body) }
    }

    pub fn image(png: Vec<u8>, search_text: String) -> Self {
        Self {
            kind: Kind::Image,
            body: String::new(),
            search_text,
            image: Some(png),
            favorite: false,
            file: None,
            private: false,
            keep: None,
            source: Source::Here,
        }
    }

    /// Image clips carry the name they get when dragged out as a file: the original file
    /// name when added by hand, a dated screenshot name otherwise.
    pub fn named(mut self, name: String) -> Self {
        self.body = name;
        self
    }

    /// File name for this image when it is dropped into a folder or opened in another app:
    /// the original file name for images added from a file, otherwise "Screenshot <date>
    /// <time>.png" from when it was copied (also for clips saved before images had names).
    /// The image data is PNG.
    pub fn image_file_name(&self, saved_at: i64) -> String {
        let name = self.body.trim();
        let path = std::path::Path::new(name);
        match (path.file_stem().and_then(|stem| stem.to_str()), path.extension()) {
            (Some(stem), Some(_)) if !stem.is_empty() && crate::files::valid_name(name) => {
                // Also safe on Windows: no `:` (alternate streams), reserved names, ….
                crate::files::sanitize_name(&format!("{stem}.png"))
            }
            _ => screenshot_name(saved_at),
        }
    }

    pub fn normalize(mut self) -> Self {
        if self.kind == Kind::Html
            && self.body != self.search_text
            && !self.search_text.trim().is_empty()
        {
            self.body = std::mem::take(&mut self.search_text);
        }
        if matches!(self.kind, Kind::Html | Kind::Text) {
            self.kind = Kind::for_text(&self.body);
            if self.body != self.search_text {
                self.search_text.clone_from(&self.body);
            }
        }
        self
    }

    pub fn validate(&self) -> Result<()> {
        if self.search_text.len() > MAX_TEXT_BYTES || self.body.len() > MAX_TEXT_BYTES {
            return Err("Clipboard text exceeds the 8 MiB limit".into());
        }
        match (self.kind, &self.image, &self.file) {
            (Kind::Image, Some(image), None)
                if image.len() <= MAX_IMAGE_BYTES && !image.is_empty() =>
            {
                Ok(())
            }
            (Kind::Image, _, _) => Err("Invalid or oversized clipboard image".into()),
            (Kind::File, None, Some(file))
                if file.size <= MAX_FILE_BYTES && crate::files::valid_name(&self.body) =>
            {
                Ok(())
            }
            (Kind::File, _, _) => Err("Invalid or oversized file".into()),
            (_, None, None) if !self.body.is_empty() => Ok(()),
            _ => Err("Invalid clipboard entry".into()),
        }
    }

    /// Identity of the content, normalised so the same clip copied on different
    /// platforms matches: line endings for text, decoded pixels for images.
    pub fn fingerprint(&self) -> blake3::Hash {
        if let Some(file) = &self.file {
            blake3::Hash::from_bytes(file.hash)
        } else if let Some(image) = &self.image {
            image_fingerprint(image)
        } else {
            text_fingerprint(&self.body)
        }
    }
}

pub fn text_fingerprint(body: &str) -> blake3::Hash {
    if body.contains('\r') {
        blake3::hash(body.replace("\r\n", "\n").replace('\r', "\n").as_bytes())
    } else {
        blake3::hash(body.as_bytes())
    }
}

/// Bound both the decoder output and the subsequent conversion to RGBA.
pub fn decode_clip_image(bytes: &[u8]) -> image::ImageResult<image::DynamicImage> {
    use image::{ImageDecoder, ImageError, ImageReader, error::{LimitError, LimitErrorKind}};
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_IMAGE_BYTES as u64);
    reader.limits(limits);
    let decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_IMAGE_BYTES as u64 / 4
        || decoder.total_bytes() > MAX_IMAGE_BYTES as u64
    {
        return Err(ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory)));
    }
    image::DynamicImage::from_decoder(decoder)
}

pub fn image_fingerprint(bytes: &[u8]) -> blake3::Hash {
    let Ok(decoded) = decode_clip_image(bytes) else {
        return blake3::hash(bytes);
    };
    let pixels = decoded.into_rgba8();
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"rgba8");
    hasher.update(&pixels.width().to_le_bytes());
    hasher.update(&pixels.height().to_le_bytes());
    hasher.update(pixels.as_raw());
    hasher.finalize()
}

/// Content-derived clip id: the same clip copied on two devices gets the same id.
pub fn clip_uid(kind: Kind, fingerprint: &blake3::Hash) -> [u8; 16] {
    let mut hasher = blake3::Hasher::new_derive_key("FeatherClip 2 clip id");
    hasher.update(kind.key().as_bytes());
    hasher.update(fingerprint.as_bytes());
    let mut uid = [0; 16];
    uid.copy_from_slice(&hasher.finalize().as_bytes()[..16]);
    uid
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// Seen on this device's clipboard.
    Capture,
    /// Added with the + button.
    Add,
    /// Restored from a backup: never pushed to other clipboards.
    Import,
}

const ECHO_WINDOW_MS: i64 = 10_000;

/// Records a clip as private, with its expiry from `keep` or the "Keep private text"
/// setting, and whether it may sync ("Sync private text"; text a remote desktop session
/// brought never does, so it can't hide or remove another device's own clip).
fn mark_private(connection: &Connection, uid: &[u8], keep: Option<i64>, brought: bool) -> Result<()> {
    let setting = |key: &str| -> Option<String> {
        connection
            .query_row("SELECT value FROM preferences WHERE key=?1", [key], |row| row.get(0))
            .optional()
            .ok()
            .flatten()
    };
    let keep = keep.unwrap_or_else(|| {
        setting(PRIVATE_KEEP).and_then(|value| value.parse().ok()).unwrap_or(PRIVATE_KEEP_DEFAULT)
    });
    let sync = !brought && setting(PRIVATE_SYNC).is_some_and(|value| value == "1");
    connection.execute(
        "INSERT OR REPLACE INTO private_clips(uid,expires_at,local)
         VALUES (?1,CASE WHEN ?2>0 THEN unixepoch()+?2 ELSE 0 END,?3)",
        params![uid, keep.max(0), !sync],
    )?;
    Ok(())
}

fn history_table(name: &str) -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS {name} (
             id INTEGER PRIMARY KEY,
             uid BLOB NOT NULL UNIQUE CHECK(length(uid)=16),
             kind TEXT NOT NULL CHECK(kind IN ('text','link','html','image','file')),
             body TEXT NOT NULL,
             search_text TEXT NOT NULL,
             image BLOB,
             fingerprint BLOB NOT NULL,
             favorite INTEGER NOT NULL DEFAULT 0,
             saved_at INTEGER NOT NULL DEFAULT (unixepoch()),
             hlc INTEGER NOT NULL DEFAULT 0,
             pin_hlc INTEGER NOT NULL DEFAULT 0,
             copied INTEGER NOT NULL DEFAULT 1,
             received_at INTEGER NOT NULL DEFAULT 0,
             file_size INTEGER,
             file_path TEXT,
             file_ready INTEGER NOT NULL DEFAULT 0,
             UNIQUE(kind,fingerprint)
         );"
    )
}

const PRAGMAS: &str = "PRAGMA trusted_schema=OFF;
     PRAGMA secure_delete=ON;
     PRAGMA journal_mode=WAL;
     PRAGMA journal_size_limit=8388608;
     PRAGMA synchronous=NORMAL;
     PRAGMA temp_store=MEMORY;
     PRAGMA cache_size=-4096;
     PRAGMA foreign_keys=ON;";

/// Search, OCR and preference tables; valid for every schema version.
const COMMON: &str = "CREATE VIRTUAL TABLE IF NOT EXISTS history_fts USING fts5(
         search_text, content='history', content_rowid='id', tokenize='unicode61'
     );
     CREATE TRIGGER IF NOT EXISTS history_added AFTER INSERT ON history BEGIN
         INSERT INTO history_fts(rowid, search_text) VALUES (new.id,new.search_text);
     END;
     CREATE TRIGGER IF NOT EXISTS history_removed AFTER DELETE ON history BEGIN
         INSERT INTO history_fts(history_fts,rowid,search_text)
         VALUES ('delete',old.id,old.search_text);
     END;
     CREATE TRIGGER IF NOT EXISTS history_updated AFTER UPDATE OF search_text ON history BEGIN
         INSERT INTO history_fts(history_fts,rowid,search_text)
         VALUES ('delete',old.id,old.search_text);
         INSERT INTO history_fts(rowid,search_text) VALUES (new.id,new.search_text);
     END;
     CREATE TABLE IF NOT EXISTS preferences(key TEXT PRIMARY KEY, value TEXT NOT NULL);
     CREATE TABLE IF NOT EXISTS image_ocr_jobs (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         image_id INTEGER NOT NULL UNIQUE REFERENCES history(id) ON DELETE CASCADE
     );
     CREATE TABLE IF NOT EXISTS image_ocr_text (
         image_id INTEGER PRIMARY KEY REFERENCES history(id) ON DELETE CASCADE,
         text TEXT NOT NULL
     );
     CREATE VIRTUAL TABLE IF NOT EXISTS image_ocr_fts USING fts5(
         text, content='image_ocr_text', content_rowid='image_id', tokenize='unicode61'
     );
     CREATE TRIGGER IF NOT EXISTS image_ocr_enqueue AFTER INSERT ON history
     WHEN new.kind='image' AND EXISTS (SELECT 1 FROM preferences
                                      WHERE key='auto-ocr' AND value='1') BEGIN
         INSERT INTO image_ocr_jobs(image_id) VALUES (new.id);
     END;
     CREATE TRIGGER IF NOT EXISTS image_ocr_added AFTER INSERT ON image_ocr_text BEGIN
         INSERT INTO image_ocr_fts(rowid,text) VALUES (new.image_id,new.text);
     END;
     CREATE TRIGGER IF NOT EXISTS image_ocr_removed AFTER DELETE ON image_ocr_text BEGIN
         INSERT INTO image_ocr_fts(image_ocr_fts,rowid,text)
         VALUES ('delete',old.image_id,old.text);
     END;";

/// Sync bookkeeping (schema 3).
/// - tombstones: deleted clip ids. `local=1` marks clips removed by automatic
///   cleanup on this device only; they are never sent, but stop the same
///   version from coming back.
/// - changes: compacted change log, one row per clip id, in modification order.
///   Each peer has a cursor (`peer_state.acked`) into it, so a device that was
///   offline receives everything it missed, and a new peer receives everything.
/// - local_clips: clips a remote desktop session brought here. They never enter `changes`,
///   and have random ids, so they can't collide with what peers know by the content's id.
const SYNC: &str = "CREATE TABLE IF NOT EXISTS sync_clock (
         id INTEGER PRIMARY KEY CHECK(id=1),
         node BLOB NOT NULL,
         clock INTEGER NOT NULL
     );
     CREATE TABLE IF NOT EXISTS tombstones (
         uid BLOB PRIMARY KEY,
         hlc INTEGER NOT NULL,
         local INTEGER NOT NULL,
         kind TEXT NOT NULL,
         fingerprint BLOB NOT NULL,
         deleted_at INTEGER NOT NULL
     );
     CREATE TABLE IF NOT EXISTS changes (
         seq INTEGER PRIMARY KEY AUTOINCREMENT,
         uid BLOB NOT NULL UNIQUE,
         origin TEXT
     );
     CREATE TABLE IF NOT EXISTS peer_state (
         peer TEXT PRIMARY KEY,
         acked INTEGER NOT NULL DEFAULT 0,
         node BLOB
     );
     CREATE TABLE IF NOT EXISTS file_jobs (
         uid BLOB PRIMARY KEY,
         peer TEXT NOT NULL,
         attempts INTEGER NOT NULL DEFAULT 0,
         next_try INTEGER NOT NULL DEFAULT 0
     );
     CREATE TABLE IF NOT EXISTS private_clips (
         uid BLOB PRIMARY KEY,
         expires_at INTEGER NOT NULL DEFAULT 0,
         local INTEGER NOT NULL DEFAULT 0
     );
     CREATE TABLE IF NOT EXISTS local_clips (
         uid BLOB PRIMARY KEY
     );
     CREATE TRIGGER IF NOT EXISTS local_gone AFTER DELETE ON history BEGIN
         DELETE FROM local_clips WHERE uid=old.uid;
     END;
     CREATE TRIGGER IF NOT EXISTS private_gone AFTER DELETE ON history BEGIN
         DELETE FROM private_clips WHERE uid=old.uid;
     END;
     CREATE TRIGGER IF NOT EXISTS history_gone AFTER DELETE ON history BEGIN
         INSERT OR IGNORE INTO tombstones(uid,hlc,local,kind,fingerprint,deleted_at)
         VALUES (old.uid,max(old.hlc,old.pin_hlc),1,old.kind,old.fingerprint,unixepoch());
         DELETE FROM changes WHERE uid=old.uid AND NOT EXISTS
             (SELECT 1 FROM tombstones WHERE uid=old.uid AND local=0);
         DELETE FROM file_jobs WHERE uid=old.uid;
     END;";

pub struct Summary {
    /// Private text (see `Clip::private`): `text` holds PRIVATE_MASK.
    pub private: bool,
    pub id: i32,
    pub kind: Kind,
    pub text: String,
    pub image_size: u64,
    pub pinned: bool,
    pub saved_at: i64,
    pub character_count: i64,
    pub image_header: Vec<u8>,
    pub fingerprint: String,
    pub uid: String,
    pub file_size: u64,
    pub file_ready: bool,
}

pub struct Store {
    pub(crate) connection: Connection,
}

impl Store {
    /// File path of the open history database.
    pub fn path(&self) -> Option<std::path::PathBuf> {
        self.connection.path().filter(|path| !path.is_empty()).map(std::path::PathBuf::from)
    }

    pub fn open(path: &Path) -> Result<Self> {
        restrict_database_files(path)?;
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(3))?;
        connection.execute_batch(PRAGMAS)?;
        let existing: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='history' AND type='table')",
            [],
            |row| row.get(0),
        )?;
        if existing {
            connection.execute_batch(COMMON)?;
            Self::upgrade(&mut connection)?;
        } else {
            connection.execute_batch(&history_table("history"))?;
            connection.execute_batch(COMMON)?;
            connection.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        connection.execute_batch(SYNC)?;
        // 0.9.1: the history order has an index, so a page of the history reads only
        // its own rows (and not every image) instead of sorting the whole table.
        // 0.9.3: the newest clip (checked on every capture) comes from its own index;
        // without it every row was read, and saved_at sits after the image in each row.
        // Private text indexed by 0.9.0 (edited, or copied again as private) leaves
        // the search index; the history_updated trigger updates FTS.
        connection.execute_batch(
            "CREATE INDEX IF NOT EXISTS history_order ON history(favorite DESC,saved_at DESC,id DESC);
             CREATE INDEX IF NOT EXISTS history_newest ON history(saved_at DESC,id DESC);
             UPDATE history SET search_text='' WHERE search_text<>''
                 AND uid IN (SELECT uid FROM private_clips);",
        )?;
        // Images are read automatically unless the person turned it off.
        connection.execute(
            "INSERT OR IGNORE INTO preferences(key,value) VALUES('auto-ocr','1')",
            [],
        )?;
        crate::sync::ensure_clock(&connection)?;
        restrict_database_files(path)?;
        Ok(Self { connection })
    }

    fn version(connection: &Connection) -> Result<i32> {
        Ok(connection.pragma_query_value(None, "user_version", |row| row.get(0))?)
    }

    fn upgrade(connection: &mut Connection) -> Result<()> {
        if Self::version(connection)? == 0 {
            Self::reclassify_legacy_text(connection)?;
        }
        if Self::version(connection)? < 2 {
            let transaction =
                connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let old_tags: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='history_tags' AND type='table')",
                [],
                |row| row.get(0),
            )?;
            if old_tags {
                // Keep previously protected clips out of automatic cleanup.
                transaction.execute_batch(
                    "UPDATE history SET favorite=1 WHERE id IN (SELECT item_id FROM history_tags);
                     DROP TABLE history_tags;",
                )?;
            }
            transaction.pragma_update(None, "user_version", 2)?;
            transaction.commit()?;
        }
        if Self::version(connection)? < 3 {
            connection.execute_batch("PRAGMA foreign_keys=OFF;")?;
            let result = Self::rebuild_for_sync(connection);
            connection.execute_batch("PRAGMA foreign_keys=ON;")?;
            result?;
        }
        Ok(())
    }

    /// Schema 3: permanent clip ids, clocks, file clips. Rows keep their ids so
    /// OCR text stays attached; clips that only differed by line endings or
    /// image encoding are merged.
    fn rebuild_for_sync(connection: &mut Connection) -> Result<()> {
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if Self::version(&transaction)? >= 3 {
            return Ok(());
        }
        transaction.execute_batch(&history_table("history_v3"))?;
        {
            let mut select = transaction.prepare(
                "SELECT kind,body,search_text,image,favorite,id,saved_at FROM history
                 ORDER BY saved_at,id",
            )?;
            let mut insert = transaction.prepare(
                "INSERT INTO history_v3(id,uid,kind,body,search_text,image,fingerprint,favorite,
                                        saved_at,hlc,pin_hlc,copied)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10,0)
                 ON CONFLICT(kind,fingerprint) DO UPDATE SET
                     favorite=max(favorite,excluded.favorite),
                     saved_at=max(saved_at,excluded.saved_at),
                     hlc=max(hlc,excluded.hlc), pin_hlc=max(pin_hlc,excluded.pin_hlc)",
            )?;
            let mut rows = select.query([])?;
            while let Some(row) = rows.next()? {
                let clip = read_clip(row)?;
                let (id, saved_at): (i64, i64) = (row.get(5)?, row.get(6)?);
                let fingerprint = clip.fingerprint();
                let uid = clip_uid(clip.kind, &fingerprint);
                insert.execute(params![
                    id,
                    &uid[..],
                    clip.kind.key(),
                    clip.body,
                    clip.search_text,
                    clip.image,
                    fingerprint.as_bytes(),
                    clip.favorite,
                    saved_at,
                    crate::sync::clock_from_seconds(saved_at),
                ])?;
            }
        }
        transaction.execute_batch(
            "DROP TABLE history;
             ALTER TABLE history_v3 RENAME TO history;
             DROP TABLE IF EXISTS sync_pending;
             DELETE FROM image_ocr_text WHERE image_id NOT IN (SELECT id FROM history);
             DELETE FROM image_ocr_jobs WHERE image_id NOT IN (SELECT id FROM history);",
        )?;
        // Dropping the old table removed its triggers.
        transaction.execute_batch(COMMON)?;
        transaction.execute_batch(
            "INSERT INTO history_fts(history_fts) VALUES('rebuild');
             INSERT INTO image_ocr_fts(image_ocr_fts) VALUES('rebuild');",
        )?;
        transaction.execute_batch(SYNC)?;
        transaction.execute(
            "INSERT OR IGNORE INTO changes(uid) SELECT uid FROM history ORDER BY saved_at,id",
            [],
        )?;
        transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        transaction.commit()?;
        Ok(())
    }

    /// Read-only connection for the preview threads: no migrations, small cache.
    pub fn open_readonly_preview(path: &Path) -> Result<Self> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.busy_timeout(std::time::Duration::from_secs(3))?;
        connection.execute_batch(
            "PRAGMA trusted_schema=OFF;
             PRAGMA temp_store=MEMORY;
             PRAGMA cache_size=-256;",
        )?;
        Ok(Self { connection })
    }

    /// Return freed page-cache memory to the allocator after large deletions.
    pub fn shrink_memory(&self) {
        let _ = self.connection.execute_batch("PRAGMA shrink_memory;");
    }

    fn reclassify_legacy_text(connection: &mut Connection) -> Result<()> {
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if transaction.pragma_query_value(None, "user_version", |row| row.get::<_, i32>(0))? == 0 {
            let mut last_id = 0;
            loop {
                let next = transaction
                    .prepare_cached(
                        "SELECT kind,body,search_text,image,favorite,id,saved_at FROM history
                         WHERE id>?1 AND (kind='html' OR (kind='text' AND instr(body,'<')>0))
                         ORDER BY id LIMIT 1",
                    )?
                    .query_row([last_id], |row| {
                        Ok((
                            read_clip(row)?,
                            row.get::<_, i64>(5)?,
                            row.get::<_, i64>(6)?,
                        ))
                    })
                    .optional()?;
                let Some((clip, id, saved_at)) = next else {
                    break;
                };
                last_id = id;
                let kind = clip.kind;
                let rich_text = kind == Kind::Html && clip.body != clip.search_text;
                let clip = clip.normalize();
                if clip.kind == kind && !rich_text {
                    continue;
                }
                let fingerprint = clip.fingerprint();
                let duplicate = transaction.execute(
                    "UPDATE history SET favorite=max(favorite,?1), saved_at=max(saved_at,?2)
                     WHERE kind=?3 AND fingerprint=?4 AND id<>?5",
                    params![
                        clip.favorite,
                        saved_at,
                        clip.kind.key(),
                        fingerprint.as_bytes(),
                        id
                    ],
                )?;
                if duplicate == 0 {
                    transaction.execute(
                        "UPDATE history SET kind=?1,body=?2,search_text=?3,fingerprint=?4 WHERE id=?5",
                        params![clip.kind.key(), clip.body, clip.search_text, fingerprint.as_bytes(), id],
                    )?;
                } else {
                    transaction.execute("DELETE FROM history WHERE id=?1", [id])?;
                }
            }
            transaction.pragma_update(None, "user_version", 1)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Adds a clip from the + button (images; files go through `files::add`).
    pub fn insert(&self, clip: &Clip) -> Result<bool> {
        // Validation and the fingerprint (which decodes an image) happen before the write
        // lock is taken, so a large image doesn't hold up sync and the UI.
        clip.validate()?;
        let fingerprint = clip.fingerprint();
        crate::sync::immediate(&self.connection, |c| Self::write(c, clip, &fingerprint, Origin::Add))
    }

    /// Records a clip seen on the clipboard. Copying an existing clip again moves
    /// it to the top on every device; clips FeatherClip itself just wrote to the
    /// clipboard (received from another device) are ignored.
    pub fn capture(&self, clip: &Clip) -> Result<bool> {
        clip.validate()?;
        let fingerprint = clip.fingerprint();
        crate::sync::immediate(&self.connection, |c| Self::write(c, clip, &fingerprint, Origin::Capture))
    }

    pub fn set_auto_ocr(&mut self, enabled: bool) -> Result<()> {
        let transaction = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        Self::write_value(&transaction, "auto-ocr", if enabled { "1" } else { "0" })?;
        if !enabled {
            transaction.execute("DELETE FROM image_ocr_jobs", [])?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn next_image_ocr_job(&self) -> Result<Option<i64>> {
        if !self.preference("auto-ocr", true) {
            return Ok(None);
        }
        Ok(self
            .connection
            .query_row(
                "SELECT id FROM image_ocr_jobs ORDER BY id LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn image_for_ocr(path: &Path, job: i64) -> Result<Option<Vec<u8>>> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.busy_timeout(std::time::Duration::from_secs(3))?;
        connection.execute_batch("PRAGMA trusted_schema=OFF;")?;
        Ok(connection
            .query_row(
                "SELECT h.image FROM image_ocr_jobs AS j JOIN history AS h ON h.id=j.image_id
             WHERE j.id=?1",
                [job],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn finish_image_ocr(&mut self, job: i64, text: &str) -> Result<bool> {
        let transaction = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let indexed = if text.is_empty() {
            false
        } else {
            transaction.execute(
                "INSERT INTO image_ocr_text(image_id,text)
                 SELECT image_id,?2 FROM image_ocr_jobs WHERE id=?1",
                params![job, text],
            )? > 0
        };
        transaction.execute("DELETE FROM image_ocr_jobs WHERE id=?1", [job])?;
        transaction.commit()?;
        Ok(indexed)
    }

    /// `clip` must be valid and `fingerprint` its fingerprint.
    fn write(connection: &Connection, clip: &Clip, fingerprint: &blake3::Hash, origin: Origin) -> Result<bool> {
        let private = clip.private && clip.kind != Kind::File && clip.kind != Kind::Image;
        // Private text is never searchable: keep it out of the search index.
        let search_text = if private { "" } else { clip.search_text.as_str() };
        let from_remote_desktop = clip.source == Source::RemoteDesktop;
        let existing: Option<(i64, Vec<u8>, i64, bool, bool, bool)> = connection
            .prepare_cached(
                "SELECT id,uid,received_at,
                        id=(SELECT id FROM history ORDER BY saved_at DESC,id DESC LIMIT 1),
                        EXISTS(SELECT 1 FROM local_clips l WHERE l.uid=history.uid),
                        EXISTS(SELECT 1 FROM private_clips p WHERE p.uid=history.uid)
                 FROM history WHERE kind=?1 AND fingerprint=?2",
            )?
            .query_row(params![clip.kind.key(), fingerprint.as_bytes()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?))
            })
            .optional()?;
        if let Some((id, mut uid, received_at, newest, local, was_private)) = existing {
            let echoed = clip.source != Source::Here;
            if private && !(echoed && was_private) {
                mark_private(connection, &uid, clip.keep, from_remote_desktop)?;
                // Text already in the history may have been indexed before it was private.
                connection
                    .prepare_cached("UPDATE history SET search_text='' WHERE id=?1 AND search_text<>''")?
                    .execute([id])?;
            }
            if echoed {
                return Ok(false);
            }
            let echo = crate::sync::now_ms() - received_at < ECHO_WINDOW_MS;
            if local && origin != Origin::Import {
                // Copied (or added) here as well: from now on an ordinary clip.
                uid = Self::share(connection, id, uid, clip.kind, fingerprint, private || was_private)?;
            } else if origin != Origin::Capture || clip.kind == Kind::Image || newest || echo {
                return Ok(false);
            }
            let clock = crate::sync::tick(connection)?;
            connection.execute(
                "UPDATE history SET saved_at=max(saved_at,unixepoch()),hlc=?2,copied=1 WHERE id=?1",
                params![id, clock],
            )?;
            crate::sync::log_change(connection, &uid, None)?;
            crate::sync::keep_local(connection, &uid)?;
            return Ok(true);
        }
        let mut uid = clip_uid(clip.kind, fingerprint);
        let taken: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM history WHERE uid=?1)",
            [&uid[..]],
            |row| row.get(0),
        )?;
        // Private text gets a random id too: one derived from the text is an unkeyed
        // hash of it (a short code is quickly recovered from it), and would stay in the
        // deletion record after the text expires. So does a clip from a remote desktop
        // session: a deletion peers still have to hear about may stand under the usual id.
        if taken || private || from_remote_desktop {
            // An edited clip kept the id derived from its original content.
            getrandom::fill(&mut uid)?;
        }
        let clock = crate::sync::tick(connection)?;
        connection.execute("DELETE FROM tombstones WHERE uid=?1", [&uid[..]])?;
        let file = clip.file.as_ref();
        connection.execute(
            "INSERT INTO history(uid,kind,body,search_text,image,fingerprint,favorite,hlc,pin_hlc,
                                 copied,file_size,file_path,file_ready)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8,?9,?10,?11,?12)",
            params![
                &uid[..],
                clip.kind.key(),
                clip.body,
                search_text,
                clip.image,
                fingerprint.as_bytes(),
                clip.favorite,
                clock,
                origin != Origin::Import && clip.kind != Kind::File,
                file.map(|file| file.size as i64),
                file.and_then(|file| file.path.as_deref()),
                file.is_some_and(|file| file.ready),
            ],
        )?;
        if private {
            mark_private(connection, &uid, clip.keep, from_remote_desktop)?;
        }
        if from_remote_desktop {
            connection.execute("INSERT INTO local_clips(uid) VALUES (?1)", [&uid[..]])?;
        }
        crate::sync::log_change(connection, &uid, None)?;
        crate::sync::keep_local(connection, &uid)?;
        Ok(true)
    }

    /// Makes a clip from a remote desktop session an ordinary one, under the id its content
    /// has on every device (private text keeps its random one). Returns the id.
    fn share(
        connection: &Connection,
        id: i64,
        uid: Vec<u8>,
        kind: Kind,
        fingerprint: &blake3::Hash,
        private: bool,
    ) -> Result<Vec<u8>> {
        connection.execute("DELETE FROM local_clips WHERE uid=?1", [&uid])?;
        let shared = clip_uid(kind, fingerprint);
        let taken: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM history WHERE uid=?1)",
            [&shared[..]],
            |row| row.get(0),
        )?;
        if taken || private {
            return Ok(uid);
        }
        connection.execute("DELETE FROM tombstones WHERE uid=?1", [&shared[..]])?;
        connection.execute("UPDATE history SET uid=?2 WHERE id=?1", params![id, &shared[..]])?;
        Ok(shared.to_vec())
    }

    /// Removes private clips whose time is up, on every device. Returns their text, so the
    /// app can also clear the clipboard if it still holds it.
    pub fn remove_expired(&self) -> Result<Vec<String>> {
        let expired: Vec<(i32, String)> = self
            .connection
            .prepare_cached(
                "SELECT h.id,h.body FROM history h JOIN private_clips p ON p.uid=h.uid
                 WHERE p.expires_at>0 AND p.expires_at<=unixepoch()",
            )?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        if expired.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<i32> = expired.iter().map(|(id, _)| *id).collect();
        self.remove_where(&ids, None)?;
        // secure_delete clears the database pages, but the write-ahead log still holds
        // the text until it is checkpointed and reset.
        let _ = self.connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        Ok(expired.into_iter().map(|(_, body)| body).collect())
    }

    /// Seconds until the next private clip expires, if any (for the app's timer).
    pub fn next_expiry(&self) -> Option<i64> {
        self.connection
            .query_row(
                "SELECT min(p.expires_at)-unixepoch() FROM private_clips p JOIN history h ON h.uid=p.uid
                 WHERE p.expires_at>0",
                [],
                |row| row.get::<_, Option<i64>>(0),
            )
            .ok()
            .flatten()
            .map(|seconds| seconds.max(0))
    }

    pub fn search(&self, query: &str, filter: Option<Kind>) -> Result<Vec<Summary>> {
        self.search_with_limit(query, filter, HISTORY_PAGE_SIZE)
    }

    pub fn search_with_limit(
        &self,
        query: &str,
        filter: Option<Kind>,
        limit: i64,
    ) -> Result<Vec<Summary>> {
        let words: Vec<_> = query
            .split_whitespace()
            .take(20)
            .map(|word| {
                format!(
                    "\"{}\"*",
                    word.chars()
                        .take(120)
                        .collect::<String>()
                        .replace('"', "\"\"")
                )
            })
            .collect();
        let match_query = (!words.is_empty()).then(|| words.join(" "));
        let sql = if match_query.is_some() {
            "SELECT h.id,h.kind,CASE WHEN h.kind='file' THEN h.body ELSE substr(h.search_text,1,500) END,
                    coalesce(length(h.image),0),h.favorite,h.saved_at,length(h.search_text),
                    coalesce(substr(h.image,1,24),X''),hex(h.fingerprint),lower(hex(h.uid)),
                    coalesce(h.file_size,0),h.file_ready,
                    EXISTS(SELECT 1 FROM private_clips p WHERE p.uid=h.uid)
             FROM history h WHERE (?1 IS NULL OR h.kind=?1) AND h.id IN (
                 SELECT rowid FROM history_fts WHERE history_fts MATCH ?2
                 UNION
                 SELECT rowid FROM image_ocr_fts
                 WHERE (?1 IS NULL OR ?1='image') AND image_ocr_fts MATCH ?2
             )
             ORDER BY h.favorite DESC,h.saved_at DESC,h.id DESC LIMIT ?3"
        } else {
            "SELECT id,kind,CASE WHEN kind='file' THEN body ELSE substr(search_text,1,500) END,
                    coalesce(length(image),0),favorite,saved_at,length(search_text),
                    coalesce(substr(image,1,24),X''),hex(fingerprint),lower(hex(uid)),
                    coalesce(file_size,0),file_ready,
                    EXISTS(SELECT 1 FROM private_clips p WHERE p.uid=history.uid)
             FROM history WHERE (?1 IS NULL OR kind=?1) AND ?2 IS NULL
             ORDER BY favorite DESC,saved_at DESC,id DESC LIMIT ?3"
        };
        let mut statement = self.connection.prepare_cached(sql)?;
        let rows =
            statement.query_map(params![filter.map(Kind::key), match_query, limit], |row| {
                let private: bool = row.get(12)?;
                Ok(Summary {
                    private,
                    id: row.get(0)?,
                    kind: kind_at(row, 1)?,
                    text: if private { PRIVATE_MASK.into() } else { row.get(2)? },
                    image_size: row.get::<_, i64>(3)? as u64,
                    pinned: row.get(4)?,
                    saved_at: row.get(5)?,
                    character_count: row.get(6)?,
                    image_header: row.get(7)?,
                    fingerprint: row.get(8)?,
                    uid: row.get(9)?,
                    file_size: row.get::<_, i64>(10)? as u64,
                    file_ready: row.get(11)?,
                })
            })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn preview_png(&self, id: i32, fingerprint: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .connection
            .query_row(
                "SELECT image FROM history WHERE id=?1 AND kind='image' AND hex(fingerprint)=?2",
                params![id, fingerprint],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn preview_url(&self, id: i32, fingerprint: &str) -> Result<Option<String>> {
        Ok(self
            .connection
            .query_row(
                // Never for private text: its address must not be fetched or shown.
                "SELECT body FROM history WHERE id=?1 AND kind='link' AND hex(fingerprint)=?2
                 AND NOT EXISTS(SELECT 1 FROM private_clips p WHERE p.uid=history.uid)",
                params![id, fingerprint],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn get(&self, id: i32) -> Result<Option<Clip>> {
        let clip = self
            .connection
            .query_row(
                &format!("SELECT {CLIP_COLUMNS} FROM history WHERE id=?1"),
                [id],
                read_stored_clip,
            )
            .optional()?;
        Ok(clip.map(|mut clip| {
            clip.private = self
                .connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM private_clips p JOIN history h ON h.uid=p.uid WHERE h.id=?1)",
                    [id],
                    |row| row.get(0),
                )
                .unwrap_or(false);
            if self.brought_by_remote_desktop(id) {
                clip.source = Source::RemoteDesktop;
            }
            clip
        }))
    }

    fn brought_by_remote_desktop(&self, id: i32) -> bool {
        self.connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM local_clips l JOIN history h ON h.uid=l.uid WHERE h.id=?1)",
                [id],
                |row| row.get(0),
            )
            .unwrap_or(false)
    }

    /// When a clip was saved (unix seconds).
    pub fn saved_at(&self, id: i32) -> Result<i64> {
        Ok(self.connection.query_row("SELECT saved_at FROM history WHERE id=?1", [id], |row| row.get(0))?)
    }

    pub fn get_by_uid(&self, uid: &[u8]) -> Result<Option<Clip>> {
        let clip = self
            .connection
            .query_row(
                &format!("SELECT {CLIP_COLUMNS} FROM history WHERE uid=?1"),
                [uid],
                read_stored_clip,
            )
            .optional()?;
        Ok(clip.map(|mut clip| {
            clip.private = self
                .connection
                .query_row("SELECT EXISTS(SELECT 1 FROM private_clips WHERE uid=?1)", [uid], |row| row.get(0))
                .unwrap_or(false);
            clip
        }))
    }

    pub fn edit(&self, id: i32, body: String) -> Result<()> {
        crate::sync::immediate(&self.connection, |connection| {
            let (original, uid) = connection.query_row(
                "SELECT kind,uid FROM history WHERE id=?1",
                [id],
                |row| Ok((kind_at(row, 0)?, row.get::<_, Vec<u8>>(1)?)),
            )?;
            let clip = match original {
                Kind::Text | Kind::Link | Kind::Html => Clip::text(body),
                Kind::Image | Kind::File => {
                    return Err("Only text clipboard entries can be edited".into());
                }
            };
            clip.validate()?;
            let fingerprint = clip.fingerprint();
            let duplicate: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM history WHERE kind=?1 AND fingerprint=?2 AND id<>?3)",
                params![clip.kind.key(), fingerprint.as_bytes(), id],
                |row| row.get(0),
            )?;
            if duplicate {
                return Err("The history already contains this text".into());
            }
            let private: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM private_clips WHERE uid=?1)",
                [&uid],
                |row| row.get(0),
            )?;
            // Private text stays out of the search index after an edit too.
            let search_text = if private { "" } else { clip.search_text.as_str() };
            let clock = crate::sync::tick(connection)?;
            connection.execute(
                "UPDATE history SET kind=?1,body=?2,search_text=?3,fingerprint=?4,hlc=?5,copied=0
                 WHERE id=?6",
                params![clip.kind.key(), clip.body, search_text, fingerprint.as_bytes(), clock, id],
            )?;
            crate::sync::log_change(connection, &uid, None)?;
            crate::sync::keep_local(connection, &uid)
        })
    }

    pub fn toggle_pin(&self, id: i32) -> Result<()> {
        crate::sync::immediate(&self.connection, |connection| {
            let clock = crate::sync::tick(connection)?;
            let uid: Option<Vec<u8>> = connection
                .query_row(
                    "UPDATE history SET favorite=NOT favorite,pin_hlc=?2 WHERE id=?1 RETURNING uid",
                    params![id, clock],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(uid) = uid {
                crate::sync::log_change(connection, &uid, None)?;
                crate::sync::keep_local(connection, &uid)?;
            }
            Ok(())
        })
    }

    /// Deletes a clip on every device. A file clip also deletes its saved file.
    pub fn remove(&self, id: i32) -> Result<()> {
        self.remove_where(&[id], None)
    }

    pub fn remove_many(&mut self, ids: &std::collections::HashSet<i32>) -> Result<()> {
        let ids: Vec<_> = ids.iter().copied().collect();
        self.remove_where(&ids, None)
    }

    pub fn remove_matching(&self, id: i32, fingerprint: &[u8; 32]) -> Result<()> {
        self.remove_where(&[id], Some(fingerprint))
    }

    fn remove_where(&self, ids: &[i32], fingerprint: Option<&[u8; 32]>) -> Result<()> {
        let files = crate::sync::immediate(&self.connection, |connection| {
            let mut files = Vec::new();
            for &id in ids {
                let row: Option<Vec<u8>> = connection
                    .query_row(
                        "SELECT uid FROM history WHERE id=?1 AND (?2 IS NULL OR fingerprint=?2)",
                        params![id, fingerprint.map(|value| &value[..])],
                        |row| row.get(0),
                    )
                    .optional()?;
                if let Some(uid) = row {
                    let clock = crate::sync::tick(connection)?;
                    files.extend(crate::sync::delete_clip(connection, &uid, clock, None)?);
                }
            }
            Ok(files)
        })?;
        crate::files::remove_saved(&files);
        Ok(())
    }

    pub fn totals(&self) -> Result<(i64, i64)> {
        Ok(self.connection.query_row(
            "SELECT count(*),coalesce(sum(length(cast(body AS blob))+coalesce(length(image),0)),0) FROM history",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub fn preference(&self, key: &str, fallback: bool) -> bool {
        self.value(key).map_or(fallback, |value| value == "1")
    }

    pub fn value(&self, key: &str) -> Option<String> {
        // Preferences are read on almost every UI action; reuse the statement.
        self.connection
            .prepare_cached("SELECT value FROM preferences WHERE key=?1")
            .ok()?
            .query_row([key], |row| row.get(0))
            .ok()
    }

    pub fn number(&self, key: &str, fallback: i64, min: i64, max: i64) -> i64 {
        self.value(key)
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(fallback)
            .clamp(min, max)
    }

    pub fn set_preference(&self, key: &str, value: bool) -> Result<()> {
        self.set_value(key, if value { "1" } else { "0" })
    }

    pub fn set_value(&self, key: &str, value: &str) -> Result<()> {
        Self::write_value(&self.connection, key, value)
    }

    fn write_value(connection: &Connection, key: &str, value: &str) -> Result<()> {
        connection.execute(
            "INSERT INTO preferences(key,value) VALUES (?1,?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            (key, value),
        )?;
        Ok(())
    }

    pub fn inherit_preferences(&mut self, settings: &crate::preferences::Portable) -> Result<bool> {
        let values = settings.validated();
        if values.is_empty() || self.preference("inherited-preferences", false) {
            return Ok(false);
        }
        let transaction = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for (key, value) in &values {
            Self::write_value(&transaction, key, value)?;
        }
        if values.get("auto-ocr").is_some_and(|enabled| enabled == "0") {
            transaction.execute("DELETE FROM image_ocr_jobs", [])?;
        }
        Self::write_value(&transaction, "inherited-preferences", "1")?;
        transaction.commit()?;
        Ok(true)
    }

    pub fn file_totals(&self) -> Result<(i64, i64)> {
        Ok(self.connection.query_row(
            "SELECT count(*),coalesce(sum(file_size),0) FROM history WHERE kind='file' AND file_ready=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub fn ocr_text(&self, id: i32) -> Result<Option<String>> {
        Ok(self
            .connection
            .query_row(
                "SELECT text FROM image_ocr_text WHERE image_id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Stores text recognised on demand ("Copy text") so the image is searchable.
    pub fn set_ocr_text(&self, id: i32, text: &str) -> Result<()> {
        crate::sync::immediate(&self.connection, |connection| {
            connection.execute("DELETE FROM image_ocr_text WHERE image_id=?1", [id])?;
            if !text.trim().is_empty() {
                connection.execute(
                    "INSERT INTO image_ocr_text(image_id,text)
                     SELECT id,?2 FROM history WHERE id=?1 AND kind='image'",
                    params![id, text],
                )?;
            }
            connection.execute("DELETE FROM image_ocr_jobs WHERE image_id=?1", [id])?;
            Ok(())
        })
    }

    /// Settings › Files › Remove synced files: frees space on this device only.
    /// Unpinned file clips and their saved files are removed here; other devices keep theirs.
    pub fn remove_local_files(&self) -> Result<usize> {
        let paths = crate::sync::immediate(&self.connection, |connection| {
            let paths: Vec<PathBuf> = connection
                .prepare(
                    "SELECT file_path FROM history
                     WHERE kind='file' AND favorite=0 AND file_ready=1 AND file_path IS NOT NULL",
                )?
                .query_map([], |row| row.get::<_, String>(0))?
                .map(|path| path.map(PathBuf::from))
                .collect::<rusqlite::Result<_>>()?;
            connection.execute("DELETE FROM history WHERE kind='file' AND favorite=0", [])?;
            Ok(paths)
        })?;
        crate::files::remove_saved(&paths);
        Ok(paths.len())
    }

    pub fn import(&mut self, path: &Path) -> Result<usize> {
        let file = File::open(path)?;
        if file.metadata()?.len() > MAX_BACKUP_BYTES {
            return Err("Backup exceeds the 128 MiB import limit".into());
        }
        let entries: Vec<Clip> = serde_json::from_reader(BufReader::new(file))?;
        // Check and fingerprint every clip (images are decoded) before taking the lock.
        let mut prepared = Vec::with_capacity(entries.len());
        for mut clip in entries {
            if clip.kind == Kind::File {
                // Backups hold no file contents.
                continue;
            }
            clip.file = None;
            let clip = clip.normalize();
            clip.validate()?;
            let fingerprint = clip.fingerprint();
            prepared.push((clip, fingerprint));
        }
        crate::sync::immediate(&self.connection, |connection| {
            let mut added = 0;
            for (clip, fingerprint) in &prepared {
                added += usize::from(Self::write(connection, clip, fingerprint, Origin::Import)?);
            }
            Ok(added)
        })
    }
}

fn kind_at(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<Kind> {
    let key: String = row.get(index)?;
    Kind::from_key(&key).ok_or(rusqlite::Error::InvalidQuery)
}

fn read_clip(row: &rusqlite::Row<'_>) -> rusqlite::Result<Clip> {
    Ok(Clip {
        private: false,
        keep: None,
        source: Source::Here,
        kind: kind_at(row, 0)?,
        body: row.get(1)?,
        search_text: row.get(2)?,
        image: row.get(3)?,
        favorite: row.get(4)?,
        file: None,
    })
}

pub(crate) const CLIP_COLUMNS: &str =
    "kind,body,search_text,image,favorite,fingerprint,file_size,file_path,file_ready";

pub(crate) fn read_stored_clip(row: &rusqlite::Row<'_>) -> rusqlite::Result<Clip> {
    let mut clip = read_clip(row)?;
    if clip.kind == Kind::File {
        let fingerprint: Vec<u8> = row.get(5)?;
        clip.file = Some(FileInfo {
            size: row.get::<_, Option<i64>>(6)?.unwrap_or_default() as u64,
            hash: fingerprint
                .try_into()
                .map_err(|_| rusqlite::Error::InvalidQuery)?,
            path: row.get(7)?,
            ready: row.get(8)?,
        });
    }
    Ok(clip)
}

fn restrict_database_files(path: &Path) -> std::io::Result<()> {
    if path == Path::new(":memory:") {
        return Ok(());
    }
        // Never open and close another descriptor for an existing SQLite file.
    // On Unix, closing it would release this process's SQLite locks on the file.
    match OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
    {
        Ok(file) => crate::private_fs::set_file_mode(&file, 0o600)?,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            crate::private_fs::set_mode(path, 0o600)?;
        }
        Err(error) => return Err(error),
    }
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut side_file = path.as_os_str().to_os_string();
        side_file.push(suffix);
        match crate::private_fs::set_mode(side_file, 0o600) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub fn data_path() -> Result<PathBuf> {
    use crate::private_fs::DirBuilderExt;
    let explicit = explicit_data_directory();
    let configured = if explicit.is_some() {
        None
    } else {
        crate::storage::directory_override()?
    };
    let directory = explicit
        .or(configured)
        .or_else(default_data_directory)
        .ok_or("Could not locate the user data directory")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&directory)?;
    if default_data_directory().as_deref() == Some(directory.as_path()) {
        let _ = crate::private_fs::set_mode(&directory, 0o700);
    }
    Ok(directory.join("history.sqlite3"))
}

pub fn explicit_data_directory() -> Option<PathBuf> {
    std::env::var_os("FEATHERCLIP_DATA_DIR").map(PathBuf::from)
}

/// macOS: ~/Library/Application Support/FeatherClip.
#[cfg(target_os = "macos")]
pub fn default_data_directory() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| home.join("Library/Application Support/FeatherClip"))
}

/// Windows: `%APPDATA%\FeatherClip` (the roaming profile folder, private to the user).
#[cfg(windows)]
pub fn default_data_directory() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join("FeatherClip"))
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn default_data_directory() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(|home| PathBuf::from(home).join("featherclip"))
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".local/share/featherclip"))
        })
}

/// "Screenshot 2026-11-26 10-41-03.png" in local time (colons are not allowed in file
/// names on every platform).
pub fn screenshot_name(unix_seconds: i64) -> String {
    let (year, month, day, hour, minute, second) = local_time(unix_seconds);
    format!("Screenshot {year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}.png")
}

#[cfg(unix)]
fn local_time(unix_seconds: i64) -> (i32, u32, u32, u32, u32, u32) {
    let time = unix_seconds as libc::time_t;
    // SAFETY: localtime_r writes only into the struct we pass.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&time, &mut parts) }.is_null() {
        return utc_time(unix_seconds);
    }
    (
        parts.tm_year + 1900,
        (parts.tm_mon + 1) as u32,
        parts.tm_mday as u32,
        parts.tm_hour as u32,
        parts.tm_min as u32,
        parts.tm_sec as u32,
    )
}

#[cfg(windows)]
fn local_time(unix_seconds: i64) -> (i32, u32, u32, u32, u32, u32) {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    // FILETIME counts 100 ns steps since 1601-01-01.
    let ticks = (unix_seconds + 11_644_473_600).max(0) as u64 * 10_000_000;
    let file_time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: both calls only write into the structs we pass.
    if unsafe { FileTimeToSystemTime(&file_time, &mut utc) } == 0
        || unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) } == 0
    {
        return utc_time(unix_seconds);
    }
    (
        i32::from(local.wYear),
        local.wMonth.into(),
        local.wDay.into(),
        local.wHour.into(),
        local.wMinute.into(),
        local.wSecond.into(),
    )
}

#[cfg(not(any(unix, windows)))]
fn local_time(unix_seconds: i64) -> (i32, u32, u32, u32, u32, u32) {
    utc_time(unix_seconds)
}

fn utc_time(unix_seconds: i64) -> (i32, u32, u32, u32, u32, u32) {
    let days = unix_seconds.div_euclid(86_400);
    let seconds = unix_seconds.rem_euclid(86_400) as u32;
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    (year, month, day, seconds / 3600, seconds / 60 % 60, seconds % 60)
}

pub fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Private text is hidden and never searchable, stays off other devices unless allowed,
    /// and is removed once its time is up.
    #[test]
    fn private_text_is_hidden_kept_local_and_expires() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::open(&root.path().join("history.sqlite3"))?;
        let queued = |store: &Store| -> i64 {
            store.connection.query_row("SELECT count(*) FROM changes", [], |row| row.get(0)).unwrap()
        };
        assert!(store.capture(&Clip::private_text("hunter2-secret".into(), None))?);
        let rows = store.search("", None)?;
        assert_eq!(rows.len(), 1);
        assert!(rows[0].private);
        assert_eq!(rows[0].text, PRIVATE_MASK);
        assert!(store.search("hunter2", None)?.is_empty());
        assert_eq!(store.get(rows[0].id)?.unwrap().body, "hunter2-secret");
        assert_eq!(queued(&store), 0, "not synced unless allowed");
        // Kept for a minute by default.
        let left = store.next_expiry().unwrap();
        assert!((55..=60).contains(&left), "{left}");

        store.set_preference(PRIVATE_SYNC, true)?;
        store.set_value(PRIVATE_KEEP, "0")?;
        assert!(store.capture(&Clip::private_text("correct horse".into(), None))?);
        assert_eq!(queued(&store), 1, "synced when allowed");
        // A one-time code keeps its own time.
        assert!(store.capture(&Clip::private_text("481516".into(), Some(600)))?);
        let expiring: i64 = store.connection.query_row(
            "SELECT count(*) FROM private_clips WHERE expires_at=0", [], |row| row.get(0))?;
        assert_eq!(expiring, 1, "only \"correct horse\" is kept until deleted");

        store.connection.execute("UPDATE private_clips SET expires_at=unixepoch()-1 WHERE expires_at>0", [])?;
        let mut removed = store.remove_expired()?;
        removed.sort();
        assert_eq!(removed, ["481516", "hunter2-secret"]);
        let left: Vec<String> = store.search("", None)?.into_iter().map(|row| row.text).collect();
        assert_eq!(left, [PRIVATE_MASK]);
        assert!(store.next_expiry().is_none());
        Ok(())
    }

    /// Deleting or expiring private text that never left this device must not queue a
    /// synced deletion: its fingerprint is an unkeyed hash of the text. A private clip
    /// received from a peer still syncs its deletion.
    #[test]
    fn local_private_text_leaves_only_a_local_tombstone() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::open(&root.path().join("history.sqlite3"))?;
        let count = |sql: &str| -> i64 { store.connection.query_row(sql, [], |row| row.get(0)).unwrap() };
        store.capture(&Clip::private_text("123456".into(), None))?;
        store.capture(&Clip::private_text("654321".into(), None))?;
        let ids: Vec<i32> = store.search("", None)?.into_iter().map(|row| row.id).collect();
        store.remove(ids[0])?;
        store.connection.execute("UPDATE private_clips SET expires_at=unixepoch()-1", [])?;
        assert_eq!(store.remove_expired()?.len(), 1);
        assert_eq!(count("SELECT count(*) FROM changes"), 0);
        assert_eq!(count("SELECT count(*) FROM tombstones WHERE local=1"), 2);
        assert_eq!(count("SELECT count(*) FROM tombstones WHERE local=0"), 0);
        // Nothing derived from the text stays behind: no fingerprint, and a random id.
        assert_eq!(count("SELECT count(*) FROM tombstones WHERE fingerprint<>zeroblob(32)"), 0);
        for code in ["123456", "654321"] {
            let derived = clip_uid(Kind::Text, &text_fingerprint(code));
            let found: i64 = store.connection.query_row(
                "SELECT count(*) FROM tombstones WHERE uid=?1", [&derived[..]], |row| row.get(0))?;
            assert_eq!(found, 0, "{code}");
        }

        // Received from a peer (local=2): the deletion syncs.
        store.capture(&Clip::text("from a peer".into()))?;
        store.connection.execute(
            "INSERT INTO private_clips(uid,expires_at,local) SELECT uid,0,2 FROM history", [])?;
        store.connection.execute("DELETE FROM changes", [])?;
        let id = store.search("", None)?[0].id;
        store.remove(id)?;
        assert_eq!(count("SELECT count(*) FROM changes"), 1);
        assert_eq!(count("SELECT count(*) FROM tombstones WHERE local=0"), 1);
        Ok(())
    }

    /// A clip a remote desktop session brought here is kept, searchable, and never queued for
    /// other devices, whatever is done with it here.
    #[test]
    fn remote_desktop_clips_stay_on_this_device() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("history.sqlite3");
        let store = Store::open(&path)?;
        let count = |sql: &str| -> i64 { store.connection.query_row(sql, [], |row| row.get(0)).unwrap() };
        let brought = |text: &str| Clip { source: Source::RemoteDesktop, ..Clip::text(text.into()) };
        assert!(store.capture(&brought("from the office"))?);
        assert!(!store.capture(&brought("from the office"))?, "already there");
        let row = &store.search("office", None)?[0];
        assert_eq!(store.get(row.id)?.unwrap().source, Source::RemoteDesktop);
        store.toggle_pin(row.id)?;
        assert_eq!(count("SELECT count(*) FROM changes"), 0, "pinned");
        store.edit(row.id, "from the office, edited".into())?;
        assert_eq!(count("SELECT count(*) FROM changes"), 0, "edited");
        drop(Store::open(&path)?);
        store.remove(row.id)?;
        assert_eq!(count("SELECT count(*) FROM changes"), 0, "deleted");
        assert_eq!(count("SELECT count(*) FROM tombstones WHERE local=0"), 0);
        assert_eq!(count("SELECT count(*) FROM local_clips"), 0);

        // Automatic cleanup that also deletes elsewhere has nothing to say about it either.
        store.capture(&brought("cleaned up"))?;
        store.set_preference(crate::storage::CLEANUP_EVERYWHERE, true)?;
        assert_eq!(crate::storage::clear_unpinned(&store)?, 1);
        assert_eq!(count("SELECT count(*) FROM changes"), 0, "cleaned up");
        assert_eq!(count("SELECT count(*) FROM tombstones WHERE local=0"), 0);
        Ok(())
    }

    /// An existing clip and its sync state are left alone, and a deletion that peers still
    /// have to hear about survives a remote desktop copy of the same content.
    #[test]
    fn remote_desktop_copies_leave_existing_clips_alone() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::open(&root.path().join("history.sqlite3"))?;
        let state = || -> Vec<(Vec<u8>, i64, i64)> {
            store
                .connection
                .prepare("SELECT h.uid,h.hlc,c.seq FROM history h JOIN changes c ON c.uid=h.uid ORDER BY h.id")
                .unwrap()
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        for text in ["first", "second"] {
            store.capture(&Clip::text(text.into()))?;
        }
        let before = state();
        for source in [Source::RemoteDesktop, Source::Handoff] {
            assert!(!store.capture(&Clip { source, ..Clip::text("first".into()) })?);
        }
        assert_eq!(state(), before);
        assert_eq!(store.search("", None)?[0].text, "second", "not moved to the top");

        // Private text stays private, and keeps its time.
        store.capture(&Clip::private_text("hunter2".into(), Some(600)))?;
        let expiry = store.next_expiry().unwrap();
        assert!(!store.capture(&Clip { source: Source::RemoteDesktop, ..Clip::text("hunter2".into()) })?);
        let echo = Clip { source: Source::Handoff, ..Clip::private_text("hunter2".into(), None) };
        assert!(!store.capture(&echo)?);
        assert!(store.search("", None)?.iter().any(|row| row.private));
        assert!(store.search("hunter2", None)?.is_empty());
        assert!(store.next_expiry().unwrap() > expiry - 5);

        let first = store.search("first", None)?[0].id;
        store.remove(first)?;
        let deletions = || -> i64 {
            store
                .connection
                .query_row(
                    "SELECT count(*) FROM tombstones t JOIN changes c ON c.uid=t.uid WHERE t.local=0",
                    [],
                    |row| row.get(0),
                )
                .unwrap()
        };
        assert_eq!(deletions(), 1);
        assert!(store.capture(&Clip { source: Source::RemoteDesktop, ..Clip::text("first".into()) })?);
        assert_eq!(deletions(), 1);
        Ok(())
    }

    /// Copying the same content here makes a remote desktop clip an ordinary one, even as
    /// the newest clip or an image; Universal Clipboard content is recorded and synced.
    #[test]
    fn a_normal_copy_makes_a_remote_desktop_clip_ordinary() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::open(&root.path().join("history.sqlite3"))?;
        let queued = || -> i64 {
            store.connection.query_row("SELECT count(*) FROM changes", [], |row| row.get(0)).unwrap()
        };
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 8, 7, 255])).write_to(&mut png, image::ImageFormat::Png)?;
        for (index, clip) in [Clip::text("both".into()), Clip::image(png.into_inner(), String::new())].into_iter().enumerate() {
            assert!(store.capture(&Clip { source: Source::RemoteDesktop, ..clip.clone() })?);
            assert_eq!(queued(), index as i64);
            assert!(store.capture(&clip)?);
            assert_eq!(queued(), index as i64 + 1);
            let uid: Vec<u8> = store.connection.query_row(
                "SELECT uid FROM history ORDER BY id DESC LIMIT 1", [], |row| row.get(0))?;
            assert_eq!(uid, clip_uid(clip.kind, &clip.fingerprint()), "the id other devices use");
            assert_eq!(store.get(store.search("", None)?[0].id)?.unwrap().source, Source::Here);
        }
        assert!(store.capture(&Clip { source: Source::Handoff, ..Clip::text("from the phone".into()) })?);
        assert_eq!(queued(), 3);

        // Copied again by an app that marks it private: private, and not synced.
        store.capture(&Clip { source: Source::RemoteDesktop, ..Clip::text("s3cret".into()) })?;
        assert!(store.capture(&Clip::private_text("s3cret".into(), None))?);
        assert_eq!(queued(), 3);
        assert!(store.search("s3cret", None)?.is_empty());
        Ok(())
    }

    /// A history from before `local_clips` existed opens with everything in place.
    #[test]
    fn older_histories_gain_the_local_clip_table() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("history.sqlite3");
        {
            let store = Store::open(&path)?;
            store.capture(&Clip::text("kept".into()))?;
            store.connection.execute_batch("DROP TRIGGER local_gone; DROP TABLE local_clips;")?;
        }
        let store = Store::open(&path)?;
        assert_eq!(store.search("", None)?.len(), 1);
        assert!(store.capture(&Clip { source: Source::RemoteDesktop, ..Clip::text("new".into()) })?);
        let queued: i64 = store.connection.query_row("SELECT count(*) FROM changes", [], |row| row.get(0))?;
        assert_eq!(queued, 1);
        Ok(())
    }

    /// Private text stays out of the search index when edited, when text already in the
    /// history is copied again as private, and after upgrading from 0.9.0.
    #[test]
    fn private_text_never_reaches_the_search_index() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("history.sqlite3");
        let indexed = |store: &Store, word: &str| -> i64 {
            store
                .connection
                .query_row("SELECT count(*) FROM history_fts WHERE history_fts MATCH ?1", [word], |row| row.get(0))
                .unwrap()
        };
        {
            let store = Store::open(&path)?;
            store.capture(&Clip::private_text("swordfish".into(), None))?;
            let id = store.search("", None)?[0].id;
            store.edit(id, "swordfish marlin".into())?;
            assert_eq!(indexed(&store, "marlin"), 0, "edit");
            assert!(store.get(id)?.unwrap().private);

            store.capture(&Clip::text("tuna sandwich".into()))?;
            assert_eq!(indexed(&store, "tuna"), 1);
            store.capture(&Clip::private_text("tuna sandwich".into(), None))?;
            assert_eq!(indexed(&store, "tuna"), 0, "copied again as private");

            // What 0.9.0 left behind.
            store.connection.execute(
                "UPDATE history SET search_text=body WHERE uid IN (SELECT uid FROM private_clips)", [])?;
            assert_eq!(indexed(&store, "marlin"), 1);
        }
        let store = Store::open(&path)?;
        assert_eq!(indexed(&store, "marlin") + indexed(&store, "tuna"), 0, "upgrade");
        Ok(())
    }

    /// The history page is read through the order index: no sort of the whole table,
    /// so not every image is read on each refresh.
    #[test]
    fn history_page_uses_the_order_index() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::open(&root.path().join("history.sqlite3"))?;
        let plan: Vec<String> = store
            .connection
            .prepare(
                "EXPLAIN QUERY PLAN SELECT id FROM history WHERE (?1 IS NULL OR kind=?1) AND ?2 IS NULL
                 ORDER BY favorite DESC,saved_at DESC,id DESC LIMIT 60",
            )?
            .query_map(params![Option::<String>::None, Option::<String>::None], |row| row.get::<_, String>(3))?
            .collect::<rusqlite::Result<_>>()?;
        let plan = plan.join("\n");
        assert!(plan.contains("history_order"), "{plan}");
        assert!(!plan.contains("TEMP B-TREE"), "{plan}");
        Ok(())
    }

    /// The newest-clip check on every capture reads one index entry, not every row.
    #[test]
    fn newest_clip_uses_its_index() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::open(&root.path().join("history.sqlite3"))?;
        let plan: Vec<String> = store
            .connection
            .prepare("EXPLAIN QUERY PLAN SELECT id FROM history ORDER BY saved_at DESC,id DESC LIMIT 1")?
            .query_map([], |row| row.get::<_, String>(3))?
            .collect::<rusqlite::Result<_>>()?;
        let plan = plan.join("\n");
        assert!(plan.contains("history_newest"), "{plan}");
        assert!(!plan.contains("TEMP B-TREE"), "{plan}");
        Ok(())
    }

    /// A few hundred bytes that claim 16384 × 16384 pixels (1 GiB as RGBA) must be refused
    /// from the header, before any pixel memory is allocated.
    #[test]
    fn refuses_images_whose_header_claims_too_many_pixels() {
        fn crc32(bytes: &[u8]) -> u32 {
            let mut crc = !0u32;
            for byte in bytes {
                crc ^= u32::from(*byte);
                for _ in 0..8 {
                    crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
                }
            }
            !crc
        }
        fn chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
            let mut out = (data.len() as u32).to_be_bytes().to_vec();
            let body = [kind, data].concat();
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc32(&body).to_be_bytes());
            out
        }
        let mut header = 16384u32.to_be_bytes().to_vec();
        header.extend_from_slice(&16384u32.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(chunk(b"IHDR", &header));
        png.extend(chunk(b"IDAT", &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]));
        png.extend(chunk(b"IEND", &[]));
        let started = std::time::Instant::now();
        let error = decode_clip_image(&png).expect_err("oversized image must be refused");
        assert!(matches!(error, image::ImageError::Limits(_)), "{error}");
        // Falls back to hashing the bytes instead of decoding.
        assert_eq!(image_fingerprint(&png), blake3::hash(&png));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn preview_connection_reads_while_the_main_store_writes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("history.sqlite3");
        let store = Store::open(&path)?;
        store.insert(&Clip::text("https://example.com/article".into()))?;
        let preview = Store::open_readonly_preview(&path)?;
        assert_eq!(preview.search("example", None)?.len(), 1);
        store.insert(&Clip::text("https://example.org/second".into()))?;
        assert_eq!(preview.search("example", None)?.len(), 2);
        assert!(preview.insert(&Clip::text("read only".into())).is_err());
        Ok(())
    }

    #[test]
    fn upgrades_protected_clips_to_pins() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("history.sqlite3");
        let store = Store::open(&path)?;
        store.insert(&Clip::text("Previously protected".into()))?;
        store.insert(&Clip::text("Ordinary clip".into()))?;
        let id = store.search("protected", None)?[0].id;
        store.connection.execute_batch(
            "CREATE TABLE history_tags(item_id INTEGER NOT NULL, tag TEXT NOT NULL);
             PRAGMA user_version=1;",
        )?;
        store
            .connection
            .execute("INSERT INTO history_tags VALUES (?1, 'fixture')", [id])?;
        drop(store);

        let store = Store::open(&path)?;
        let summary = store.search("", None)?;
        assert_eq!(summary[0].id, id);
        assert!(summary[0].pinned);
        assert!(!summary[1].pinned);
        assert!(!store.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='history_tags')",
            [],
            |row| row.get::<_, bool>(0),
        )?);
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn restricts_new_and_existing_database_files() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("history.sqlite3");
        let store = Store::open(&path)?;
        store.insert(&Clip::text("private clipboard item".into()))?;
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
        let wal = dir.path().join("history.sqlite3-wal");
        if wal.try_exists()? {
            assert_eq!(fs::metadata(&wal)?.permissions().mode() & 0o777, 0o600);
        }
        drop(store);
        crate::private_fs::set_mode(&path, 0o644)?;
        let _store = Store::open(&path)?;
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
        Ok(())
    }

    #[test]
    fn automatic_ocr_keeps_search_text_on_the_original_image() -> Result<()> {
        let mut store = Store::open(Path::new(":memory:"))?;
        let image = |byte| Clip {
            private: false,
            keep: None,
            source: Source::Here,
            kind: Kind::Image,
            body: String::new(),
            search_text: "PNG image".into(),
            image: Some(vec![byte]),
            favorite: false,
            file: None,
        };
        // On by default; turning it off drops queued jobs.
        assert!(store.preference("auto-ocr", false));
        store.set_auto_ocr(false)?;
        assert!(store.insert(&image(1))?);
        assert_eq!(store.next_image_ocr_job()?, None);
        store.set_auto_ocr(true)?;
        assert_eq!(store.next_image_ocr_job()?, None);
        assert!(store.insert(&image(2))?);
        assert!(!store.insert(&image(2))?);
        let job = store.next_image_ocr_job()?.unwrap();
        assert!(store.finish_image_ocr(job, "A distinctive heron")?);
        assert_eq!(store.next_image_ocr_job()?, None);

        let found = store.search("distinctive heron", Some(Kind::Image))?;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].text, "PNG image");
        assert_eq!(store.get(found[0].id)?.unwrap().image, Some(vec![2]));
        assert_eq!(store.search("", None)?.len(), 2);
        assert!(store.search("heron", Some(Kind::Text))?.is_empty());

        assert!(store.insert(&image(3))?);
        let canceled = store.next_image_ocr_job()?.unwrap();
        store.set_auto_ocr(false)?;
        store.set_auto_ocr(true)?;
        assert!(store.insert(&image(4))?);
        let resumed = store.next_image_ocr_job()?.unwrap();
        assert_ne!(resumed, canceled);
        assert!(!store.finish_image_ocr(canceled, "A discarded result")?);
        assert_eq!(store.next_image_ocr_job()?, Some(resumed));
        assert!(store.search("discarded", None)?.is_empty());
        assert!(!store.finish_image_ocr(resumed, "")?);
        assert_eq!(store.next_image_ocr_job()?, None);

        store.set_auto_ocr(false)?;
        assert_eq!(store.search("heron", None)?.len(), 1);
        store.remove(found[0].id)?;
        assert!(store.search("heron", None)?.is_empty());
        Ok(())
    }

    #[test]
    fn legacy_rich_text_converts_to_text_without_losing_favorites_or_search() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        store.insert(&Clip::text("A styled phrase".into())).unwrap();
        for (body, plain) in [
            ("<p>A styled phrase</p>", "A styled phrase"),
            (
                "<a href='https://example.com'>https://example.com</a>",
                "https://example.com",
            ),
            (
                "<span>&lt;main&gt;Code&lt;/main&gt;</span>",
                "<main>Code</main>",
            ),
        ] {
            store
                .insert(&Clip {
                    private: false,
                    keep: None,
                    source: Source::Here,
                    kind: Kind::Html,
                    body: body.into(),
                    search_text: plain.into(),
                    image: None,
                    favorite: true,
                    file: None,
                })
                .unwrap();
        }
        store
            .connection
            .pragma_update(None, "user_version", 0)
            .unwrap();
        Store::reclassify_legacy_text(&mut store.connection).unwrap();

        let text = store.search("styled", Some(Kind::Text)).unwrap();
        assert_eq!(text.len(), 1);
        assert!(text[0].pinned);
        assert_eq!(store.search("", Some(Kind::Link)).unwrap().len(), 1);
        let html = store.search("", Some(Kind::Html)).unwrap();
        assert_eq!(html.len(), 1);
        assert_eq!(
            store.get(html[0].id).unwrap().unwrap().body,
            "<main>Code</main>"
        );
        assert_eq!(Kind::for_text("Look at https://example.com/"), Kind::Text);
        assert_eq!(Kind::for_text("<String> means a generic type"), Kind::Text);
        assert_eq!(
            crate::clipboard_markup::visible_text("<p>A <b>styled</b> phrase</p>"),
            Some("A styled phrase".into())
        );
    }

    #[test]
    fn fts_index_updates_and_query_operators_are_literal() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        store
            .insert(&Clip::text("A distinctive phrase".into()))
            .unwrap();
        store
            .insert(&Clip::text("https://example.com".into()))
            .unwrap();
        let hits = store.search("distinc phr", Some(Kind::Text)).unwrap();
        assert_eq!(hits.len(), 1);
        store.edit(hits[0].id, "replacement text".into()).unwrap();
        assert!(store.search("distinc", None).unwrap().is_empty());
        assert!(store.search("\"OR:*", None).unwrap().is_empty());
        let edited = store.search("replace", None).unwrap();
        assert_eq!(edited.len(), 1);
        store.remove(edited[0].id).unwrap();
        assert!(store.search("replace", None).unwrap().is_empty());
        assert_eq!(store.search("", Some(Kind::Link)).unwrap().len(), 1);
    }

    #[test]
    fn upgrades_a_0_4_history_for_sync() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("history.sqlite3");
        {
            let connection = Connection::open(&path)?;
            connection.execute_batch(
                "CREATE TABLE history (
                     id INTEGER PRIMARY KEY,
                     kind TEXT NOT NULL CHECK(kind IN ('text','link','html','image')),
                     body TEXT NOT NULL, search_text TEXT NOT NULL, image BLOB,
                     fingerprint BLOB NOT NULL, favorite INTEGER NOT NULL DEFAULT 0,
                     saved_at INTEGER NOT NULL DEFAULT (unixepoch()), UNIQUE(kind,fingerprint));
                 CREATE TABLE sync_pending (peer TEXT, item_id INTEGER, attempted INTEGER);
                 INSERT INTO history(kind,body,search_text,fingerprint,favorite,saved_at)
                 VALUES ('text','one\r\ntwo','one\r\ntwo',X'01',1,100),
                        ('text','one\ntwo','one\ntwo',X'02',0,200),
                        ('link','https://example.com','https://example.com',X'03',0,300);
                 PRAGMA user_version=2;",
            )?;
        }
        let store = Store::open(&path)?;
        let all = store.search("", None)?;
        assert_eq!(all.len(), 2);
        assert!(all.iter().any(|clip| clip.text.starts_with("one") && clip.pinned));
        assert_eq!(store.search("two", None)?.len(), 1);
        assert_eq!(Store::version(&store.connection)?, SCHEMA_VERSION);
        let logged: i64 =
            store
                .connection
                .query_row("SELECT count(*) FROM changes", [], |row| row.get(0))?;
        assert_eq!(logged, 2);
        assert!(!store.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='sync_pending')",
            [],
            |row| row.get::<_, bool>(0),
        )?);
        // The rebuilt table accepts file clips.
        store.insert(&Clip {
            private: false,
            keep: None,
            source: Source::Here,
            kind: Kind::File,
            body: "report.pdf".into(),
            search_text: "report.pdf\nPDF document".into(),
            image: None,
            favorite: false,
            file: Some(FileInfo { size: 10, hash: [7; 32], path: None, ready: false }),
        })?;
        assert_eq!(store.search("report", Some(Kind::File))?.len(), 1);
        Ok(())
    }
}
