//! Sync v2: state-based, loop-free replication of the clip history.
//!
//! Every clip has a permanent 128-bit id (derived from its content, so the same
//! clip copied on two devices is one clip). Each change stamps the clip with a
//! hybrid logical clock; content and pin state carry separate clocks. A device
//! applies an incoming clip state only if it is strictly newer than what it has
//! (ties broken deterministically), and only applied states are forwarded. A
//! state therefore crosses each link at most once and the network goes quiet:
//! relaying through other devices can never create duplicate clips.
//!
//! Outgoing changes live in a compacted change log with one cursor per peer, so
//! devices that were offline catch up on everything they missed, and a newly
//! paired device receives the whole history.

use crate::{
    files,
    history::{
        Clip, FileInfo, Kind, MAX_IMAGE_BYTES, MAX_TEXT_BYTES, Result, Store,
    },
    peer_transport::Channel,
    private_fs::{DirBuilderExt, OpenOptionsExt},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_HEADER: usize = 4096;
const BATCH: i64 = 32;
/// Received clips older than this are not written to the clipboard (catch-up).
const CLIPBOARD_WINDOW_SECONDS: i64 = 120;
const TOMBSTONE_DAYS: i64 = 90;
pub const FILE_CHUNK: usize = 1024 * 1024;

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
}

pub(crate) fn clock_from_seconds(seconds: i64) -> i64 {
    seconds.max(0).saturating_mul(1000) << 16
}

/// Runs `body` in a write transaction taken up front, so concurrent connections
/// (UI, sync workers) wait for each other instead of failing mid-transaction.
pub(crate) fn immediate<T>(
    connection: &Connection,
    body: impl FnOnce(&Connection) -> Result<T>,
) -> Result<T> {
    connection.execute_batch("BEGIN IMMEDIATE")?;
    match body(connection) {
        Ok(value) => match connection.execute_batch("COMMIT") {
            Ok(()) => Ok(value),
            Err(error) => {
                let _ = connection.execute_batch("ROLLBACK");
                Err(error.into())
            }
        },
        Err(error) => {
            let _ = connection.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

pub(crate) fn ensure_clock(connection: &Connection) -> Result<()> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_clock WHERE id=1)",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        let mut node = [0; 16];
        getrandom::fill(&mut node)?;
        connection.execute(
            "INSERT OR IGNORE INTO sync_clock(id,node,clock)
             SELECT 1,?1,coalesce(max(max(hlc,pin_hlc)),0) FROM history",
            [&node[..]],
        )?;
    }
    Ok(())
}

/// Next local clock value: wall-clock milliseconds in the high bits, a counter
/// in the low 16, never below anything seen from other devices.
pub(crate) fn tick(connection: &Connection) -> Result<i64> {
    Ok(connection.query_row(
        "UPDATE sync_clock SET clock=max(clock+1,?1) WHERE id=1 RETURNING clock",
        [now_ms() << 16],
        |row| row.get(0),
    )?)
}

fn observe(connection: &Connection, remote: i64) -> Result<()> {
    connection.execute(
        "UPDATE sync_clock SET clock=max(clock,?1) WHERE id=1",
        [remote],
    )?;
    Ok(())
}

fn node(connection: &Connection) -> Result<Vec<u8>> {
    Ok(connection.query_row("SELECT node FROM sync_clock WHERE id=1", [], |row| {
        row.get(0)
    })?)
}

/// Queues the clip's current state for every peer except `origin` (the device
/// it came from).
/// Private clips that may not sync, and clips from a remote desktop session, stay out of
/// the change log.
pub(crate) fn keep_local(connection: &Connection, uid: &[u8]) -> Result<()> {
    connection
        .prepare_cached(
            "DELETE FROM changes WHERE uid=?1 AND (uid IN (SELECT uid FROM private_clips WHERE local<>0)
                                                   OR uid IN (SELECT uid FROM local_clips))",
        )?
        .execute([uid])?;
    Ok(())
}

/// A received clip that the sending device marked private stays private here, and is
/// not passed on (the sending device syncs it with its other devices itself).
/// `local=2` marks it as received: unlike private text that never left this device
/// (`local=1`), its deletion still syncs, since peers already hold the text.
fn received_private(connection: &Connection, uid: &[u8], header: &Header) -> Result<()> {
    if let Some(expires_at) = header.private {
        connection.execute(
            "INSERT OR REPLACE INTO private_clips(uid,expires_at,local) VALUES (?1,?2,2)",
            params![uid, expires_at.max(0)],
        )?;
        connection.execute("UPDATE history SET search_text='' WHERE uid=?1", [uid])?;
        connection.execute("DELETE FROM changes WHERE uid=?1", [uid])?;
    }
    Ok(())
}

/// A clip that is private here stays private when a peer updates it: the update's text
/// stays out of the search index, and private text that never left this device stays
/// out of the change log.
fn keep_private(connection: &Connection, uid: &[u8]) -> Result<()> {
    let private: bool = connection
        .prepare_cached("SELECT EXISTS(SELECT 1 FROM private_clips WHERE uid=?1)")?
        .query_row([uid], |row| row.get(0))?;
    if private {
        connection.execute("UPDATE history SET search_text='' WHERE uid=?1 AND search_text<>''", [uid])?;
        keep_local(connection, uid)?;
    }
    Ok(())
}

pub(crate) fn log_change(connection: &Connection, uid: &[u8], origin: Option<&str>) -> Result<()> {
    connection
        .prepare_cached("DELETE FROM changes WHERE uid=?1")?
        .execute([uid])?;
    connection
        .prepare_cached("INSERT INTO changes(uid,origin) VALUES (?1,?2)")?
        .execute(params![uid, origin])?;
    Ok(())
}

/// Deletes a clip everywhere: records a tombstone that is sent to all peers.
/// Private text that never left this device gets a local tombstone instead: its
/// fingerprint (an unkeyed hash of the text) must not reach other devices. So does a clip
/// from a remote desktop session, which no other device knows about.
/// Returns saved files that should be removed from disk once committed.
pub(crate) fn delete_clip(
    connection: &Connection,
    uid: &[u8],
    clock: i64,
    origin: Option<&str>,
) -> Result<Vec<PathBuf>> {
    let row: Option<(String, Vec<u8>, Option<String>, bool)> = connection
        .query_row(
            "SELECT kind,fingerprint,file_path,file_ready FROM history WHERE uid=?1",
            [uid],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((kind, fingerprint, path, ready)) = row else {
        return Ok(Vec::new());
    };
    // Read before the DELETE: the private_gone trigger removes the row.
    let local_only: bool = connection
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM private_clips WHERE uid=?1 AND local=1)
                 OR EXISTS(SELECT 1 FROM local_clips WHERE uid=?1)",
        )?
        .query_row([uid], |row| row.get(0))?;
    // A local tombstone is never sent and only needs the id: for private text, keep
    // no hash of it at all.
    let kept_fingerprint = if local_only { vec![0u8; 32] } else { fingerprint.clone() };
    connection.execute(
        "INSERT OR REPLACE INTO tombstones(uid,hlc,local,kind,fingerprint,deleted_at)
         VALUES (?1,?2,?3,?4,?5,unixepoch())",
        params![uid, clock, local_only, kind, kept_fingerprint],
    )?;
    connection.execute("DELETE FROM history WHERE uid=?1", [uid])?;
    if !local_only {
        log_change(connection, uid, origin)?;
    }
    let mut files = Vec::new();
    if kind == "file" {
        if let (Some(path), true) = (path, ready) {
            files.push(PathBuf::from(path));
        }
        if let Ok(fingerprint) = <[u8; 32]>::try_from(fingerprint.as_slice())
            && let Some(partial) = partial_path(connection, &fingerprint)
        {
            files.push(partial);
        }
    }
    Ok(files)
}

/// Forgets old deletions. Clips deleted longer ago than this cannot be revived
/// by a device that was offline the whole time; that device keeps its copy.
pub(crate) fn prune(connection: &Connection) -> Result<()> {
    immediate(connection, |connection| {
        connection.execute(
            "DELETE FROM changes WHERE uid IN (SELECT uid FROM tombstones WHERE deleted_at < unixepoch() - ?1)",
            [TOMBSTONE_DAYS * 86_400],
        )?;
        connection.execute(
            "DELETE FROM tombstones WHERE deleted_at < unixepoch() - ?1",
            [TOMBSTONE_DAYS * 86_400],
        )?;
        Ok(())
    })
}

pub(crate) fn forget_peer(connection: &Connection, peer: &str) -> Result<()> {
    connection.execute("DELETE FROM peer_state WHERE peer=?1", [peer])?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Wire format

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Header {
    uid: [u8; 16],
    /// Content clock (or deletion clock when `deleted`).
    hlc: i64,
    pin: i64,
    #[serde(default)]
    deleted: bool,
    kind: String,
    fp: [u8; 32],
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    saved_at: i64,
    #[serde(default)]
    copied: bool,
    #[serde(default)]
    file_size: Option<u64>,
    /// Private text (see `Clip::private`): when it expires (unix seconds, 0 = kept).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    private: Option<i64>,
}

impl Header {
    fn kind(&self) -> Option<Kind> {
        Kind::from_key(&self.kind)
    }

    fn valid(&self) -> bool {
        let Some(kind) = self.kind() else {
            return false;
        };
        self.hlc >= 0
            && self.pin >= 0
            && (self.deleted || (kind == Kind::File) == self.file_size.is_some())
            && self
                .file_size
                .is_none_or(|size| size <= crate::history::MAX_FILE_BYTES)
    }

    fn clock(&self) -> i64 {
        self.hlc.max(self.pin)
    }
}

struct Payload {
    body: String,
    search_text: String,
    image: Option<Vec<u8>>,
}

#[derive(Debug)]
struct Row {
    id: i64,
    uid: Vec<u8>,
    kind: String,
    fingerprint: Vec<u8>,
    hlc: i64,
    pin: i64,
    favorite: bool,
    file_ready: bool,
}

fn row_where(connection: &Connection, condition: &str, values: impl rusqlite::Params) -> Result<Option<Row>> {
    Ok(connection
        .prepare_cached(&format!(
            "SELECT id,uid,kind,fingerprint,hlc,pin_hlc,favorite,file_ready FROM history WHERE {condition}"
        ))?
        .query_row(values, |row| {
            Ok(Row {
                id: row.get(0)?,
                uid: row.get(1)?,
                kind: row.get(2)?,
                fingerprint: row.get(3)?,
                hlc: row.get(4)?,
                pin: row.get(5)?,
                favorite: row.get(6)?,
                file_ready: row.get(7)?,
            })
        })
        .optional()?)
}

#[derive(Debug)]
enum Plan {
    Skip,
    /// Update an existing row (found by id, or merged by content).
    Update {
        row: Row,
        content: bool,
        pin: bool,
        payload: bool,
        merge: bool,
    },
    Insert,
    Delete(Row),
    /// Remember a deletion for a clip this device does not have, and pass it on.
    Tombstone,
    /// File larger than this device accepts: remember the version, never fetch.
    Reject,
}

impl Plan {
    fn needs_payload(&self) -> bool {
        matches!(self, Self::Insert | Self::Update { payload: true, .. })
    }
}

fn plan(connection: &Connection, header: &Header) -> Result<Plan> {
    let by_uid = row_where(connection, "uid=?1", [&header.uid[..]])?;
    let tombstone: Option<(i64, bool)> = connection
        .prepare_cached("SELECT hlc,local FROM tombstones WHERE uid=?1")?
        .query_row([&header.uid[..]], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    if header.deleted {
        return Ok(match (by_uid, tombstone) {
            (Some(row), _) if header.hlc >= row.hlc.max(row.pin) => Plan::Delete(row),
            (Some(_), _) => Plan::Skip,
            (None, Some((clock, local)))
                if header.hlc > clock || (local && header.hlc >= clock) =>
            {
                Plan::Tombstone
            }
            (None, Some(_)) => Plan::Skip,
            (None, None) => Plan::Tombstone,
        });
    }
    if let Some(row) = by_uid {
        return Ok(compare(row, header, false));
    }
    if tombstone.is_some_and(|(clock, _)| clock >= header.clock()) {
        return Ok(Plan::Skip);
    }
    if let Some(row) = row_where(
        connection,
        "kind=?1 AND fingerprint=?2",
        params![header.kind, &header.fp[..]],
    )? {
        // The same content under another id (an edit elsewhere produced it):
        // every device keeps the smaller id, so they all converge.
        return Ok(if is_local(connection, &row.uid)? {
            adopt(row, header)
        } else if header.uid[..] < row.uid[..] {
            compare(row, header, true)
        } else {
            Plan::Skip
        });
    }
    if header
        .file_size
        .is_some_and(|size| size > files::limit_bytes(connection))
    {
        return Ok(Plan::Reject);
    }
    Ok(Plan::Insert)
}

/// Whether a remote desktop session brought this clip here (see `local_clips`).
fn is_local(connection: &Connection, uid: &[u8]) -> Result<bool> {
    Ok(connection
        .prepare_cached("SELECT EXISTS(SELECT 1 FROM local_clips WHERE uid=?1)")?
        .query_row([uid], |row| row.get(0))?)
}

/// A peer sends a clip that a remote desktop session had already brought here: the peer's
/// version counts, whatever this device's clocks say, except for a pin set here since.
fn adopt(row: Row, header: &Header) -> Plan {
    let pin = !(row.favorite && row.pin > header.pin);
    Plan::Update { row, content: true, pin, payload: false, merge: true }
}

fn compare(row: Row, header: &Header, merge: bool) -> Plan {
    let content = header.hlc > row.hlc || (header.hlc == row.hlc && header.fp[..] > row.fingerprint[..]);
    let pin = header.pin > row.pin
        || (header.pin == row.pin && header.favorite && !row.favorite);
    if !content && !pin && !merge {
        return Plan::Skip;
    }
    let payload = content && (header.fp[..] != row.fingerprint[..] || header.kind != row.kind);
    Plan::Update {
        row,
        content,
        pin,
        payload,
        merge,
    }
}

#[derive(Default)]
pub(crate) struct Applied {
    pub changed: bool,
    /// The sender has something to learn in return (a pin set here).
    pub for_sender: bool,
    /// Newest clip that should go to this device's clipboard: (saved_at, uid).
    pub clipboard: Option<(i64, Vec<u8>)>,
    pub files_queued: bool,
    pub removed: Vec<PathBuf>,
}

fn apply(
    connection: &Connection,
    header: &Header,
    payload: Option<Payload>,
    origin: &str,
    applied: &mut Applied,
) -> Result<()> {
    let kind = header.kind().ok_or("Unsupported clip type")?;
    // Contents are checked against their fingerprint (an image is decoded for that)
    // before the write lock is taken.
    let received = payload.map(|payload| received_clip(kind, header, payload)).transpose()?;
    immediate(connection, |connection| {
        observe(connection, header.clock())?;
        let plan = plan(connection, header)?;
        if plan.needs_payload() && received.is_none() {
            return Ok(());
        }
        let mut received = received;
        let uid = &header.uid[..];
        match plan {
            Plan::Skip => return Ok(()),
            Plan::Reject => {
                connection.execute(
                    "INSERT OR REPLACE INTO tombstones(uid,hlc,local,kind,fingerprint,deleted_at)
                     VALUES (?1,?2,1,?3,?4,unixepoch())",
                    params![uid, header.clock(), header.kind, &header.fp[..]],
                )?;
                return Ok(());
            }
            Plan::Tombstone => {
                connection.execute(
                    "INSERT OR REPLACE INTO tombstones(uid,hlc,local,kind,fingerprint,deleted_at)
                     VALUES (?1,?2,0,?3,?4,unixepoch())",
                    params![uid, header.hlc, header.kind, &header.fp[..]],
                )?;
                log_change(connection, uid, Some(origin))?;
            }
            Plan::Delete(row) => {
                applied
                    .removed
                    .extend(delete_clip(connection, &row.uid, header.hlc, Some(origin))?);
            }
            Plan::Insert => {
                let clip = received.take().ok_or("Missing clip contents")?;
                connection.execute("DELETE FROM tombstones WHERE uid=?1", [uid])?;
                connection.execute(
                    "INSERT INTO history(uid,kind,body,search_text,image,fingerprint,favorite,saved_at,
                                         hlc,pin_hlc,copied,received_at,file_size,file_ready)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,0)",
                    params![
                        uid,
                        header.kind,
                        clip.body,
                        clip.search_text,
                        clip.image,
                        &header.fp[..],
                        header.favorite,
                        header.saved_at,
                        header.hlc,
                        header.pin,
                        header.copied,
                        now_ms(),
                        header.file_size.map(|size| size as i64),
                    ],
                )?;
                finish_update(connection, uid, kind, false, origin, applied)?;
                received_private(connection, uid, header)?;
                if header.copied {
                    note_clipboard(applied, header);
                }
            }
            Plan::Update {
                row,
                content,
                pin,
                payload: needs_payload,
                merge,
            } => {
                let adopted = is_local(connection, &row.uid)?;
                connection.execute("DELETE FROM local_clips WHERE uid=?1", [&row.uid])?;
                if merge && row.uid[..] != *uid {
                    connection.execute(
                        "INSERT OR REPLACE INTO tombstones(uid,hlc,local,kind,fingerprint,deleted_at)
                         VALUES (?1,max(?2,?3),1,?4,?5,unixepoch())",
                        params![row.uid, row.hlc, row.pin, row.kind, row.fingerprint],
                    )?;
                    connection.execute("DELETE FROM changes WHERE uid=?1", [&row.uid])?;
                    connection.execute("DELETE FROM file_jobs WHERE uid=?1", [&row.uid])?;
                    connection.execute(
                        "UPDATE history SET uid=?2 WHERE id=?1",
                        params![row.id, uid],
                    )?;
                    // Private text keeps its privacy (and its expiry) under the new id.
                    connection.execute(
                        "UPDATE OR REPLACE private_clips SET uid=?2 WHERE uid=?1",
                        params![row.uid, uid],
                    )?;
                    connection.execute("DELETE FROM tombstones WHERE uid=?1", [uid])?;
                }
                let mut file_changed = false;
                let mut pinned_here = None;
                if content {
                    if needs_payload {
                        let clip = received.take().ok_or("Missing clip contents")?;
                        file_changed = kind == Kind::File;
                        // An edit elsewhere can end in text a remote desktop session
                        // brought here: one clip per content, and the brought clip's
                        // privacy (with its expiry) and newer pin move to it.
                        connection.execute(
                            "INSERT INTO private_clips(uid,expires_at,local)
                             SELECT ?4,p.expires_at,1
                             FROM history h JOIN local_clips l ON l.uid=h.uid JOIN private_clips p ON p.uid=h.uid
                             WHERE h.kind=?1 AND h.fingerprint=?2 AND h.id<>?3
                             ON CONFLICT(uid) DO UPDATE SET
                                 expires_at=CASE WHEN expires_at=0 THEN excluded.expires_at
                                                 WHEN excluded.expires_at=0 THEN expires_at
                                                 ELSE min(expires_at,excluded.expires_at) END,
                                 local=max(local,excluded.local)",
                            params![header.kind, &header.fp[..], row.id, uid],
                        )?;
                        pinned_here = connection
                            .query_row(
                                "DELETE FROM history WHERE kind=?1 AND fingerprint=?2 AND id<>?3
                                     AND uid IN (SELECT uid FROM local_clips)
                                 RETURNING favorite,pin_hlc",
                                params![header.kind, &header.fp[..], row.id],
                                |row| Ok((row.get::<_, bool>(0)?, row.get::<_, i64>(1)?)),
                            )
                            .optional()?
                            .filter(|(favorite, clock)| *favorite && *clock > header.pin && *clock > row.pin)
                            .map(|(_, clock)| clock);
                        connection.execute(
                            "UPDATE history SET kind=?2,body=?3,search_text=?4,image=?5,fingerprint=?6,
                                    file_size=?7,file_ready=CASE WHEN ?8 THEN 0 ELSE file_ready END,
                                    file_path=CASE WHEN ?8 THEN NULL ELSE file_path END
                             WHERE id=?1",
                            params![
                                row.id,
                                header.kind,
                                clip.body,
                                clip.search_text,
                                clip.image,
                                &header.fp[..],
                                header.file_size.map(|size| size as i64),
                                file_changed,
                            ],
                        )?;
                    }
                    connection.execute(
                        "UPDATE history SET saved_at=?2,hlc=?3,copied=?4,received_at=?5 WHERE id=?1",
                        params![row.id, header.saved_at, header.hlc, header.copied, now_ms()],
                    )?;
                    if header.copied {
                        note_clipboard(applied, header);
                    }
                }
                if pin {
                    connection.execute(
                        "UPDATE history SET favorite=?2,pin_hlc=?3 WHERE id=?1",
                        params![row.id, header.favorite, header.pin],
                    )?;
                }
                if let Some(clock) = pinned_here {
                    connection.execute(
                        "UPDATE history SET favorite=1,pin_hlc=?2 WHERE id=?1",
                        params![row.id, clock],
                    )?;
                }
                let pending_file = kind == Kind::File && (file_changed || !row.file_ready);
                finish_update(connection, uid, kind, !pending_file, origin, applied)?;
                if (adopted && !pin) || pinned_here.is_some() {
                    // The sender doesn't know this device's pin yet.
                    applied.for_sender = true;
                    log_change(connection, uid, None)?;
                }
                received_private(connection, uid, header)?;
                keep_private(connection, uid)?;
            }
        }
        applied.changed = true;
        Ok(())
    })
}

/// Logs the change for forwarding, or for a file without its contents yet,
/// queues the download; the change is forwarded once the file has arrived.
fn finish_update(
    connection: &Connection,
    uid: &[u8],
    kind: Kind,
    ready: bool,
    origin: &str,
    applied: &mut Applied,
) -> Result<()> {
    if kind == Kind::File && !ready {
        connection.execute(
            "INSERT INTO file_jobs(uid,peer) VALUES (?1,?2)
             ON CONFLICT(uid) DO UPDATE SET peer=excluded.peer,attempts=0,next_try=0",
            params![uid, origin],
        )?;
        applied.files_queued = true;
    } else {
        log_change(connection, uid, Some(origin))?;
    }
    Ok(())
}

fn note_clipboard(applied: &mut Applied, header: &Header) {
    let kind = header.kind();
    let recent = header.saved_at >= unix_seconds() - CLIPBOARD_WINDOW_SECONDS;
    if recent
        && kind != Some(Kind::File)
        && applied
            .clipboard
            .as_ref()
            .is_none_or(|(saved_at, _)| header.saved_at >= *saved_at)
    {
        applied.clipboard = Some((header.saved_at, header.uid.to_vec()));
    }
}

fn unix_seconds() -> i64 {
    now_ms() / 1000
}

fn received_clip(kind: Kind, header: &Header, payload: Payload) -> Result<Clip> {
    let clip = Clip {
        private: false,
        keep: None,
        source: crate::history::Source::Here,
        kind,
        body: payload.body,
        search_text: payload.search_text,
        image: payload.image,
        favorite: header.favorite,
        file: header.file_size.map(|size| FileInfo {
            size,
            hash: header.fp,
            path: None,
            ready: false,
        }),
    };
    clip.validate()?;
    if kind == Kind::File {
        if !files::valid_name(&clip.body) {
            return Err("Invalid file name".into());
        }
    } else if clip.fingerprint().as_bytes() != &header.fp {
        return Err("Clip contents do not match their fingerprint".into());
    }
    if crate::devices::is_pairing_code(&clip) {
        return Err("Pairing codes are never synced".into());
    }
    Ok(clip)
}

/// Builds the header to send for a change-log entry. `None`: nothing to send
/// (the clip is gone locally, or its file has not arrived yet). The contents are
/// read only when the peer asks for them ([`payload`]).
fn outgoing(connection: &Connection, uid: &[u8]) -> Result<Option<Header>> {
    let row = connection
        .prepare_cached(
            "SELECT kind,fingerprint,hlc,pin_hlc,favorite,saved_at,copied,file_size,file_ready,
                    (SELECT expires_at FROM private_clips p WHERE p.uid=history.uid),
                    coalesce((SELECT local FROM private_clips p WHERE p.uid=history.uid),0)
                        OR EXISTS(SELECT 1 FROM local_clips l WHERE l.uid=history.uid)
             FROM history WHERE uid=?1",
        )?
        .query_row([uid], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, bool>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, bool>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, bool>(8)?,
                row.get::<_, Option<i64>>(9)?,
                row.get::<_, bool>(10)?,
            ))
        })
        .optional()?;
    let uid: [u8; 16] = uid.try_into()?;
    if let Some((kind, fp, hlc, pin, favorite, saved_at, copied, file_size, ready, private, local)) = row {
        if (kind == "file" && !ready) || local {
            return Ok(None);
        }
        let header = Header {
            uid,
            hlc,
            pin,
            deleted: false,
            kind,
            fp: fp.as_slice().try_into()?,
            favorite,
            saved_at,
            copied,
            file_size: file_size.map(|size| size as u64),
            private,
        };
        return Ok(Some(header));
    }
    let tombstone: Option<(i64, String, Vec<u8>)> = connection
        .prepare_cached("SELECT hlc,kind,fingerprint FROM tombstones WHERE uid=?1 AND local=0")?
        .query_row([&uid[..]], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .optional()?;
    Ok(tombstone.map(|(hlc, kind, fp)| Header {
        uid,
        hlc,
        pin: 0,
        deleted: true,
        kind,
        fp: fp.as_slice().try_into().unwrap_or([0; 32]),
        favorite: false,
        saved_at: 0,
        copied: false,
        file_size: None,
        private: None,
    }))
}

/// The contents of a clip a peer asked for. If it changed since its header was sent,
/// this is the current contents: the peer rejects the fingerprint mismatch and the
/// edit's own change entry sends it again. If it is gone, the peer gets empty contents
/// it drops, and the deletion follows.
fn payload(connection: &Connection, uid: &[u8]) -> Result<Payload> {
    Ok(connection
        .prepare_cached("SELECT body,search_text,image FROM history WHERE uid=?1")?
        .query_row([uid], |row| {
            Ok(Payload { body: row.get(0)?, search_text: row.get(1)?, image: row.get(2)? })
        })
        .optional()?
        .unwrap_or(Payload { body: String::new(), search_text: String::new(), image: None }))
}

pub(crate) fn has_pending(connection: &Connection, peer: &str) -> Result<bool> {
    Ok(connection
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM changes WHERE seq>coalesce((SELECT acked FROM peer_state WHERE peer=?1),0)
                           AND (origin IS NULL OR origin<>?1))",
        )?
        .query_row([peer], |row| row.get(0))?)
}

/// Sends everything `peer` has not acknowledged yet over an open sync channel.
pub(crate) fn push(channel: &mut Channel, store: &Store, peer: &str) -> Result<usize> {
    let connection = &store.connection;
    channel.send(b"sync2")?;
    channel.send(&node(connection)?)?;
    let remote_node = channel.receive(16)?;
    let known: Option<(i64, Option<Vec<u8>>)> = connection
        .query_row(
            "SELECT acked,node FROM peer_state WHERE peer=?1",
            [peer],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let mut acked = match known {
        Some((acked, Some(node))) if node == remote_node => acked,
        // A new peer, or one whose history was reset: send everything.
        _ => {
            connection.execute(
                "INSERT INTO peer_state(peer,acked,node) VALUES (?1,0,?2)
                 ON CONFLICT(peer) DO UPDATE SET acked=0,node=excluded.node",
                params![peer, remote_node],
            )?;
            0
        }
    };
    let mut sent = 0;
    let save = |acked: i64| -> Result<()> {
        connection
            .prepare_cached("UPDATE peer_state SET acked=?2 WHERE peer=?1")?
            .execute(params![peer, acked])?;
        Ok(())
    };
    // The cursor is saved once per batch (and when the exchange stops), not once per
    // clip: a clip whose acknowledgement wasn't saved is only offered again and skipped.
    let mut saved = acked;
    let result = (|| -> Result<()> {
        loop {
            let batch: Vec<(i64, Vec<u8>, Option<String>)> = connection
                .prepare_cached("SELECT seq,uid,origin FROM changes WHERE seq>?1 ORDER BY seq LIMIT ?2")?
                .query_map(params![acked, BATCH], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            if batch.is_empty() {
                return Ok(());
            }
            for (seq, uid, origin) in batch {
                if origin.as_deref() != Some(peer)
                    && let Some(header) = outgoing(connection, &uid)?
                {
                    channel.send(&serde_json::to_vec(&header)?)?;
                    let answer = channel.receive(8)?;
                    match answer.as_slice() {
                        b"full" => {
                            if header.deleted {
                                return Err("Missing clip contents".into());
                            }
                            let payload = payload(connection, &uid)?;
                            channel.send(payload.body.as_bytes())?;
                            channel.keep_alive();
                            channel.send(payload.search_text.as_bytes())?;
                            channel.keep_alive();
                            channel.send(payload.image.as_deref().unwrap_or_default())?;
                            expect_ok(channel)?;
                            sent += 1;
                        }
                        b"meta" => {
                            expect_ok(channel)?;
                            sent += 1;
                        }
                        b"skip" => {}
                        _ => return Err("Unexpected sync answer".into()),
                    }
                    channel.keep_alive();
                }
                acked = seq;
            }
            save(acked)?;
            saved = acked;
        }
    })();
    if acked != saved {
        save(acked)?;
    }
    result?;
    channel.send(b"")?;
    Ok(sent)
}

fn expect_ok(channel: &mut Channel) -> Result<()> {
    if channel.receive(2)? != b"ok" {
        return Err("The other device did not confirm the clip".into());
    }
    Ok(())
}

/// Receives a peer's changes (the other side of [`push`]). Each clip is committed on
/// its own, so `applied` describes what was stored even when the connection breaks
/// part way: the caller handles it (refresh, forwarding, file cleanup) either way.
pub(crate) fn receive(channel: &mut Channel, store: &Store, peer: &str, applied: &mut Applied) -> Result<()> {
    let connection = &store.connection;
    let _remote_node = channel.receive(16)?;
    channel.send(&node(connection)?)?;
    loop {
        let raw = channel.receive(MAX_HEADER)?;
        if raw.is_empty() {
            break;
        }
        let header: Option<Header> = serde_json::from_slice(&raw)
            .ok()
            .filter(Header::valid);
        let Some(header) = header else {
            channel.send(b"skip")?;
            continue;
        };
        // Do not advance the persistent local clock on an implausible peer timestamp.
        // Disconnect without acknowledging so a corrected peer can retry the change.
        let latest_ms = now_ms().saturating_add(24 * 60 * 60 * 1000);
        if header.clock() >> 16 > latest_ms || header.saved_at > latest_ms / 1000 {
            return Err("The paired device clock is more than one day ahead".into());
        }
        let plan = plan(connection, &header)?;
        if let Plan::Skip = plan {
            channel.send(b"skip")?;
            continue;
        }
        let payload = if plan.needs_payload() {
            channel.send(b"full")?;
            let body = String::from_utf8(channel.receive(MAX_TEXT_BYTES)?);
            channel.keep_alive();
            let search_text = String::from_utf8(channel.receive(MAX_TEXT_BYTES)?);
            channel.keep_alive();
            let image = channel.receive(if header.kind == "image" { MAX_IMAGE_BYTES } else { 0 })?;
            match (body, search_text) {
                (Ok(body), Ok(search_text)) => Some(Payload {
                    body,
                    search_text,
                    image: (header.kind == "image").then_some(image),
                }),
                _ => None,
            }
        } else {
            channel.send(b"meta")?;
            None
        };
        if !plan.needs_payload() || payload.is_some() {
            match apply(connection, &header, payload, peer, applied) {
                Ok(()) => {}
                // A database problem: drop the connection so the sender retries.
                Err(error) if error.downcast_ref::<rusqlite::Error>().is_some() => {
                    return Err(error);
                }
                // Invalid contents: acknowledge and drop, or it would be resent forever.
                Err(_) => {}
            }
        }
        channel.send(b"ok")?;
        channel.keep_alive();
    }
    Ok(())
}

pub(crate) fn clipboard_clip(store: &Store, applied: &Applied) -> Option<Clip> {
    let (_, uid) = applied.clipboard.as_ref()?;
    store.get_by_uid(uid).ok().flatten()
}

// ---------------------------------------------------------------------------
// Files

#[derive(Serialize, Deserialize)]
struct FileRequest {
    fp: [u8; 32],
    offset: u64,
}

#[derive(Serialize, Deserialize)]
struct FileAnswer {
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    error: Option<String>,
}

fn partial_path(connection: &Connection, fingerprint: &[u8; 32]) -> Option<PathBuf> {
    let path = connection.path()?;
    if path.is_empty() {
        return None;
    }
    let mut name = String::with_capacity(72);
    for byte in fingerprint {
        name.push_str(&format!("{byte:02x}"));
    }
    name.push_str(".part");
    Some(Path::new(path).parent()?.join("partial").join(name))
}

/// Streams a saved file to a peer that asked for it.
pub(crate) fn serve_file(channel: &mut Channel, store: &Store) -> Result<()> {
    let request: FileRequest = serde_json::from_slice(&channel.receive(512)?)?;
    let found: Option<(String, i64)> = store
        .connection
        .query_row(
            "SELECT file_path,file_size FROM history
             WHERE kind='file' AND fingerprint=?1 AND file_ready=1 AND file_path IS NOT NULL",
            [&request.fp[..]],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let opened = found.and_then(|(path, size)| {
        let file = File::open(path).ok()?;
        (file.metadata().ok()?.len() == size as u64).then_some((file, size as u64))
    });
    let Some((mut file, size)) = opened else {
        let answer = FileAnswer {
            size: None,
            error: Some("missing".into()),
        };
        return channel.send(&serde_json::to_vec(&answer)?);
    };
    if request.offset > size {
        return Err("Invalid file offset".into());
    }
    let answer = FileAnswer {
        size: Some(size),
        error: None,
    };
    channel.send(&serde_json::to_vec(&answer)?)?;
    file.seek(SeekFrom::Start(request.offset))?;
    let mut remaining = size - request.offset;
    let mut buffer = vec![0; FILE_CHUNK];
    while remaining > 0 {
        let length = (remaining as usize).min(FILE_CHUNK);
        file.read_exact(&mut buffer[..length])?;
        channel.send(&buffer[..length])?;
        channel.keep_alive();
        remaining -= length as u64;
    }
    Ok(())
}

pub(crate) struct FileJob {
    pub uid: Vec<u8>,
    pub peer: String,
    attempts: i64,
}

pub(crate) fn next_file_job(store: &Store) -> Result<std::result::Result<FileJob, Option<Duration>>> {
    let now = unix_seconds();
    let job = store
        .connection
        .query_row(
            "SELECT uid,peer,attempts FROM file_jobs WHERE next_try<=?1 ORDER BY next_try LIMIT 1",
            [now],
            |row| {
                Ok(FileJob {
                    uid: row.get(0)?,
                    peer: row.get(1)?,
                    attempts: row.get(2)?,
                })
            },
        )
        .optional()?;
    if let Some(job) = job {
        return Ok(Ok(job));
    }
    let next: Option<i64> =
        store
            .connection
            .query_row("SELECT min(next_try) FROM file_jobs", [], |row| row.get(0))?;
    Ok(Err(next.map(|at| Duration::from_secs((at - now).max(1) as u64))))
}

pub(crate) fn postpone_file_job(store: &Store, job: &FileJob) -> Result<()> {
    let delay = (5i64 << job.attempts.min(7)).min(600);
    store.connection.execute(
        "UPDATE file_jobs SET attempts=attempts+1,next_try=?2 WHERE uid=?1",
        params![job.uid, unix_seconds() + delay],
    )?;
    Ok(())
}

/// Downloads (or resumes) a file from the peer that announced it. Returns
/// `Ok(true)` once the file is saved and its clip is forwarded to other peers.
pub(crate) fn fetch_file(
    store: &Store,
    job: &FileJob,
    source: &str,
    connect: impl FnOnce() -> Result<Channel>,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<bool> {
    let connection = &store.connection;
    let row: Option<(Vec<u8>, i64, String)> = connection
        .query_row(
            "SELECT fingerprint,file_size,body FROM history
             WHERE uid=?1 AND kind='file' AND file_ready=0",
            [&job.uid],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((fingerprint, size, name)) = row else {
        connection.execute("DELETE FROM file_jobs WHERE uid=?1", [&job.uid])?;
        return Ok(false);
    };
    let fingerprint: [u8; 32] = fingerprint.as_slice().try_into()?;
    let size = size as u64;
    let partial = partial_path(connection, &fingerprint).ok_or("No partial file location")?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(partial.parent().ok_or("Invalid partial path")?)?;
    let mut part = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(crate::private_fs::NO_FOLLOW)
        .read(true)
        .open(&partial)?;
    let mut offset = part.metadata()?.len();
    if offset > size {
        part.set_len(0)?;
        offset = 0;
    }
    if offset < size {
        let mut channel = connect()?;
        channel.send(b"file")?;
        channel.send(&serde_json::to_vec(&FileRequest {
            fp: fingerprint,
            offset,
        })?)?;
        let answer: FileAnswer = serde_json::from_slice(&channel.receive(512)?)?;
        if answer.size != Some(size) {
            return Err(answer
                .error
                .unwrap_or_else(|| "The other device has a different file".into())
                .into());
        }
        let mut last = Instant::now();
        while offset < size {
            let chunk = channel.receive(FILE_CHUNK)?;
            if chunk.is_empty() || offset + chunk.len() as u64 > size {
                return Err("Invalid file data".into());
            }
            part.write_all(&chunk)?;
            offset += chunk.len() as u64;
            channel.keep_alive();
            if last.elapsed() >= Duration::from_millis(250) {
                last = Instant::now();
                progress(offset, size);
            }
        }
        part.sync_all()?;
    }
    drop(part);
    progress(size, size);
    let folder = files::folder(store);
    fs::create_dir_all(&folder)?;
    // A hard link avoids copying the entire download when both folders share a filesystem.
    let linked = tempfile::Builder::new().make_in(&folder, |path| fs::hard_link(&partial, path));
    let (staged, (hash, actual)) = match linked {
        Ok(link) => (link.into_temp_path(), files::hash_and_copy(&partial, &mut std::io::sink(), size)?),
        Err(_) => {
            let mut copy = tempfile::NamedTempFile::new_in(&folder)?;
            let digest = files::hash_and_copy(&partial, &mut copy, size)?;
            copy.as_file().sync_all()?;
            (copy.into_temp_path(), digest)
        }
    };
    if actual != size || hash != fingerprint {
        let _ = fs::remove_file(&partial);
        return Err("The received file was damaged; downloading it again".into());
    }
    let destination = files::publish(staged, &folder, &name)?;
    let finished = immediate(connection, |connection| {
        let updated = connection.execute(
            "UPDATE history SET file_path=?2,file_ready=1 WHERE uid=?1 AND file_ready=0",
            params![job.uid, destination.to_string_lossy()],
        )?;
        connection.execute("DELETE FROM file_jobs WHERE uid=?1", [&job.uid])?;
        if updated > 0 {
            log_change(connection, &job.uid, Some(source))?;
        }
        Ok(updated > 0)
    });
    if !matches!(finished, Ok(true)) {
        let _ = fs::remove_file(&destination);
    }
    let finished = finished?;
    let _ = fs::remove_file(&partial);
    Ok(finished)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Clip, PRIVATE_MASK, Store};

    /// The same text arriving from a peer under a smaller id merges into the local row:
    /// if that row is private here, it must stay private, hidden and unsearchable.
    #[test]
    fn merging_a_private_clip_keeps_it_private() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::open(&root.path().join("history.sqlite3"))?;
        store.capture(&Clip::private_text("correct horse battery".into(), None))?;
        let local = store.search("", None)?;
        assert!(local[0].private);
        let row = row_where(&store.connection, "id=?1", [local[0].id])?.expect("row");
        let mut smaller = [0u8; 16];
        smaller[15] = 1;
        assert!(smaller[..] < row.uid[..]);
        let header = Header {
            uid: smaller,
            hlc: row.hlc + 1,
            pin: 0,
            deleted: false,
            kind: row.kind.clone(),
            fp: row.fingerprint.as_slice().try_into()?,
            favorite: false,
            saved_at: unix_seconds(),
            copied: false,
            file_size: None,
            private: None,
        };
        let payload = Payload {
            body: "correct horse battery".into(),
            search_text: "correct horse battery".into(),
            image: None,
        };
        let mut applied = Applied::default();
        apply(&store.connection, &header, Some(payload), "peer", &mut applied)?;
        let rows = store.search("", None)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].uid, hex_lower(&smaller));
        assert!(rows[0].private, "still private under the merged id");
        assert_eq!(rows[0].text, PRIVATE_MASK);
        assert!(store.search("horse", None)?.is_empty(), "not searchable");
        assert!(store.next_expiry().is_some(), "still expires");
        Ok(())
    }

    fn hex_lower(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}
