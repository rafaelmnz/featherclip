use crate::history::{Kind, MIB, Result, Store};
use rusqlite::params;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

const UNPINNED: &str = "favorite=0";

pub fn statistics(store: &Store, pinned: bool) -> Result<Vec<(Option<Kind>, i64, i64)>> {
    let mut statement = store.connection.prepare_cached(
        "SELECT kind,count(*),sum(length(cast(body AS blob))+coalesce(length(image),0))
         FROM history WHERE NOT ?1 OR favorite
         GROUP BY kind",
    )?;
    let mut counts = vec![(None, 0, 0)];
    let rows = statement.query_map([pinned], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (kind, count, size) = row?;
        counts[0].1 += count;
        counts[0].2 += size;
        counts.push((Kind::from_key(&kind), count, size));
    }
    for kind in [Kind::Text, Kind::Link, Kind::Html, Kind::Image, Kind::File] {
        if !counts.iter().any(|row| row.0 == Some(kind)) {
            counts.push((Some(kind), 0, 0));
        }
    }
    Ok(counts)
}

/// Settings › Storage › "Remove cleaned-up clips on other devices" (off by default):
/// cleanup then deletes clips everywhere instead of only here.
pub const CLEANUP_EVERYWHERE: &str = "cleanup-everywhere";

pub fn clear_unpinned(store: &Store) -> Result<usize> {
    crate::sync::immediate(&store.connection, |_| {
        if !store.preference(CLEANUP_EVERYWHERE, false) {
            return Ok(store.connection.execute("DELETE FROM history WHERE favorite=0", [])?);
        }
        let ids = select_ids(store, "SELECT id FROM history WHERE favorite=0", [])?;
        remove(store, &ids, true)
    })
}

pub fn cleanup(store: &Store) -> Result<usize> {
    let age = store.preference("cleanup-age", false);
    let size = store.preference("cleanup-size", false);
    if !age && !size {
        return Ok(0);
    }
    crate::sync::immediate(&store.connection, |_| cleanup_selected(store, age, size))
}

fn cleanup_selected(store: &Store, age: bool, size: bool) -> Result<usize> {
    let mut ids = Vec::new();
    if age {
        let days = store.number("keep-images-days", 7, 1, 365);
        ids.extend(select_ids(
            store,
            &format!("SELECT id FROM history WHERE {UNPINNED} AND kind='image' AND saved_at < unixepoch() - ?1"),
            params![days * 86_400],
        )?);
    }
    if size {
        let max_bytes = store.number("storage-limit", 2048, 64, 8192) * MIB;
        let free = store.number("storage-free", 20, 5, 90);
        let (_, used) = store.totals()?;
        if used > max_bytes {
            let bytes = used - max_bytes * (100 - free) / 100;
            ids.extend(select_ids(
                store,
                &format!(
                    "WITH sizes AS (
                       SELECT id, coalesce(sum(length(cast(body AS blob))+coalesce(length(image),0))
                           OVER(ORDER BY saved_at,id ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING),0) AS freed
                       FROM history WHERE {UNPINNED}
                     ) SELECT id FROM sizes WHERE freed < ?1"
                ),
                params![bytes],
            )?);
        }
    }
    ids.sort_unstable();
    ids.dedup();
    remove(store, &ids, store.preference(CLEANUP_EVERYWHERE, false))
}

fn select_ids(store: &Store, sql: &str, params: impl rusqlite::Params) -> Result<Vec<i32>> {
    let mut statement = store.connection.prepare(sql)?;
    let ids = statement.query_map(params, |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// Removes cleaned-up clips: only here (a local tombstone keeps the same version from
/// coming back), or on every device when the user chose so. File clips always stay a local
/// cleanup, so a cleanup never deletes saved files on other devices.
fn remove(store: &Store, ids: &[i32], everywhere: bool) -> Result<usize> {
    use rusqlite::OptionalExtension;
    let db = &store.connection;
    let mut local = db.prepare_cached("DELETE FROM history WHERE id=?1 AND favorite=0")?;
    let mut synced = db.prepare_cached("SELECT uid FROM history WHERE id=?1 AND favorite=0 AND kind<>'file'")?;
    let mut removed = 0;
    for id in ids {
        if everywhere && let Some(uid) = synced.query_row([id], |row| row.get::<_, Vec<u8>>(0)).optional()? {
            crate::sync::delete_clip(db, &uid, crate::sync::tick(db)?, None)?;
            removed += 1;
        } else {
            removed += local.execute([id])?;
        }
    }
    Ok(removed)
}

/// macOS keeps the storage-folder pointer in the default data folder (Application Support).
#[cfg(target_os = "macos")]
pub fn config_directory() -> Option<PathBuf> {
    crate::history::default_data_directory()
}

#[cfg(not(target_os = "macos"))]
pub fn config_directory() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|home| home.join(".config"))
        })
        .map(|root| root.join("featherclip"))
}

fn pointer(file: &str) -> Option<PathBuf> {
    config_directory().map(|directory| directory.join(file))
}

fn read_directory(file: &str) -> Result<Option<PathBuf>> {
    let Some(path) = pointer(file) else {
        return Ok(None);
    };
    match fs::read_to_string(path) {
        Ok(value) if Path::new(&value).is_absolute() => Ok(Some(PathBuf::from(value))),
        Ok(_) => Err("Saved storage directory is invalid".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub fn directory_override() -> Result<Option<PathBuf>> {
    read_directory("storage-directory")
}

fn write_pointer(file: &str, directory: &Path) -> Result<()> {
    let pointer =
        pointer(file).ok_or("Could not locate the FeatherClip configuration directory")?;
    let directory = directory
        .to_str()
        .ok_or("Choose a directory with a UTF-8 path")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(pointer.parent().ok_or("Missing configuration directory")?)?;
    let parent = pointer.parent().ok_or("Missing configuration directory")?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    temporary.write_all(directory.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist(pointer)?;
    Ok(())
}

pub fn schedule_directory(path: &Path, current: &Path) -> Result<bool> {
    if crate::history::explicit_data_directory().is_some() {
        return Err("The current data directory is set by FEATHERCLIP_DATA_DIR.".into());
    }
    if !path.is_absolute() {
        return Err("Enter an absolute directory path.".into());
    }
    let directory = fs::canonicalize(path)?;
    if !directory.is_dir() {
        return Err("Choose an existing directory.".into());
    }
    if directory == current.canonicalize()? {
        if let Some(pending) = pointer("pending-directory")
            && pending.exists()
        {
            fs::remove_file(pending)?;
        }
        return Ok(false);
    }
    for name in ["history.sqlite3", "peers.json"] {
        if directory.join(name).exists() {
            return Err("Choose a directory without an existing FeatherClip profile.".into());
        }
    }
    write_pointer("pending-directory", &directory)?;
    Ok(true)
}

pub fn apply_pending_directory() -> Result<()> {
    if crate::history::explicit_data_directory().is_some() {
        return Ok(());
    }
    let Some(pending) = pointer("pending-directory").filter(|path| path.exists()) else {
        return Ok(());
    };
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(pending.with_file_name("storage-directory.lock"))?;
    lock.lock()?;
    let Some(directory) = read_directory("pending-directory")? else {
        return Ok(());
    };
    let current = crate::history::data_path()?;
    if current.parent() == Some(directory.as_path()) {
        fs::remove_file(pending)?;
        return Ok(());
    }
    let output = directory.join("history.sqlite3");
    let peers = directory.join("peers.json");
    if output.exists() || peers.exists() {
        return Err("The new storage directory already contains FeatherClip data.".into());
    }
    let temporary = directory.join(format!(".featherclip-migrate-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&temporary)?;
    let result = (|| -> Result<()> {
        let snapshot = temporary.join("history.sqlite3");
        let connection = rusqlite::Connection::open(&current)?;
        connection.execute(
            "VACUUM INTO ?1",
            [snapshot.to_str().ok_or("Invalid database path")?],
        )?;
        fs::set_permissions(&snapshot, fs::Permissions::from_mode(0o600))?;
        let source_peers = current.with_file_name("peers.json");
        let copied_peers = temporary.join("peers.json");
        if source_peers.exists() {
            fs::copy(&source_peers, &copied_peers)?;
            fs::set_permissions(&copied_peers, fs::Permissions::from_mode(0o600))?;
        }
        fs::hard_link(&snapshot, &output)?;
        let switched = (|| -> Result<()> {
            if copied_peers.exists() {
                fs::hard_link(copied_peers, &peers)?;
            }
            if let Err(error) = write_pointer("storage-directory", &directory) {
                let _ = fs::remove_file(&peers);
                return Err(error);
            }
            Ok(())
        })();
        if let Err(error) = switched {
            let _ = fs::remove_file(output);
            return Err(error);
        }
        let _ = fs::remove_file(pending);
        Ok(())
    })();
    let _ = fs::remove_dir_all(temporary);
    result
}

pub fn format_size(bytes: i64) -> String {
    if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Clip;

    #[test]
    fn cleanup_deletes_everywhere_only_when_chosen() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(&dir.path().join("h.sqlite3"))?;
        store.capture(&Clip::text("local only".into()))?;
        assert_eq!(clear_unpinned(&store)?, 1);
        let local: i64 = store.connection.query_row("SELECT count(*) FROM tombstones WHERE local=1", [], |r| r.get(0))?;
        assert_eq!(local, 1);
        store.set_preference(CLEANUP_EVERYWHERE, true)?;
        store.capture(&Clip::text("everywhere".into()))?;
        assert_eq!(clear_unpinned(&store)?, 1);
        let synced: i64 = store.connection.query_row("SELECT count(*) FROM tombstones WHERE local=0", [], |r| r.get(0))?;
        assert_eq!(synced, 1, "a synced tombstone goes to the other devices");
        Ok(())
    }

    #[test]
    fn cleanup_keeps_file_deletions_local_and_pins_intact() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(&dir.path().join("history.sqlite3"))?;
        crate::files::set_folder(&store, dir.path())?;
        let path = dir.path().join("keep-on-disk.txt");
        fs::write(&path, "keep")?;
        crate::files::add(&store, &path, None)?;
        store.capture(&Clip::text("pinned".into()))?;
        store.toggle_pin(store.search("pinned", None)?[0].id)?;
        store.set_preference(CLEANUP_EVERYWHERE, true)?;
        assert_eq!(clear_unpinned(&store)?, 1);
        assert!(path.is_file());
        assert_eq!(store.search("", None)?.len(), 1);
        let local: bool = store.connection.query_row(
            "SELECT local FROM tombstones WHERE kind='file'", [], |r| r.get(0)
        )?;
        assert!(local);
        Ok(())
    }

    #[test]
    fn pins_sort_first_and_preserve_clip_order_and_cleanup_protection() -> Result<()> {
        let store = Store::open(Path::new(":memory:"))?;
        for name in ["Older clip", "Middle clip", "Newest clip"] {
            store.insert(&Clip::text(name.into()))?;
        }
        let order = || -> Result<Vec<String>> {
            Ok(store
                .search("", None)?
                .into_iter()
                .map(|row| row.text)
                .collect())
        };
        let original = order()?;
        let middle = store.search("Middle", None)?[0].id;
        store.toggle_pin(middle)?;
        assert_eq!(order()?, ["Middle clip", "Newest clip", "Older clip"]);
        store.toggle_pin(middle)?;
        assert_eq!(order()?, original);
        store.toggle_pin(middle)?;
        assert_eq!(statistics(&store, true)?[0].1, 1);
        assert_eq!(clear_unpinned(&store)?, 2);
        assert_eq!(order()?, ["Middle clip"]);
        Ok(())
    }
}
