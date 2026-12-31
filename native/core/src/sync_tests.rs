//! Multi-device sync tests: real device services on localhost, paired with codes.
//! Each node simulates a clipboard watcher that re-captures every clip written
//! to its clipboard, which is how echo loops would start on a real device.

use crate::{
    devices::{Devices, Event, Options, Request},
    files,
    history::{Clip, Kind, Result, Source, Store},
};
use std::{
    fs,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};

struct Node {
    dir: PathBuf,
    name: String,
    port: u16,
    devices: Option<Devices>,
    store: Store,
    codes: Receiver<String>,
    links: Receiver<()>,
    pairs: Receiver<std::result::Result<String, String>>,
    clipboard: Arc<Mutex<Vec<String>>>,
}

fn unused_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

impl Node {
    fn new(root: &Path, name: &str) -> Result<Self> {
        let dir = root.join(name);
        fs::create_dir_all(&dir)?;
        let store = Store::open(&dir.join("history.sqlite3"))?;
        store.set_value("files-folder", dir.join("files").to_str().unwrap())?;
        let (_, codes) = mpsc::channel();
        let (_, links) = mpsc::channel();
        let (_, pairs) = mpsc::channel();
        let mut node = Self {
            dir,
            name: name.into(),
            port: unused_port(),
            devices: None,
            store,
            codes,
            links,
            pairs,
            clipboard: Arc::default(),
        };
        node.start()?;
        Ok(node)
    }

    fn start(&mut self) -> Result<()> {
        let (code_tx, codes) = mpsc::channel();
        let (link_tx, links) = mpsc::channel();
        let (pair_tx, pairs) = mpsc::channel();
        self.codes = codes;
        self.links = links;
        self.pairs = pairs;
        let clipboard = self.clipboard.clone();
        let history = self.dir.join("history.sqlite3");
        let options = Options::from_store(&self.store);
        let mut last_error = None;
        for _ in 0..40 {
            let (code_tx, link_tx, pair_tx, clipboard, history) = (
                code_tx.clone(),
                link_tx.clone(),
                pair_tx.clone(),
                clipboard.clone(),
                history.clone(),
            );
            match Devices::start(
                &self.dir.join("devices.json"),
                &self.name,
                self.port,
                options.clone(),
                move |event| match event {
                    Event::PairingCode { code, .. } => {
                        let _ = code_tx.send(code);
                        let _ = link_tx.send(());
                    }
                    Event::AskAllow(Some(_)) => {
                        let _ = link_tx.send(());
                    }
                    Event::PairResult(result) => {
                        let _ = pair_tx.send(result.map(|device| device.name));
                    }
                    Event::Clipboard(clip) => {
                        clipboard.lock().unwrap().push(clip.body.clone());
                        // The platform clipboard watcher sees what was written. (The app
                        // writes it marked, so private text isn't recorded as private anew.)
                        if !clip.private && let Ok(store) = Store::open(&history) {
                            let _ = store.capture(&clip);
                        }
                    }
                    _ => {}
                },
            ) {
                Ok(devices) => {
                    self.devices = Some(devices);
                    return Ok(());
                }
                Err(error) => {
                    last_error = Some(error);
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
        Err(last_error.unwrap())
    }

    fn stop(&mut self) {
        self.devices.take();
    }

    fn devices(&self) -> &Devices {
        self.devices.as_ref().unwrap()
    }

    fn copy(&self, text: &str) -> Result<()> {
        self.store.capture(&Clip::text(text.into()))?;
        if let Some(devices) = &self.devices {
            devices.changed();
        }
        Ok(())
    }

    fn texts(&self) -> Vec<String> {
        let mut texts: Vec<String> = self
            .store
            .search_with_limit("", None, 1000)
            .unwrap()
            .into_iter()
            .map(|summary| summary.text)
            .collect();
        texts.sort();
        texts
    }

    fn id_of(&self, text: &str) -> i32 {
        self.store
            .search_with_limit("", None, 1000)
            .unwrap()
            .into_iter()
            .find(|summary| summary.text == text)
            .unwrap_or_else(|| panic!("{} has no clip {text:?}", self.name))
            .id
    }

    fn pinned(&self, text: &str) -> bool {
        self.store
            .search_with_limit("", None, 1000)
            .unwrap()
            .into_iter()
            .any(|summary| summary.text == text && summary.pinned)
    }

    fn quiet_state(&self) -> (i64, i64, bool) {
        let connection = &self.store.connection;
        let seq: i64 = connection
            .query_row("SELECT coalesce(max(seq),0) FROM changes", [], |row| row.get(0))
            .unwrap();
        let clocks: i64 = connection
            .query_row(
                "SELECT coalesce(sum(hlc % 1000003 + pin_hlc % 1000003),0) FROM history",
                [],
                |row| row.get(0),
            )
            .unwrap();
        // Every paired device, including ones not contacted yet.
        let profile: serde_json::Value =
            serde_json::from_slice(&fs::read(self.dir.join("devices.json")).unwrap()).unwrap();
        let peers: Vec<String> = profile["peers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|peer| {
                peer["identity"]["public"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|byte| format!("{:02x}", byte.as_u64().unwrap()))
                    .collect()
            })
            .collect();
        let pending = peers
            .iter()
            .any(|peer| crate::sync::has_pending(connection, peer).unwrap());
        (seq, clocks, pending)
    }
}

fn pair(a: &Node, b: &Node) {
    b.devices().request(Request::OpenPairing).unwrap();
    // Pairing is open on B once it shows its code.
    let code = b.codes.recv_timeout(Duration::from_secs(5)).unwrap();
    b.links.recv_timeout(Duration::from_secs(5)).unwrap();
    a.devices()
        .request(Request::JoinAddress { address: format!("127.0.0.1:{}", b.port), code })
        .unwrap();
    // B asks the person to allow A.
    b.links.recv_timeout(Duration::from_secs(10)).unwrap();
    b.devices().request(Request::Allow(true)).unwrap();
    let paired = a.pairs.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(paired.unwrap(), b.name);
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

/// Every outbox is drained and nothing changes any more: no loop is running.
fn assert_quiet(nodes: &[&Node]) {
    wait_until("all outboxes drained", || {
        nodes.iter().all(|node| !node.quiet_state().2)
    });
    let before: Vec<_> = nodes.iter().map(|node| node.quiet_state()).collect();
    thread::sleep(Duration::from_millis(1500));
    let after: Vec<_> = nodes.iter().map(|node| node.quiet_state()).collect();
    assert_eq!(before, after, "sync kept changing state after converging");
}

fn all_have(nodes: &[&Node], expected: &[&str]) -> bool {
    let mut expected: Vec<String> = expected.iter().map(|text| (*text).to_owned()).collect();
    expected.sort();
    nodes.iter().all(|node| node.texts() == expected)
}

#[test]
fn mesh_copy_once_gives_exactly_one_clip_per_device_and_goes_quiet() -> Result<()> {
    let root = tempfile::tempdir()?;
    let nodes: Vec<Node> = ["n0", "n1", "n2", "n3"]
        .iter()
        .map(|name| Node::new(root.path(), name))
        .collect::<Result<_>>()?;
    for a in 0..nodes.len() {
        for b in a + 1..nodes.len() {
            pair(&nodes[a], &nodes[b]);
        }
    }
    let all: Vec<&Node> = nodes.iter().collect();
    nodes[0].copy("Mesh hello")?;
    wait_until("mesh clip everywhere", || all_have(&all, &["Mesh hello"]));
    assert_quiet(&all);
    for node in &nodes[1..] {
        assert_eq!(*node.clipboard.lock().unwrap(), vec!["Mesh hello".to_owned()]);
    }
    assert!(nodes[0].clipboard.lock().unwrap().is_empty());

    // Simultaneous copies, two of them the same text.
    nodes[0].copy("Same text")?;
    nodes[3].copy("Same text")?;
    nodes[1].copy("Only on one")?;
    nodes[2].copy("Only on two")?;
    let expected = ["Mesh hello", "Same text", "Only on one", "Only on two"];
    wait_until("simultaneous copies everywhere", || all_have(&all, &expected));
    assert_quiet(&all);
    Ok(())
}

#[test]
fn chain_relays_adds_pins_edits_and_deletes_both_ways() -> Result<()> {
    let root = tempfile::tempdir()?;
    let a = Node::new(root.path(), "a")?;
    let b = Node::new(root.path(), "b")?;
    let c = Node::new(root.path(), "c")?;
    let d = Node::new(root.path(), "d")?;
    pair(&a, &b);
    pair(&b, &c);
    pair(&c, &d);
    let all = [&a, &b, &c, &d];

    a.copy("From A")?;
    wait_until("A's clip reaches D", || all_have(&all, &["From A"]));
    d.copy("From D")?;
    wait_until("D's clip reaches A", || all_have(&all, &["From A", "From D"]));

    b.store.toggle_pin(b.id_of("From A"))?;
    b.devices().changed();
    wait_until("pin everywhere", || all.iter().all(|node| node.pinned("From A")));

    d.store.edit(d.id_of("From D"), "Edited on D".into())?;
    d.devices().changed();
    wait_until("edit everywhere", || all_have(&all, &["From A", "Edited on D"]));

    c.store.remove(c.id_of("From A"))?;
    c.devices().changed();
    wait_until("delete everywhere", || all_have(&all, &["Edited on D"]));
    assert_quiet(&all);

    // Copying a deleted clip again brings it back everywhere.
    a.copy("From A")?;
    wait_until("re-copied clip everywhere", || all_have(&all, &["From A", "Edited on D"]));
    assert!(all.iter().all(|node| !node.pinned("From A")));
    assert_quiet(&all);
    Ok(())
}

#[test]
fn offline_device_catches_up_both_ways() -> Result<()> {
    let root = tempfile::tempdir()?;
    let a = Node::new(root.path(), "a")?;
    let mut b = Node::new(root.path(), "b")?;
    pair(&a, &b);
    a.copy("Kept")?;
    a.copy("Deleted while away")?;
    a.copy("Pinned while away")?;
    wait_until("initial sync", || {
        all_have(&[&a, &b], &["Deleted while away", "Kept", "Pinned while away"])
    });

    b.stop();
    a.copy("Copied while away 1")?;
    a.copy("Copied while away 2")?;
    a.store.remove(a.id_of("Deleted while away"))?;
    a.store.toggle_pin(a.id_of("Pinned while away"))?;
    a.devices().changed();
    b.copy("Copied on B while offline")?;
    thread::sleep(Duration::from_secs(3));

    b.start()?;
    let both = [&a, &b];
    let expected = [
        "Copied on B while offline",
        "Copied while away 1",
        "Copied while away 2",
        "Kept",
        "Pinned while away",
    ];
    wait_until("catch-up after reconnect", || all_have(&both, &expected));
    assert!(b.pinned("Pinned while away"));
    assert_quiet(&both);
    Ok(())
}

#[test]
fn line_endings_and_image_encodings_do_not_duplicate() -> Result<()> {
    let root = tempfile::tempdir()?;
    let a = Node::new(root.path(), "a")?;
    let b = Node::new(root.path(), "b")?;
    a.copy("first line\r\nsecond line")?;
    b.copy("first line\nsecond line")?;

    let mut pixels = image::RgbaImage::new(4, 3);
    for (x, y, pixel) in pixels.enumerate_pixels_mut() {
        *pixel = image::Rgba([(x * 50) as u8, (y * 70) as u8, 90, 255]);
    }
    let encode = |format| {
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(pixels.clone())
            .write_to(&mut std::io::Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    };
    let (png, webp) = (encode(image::ImageFormat::Png), encode(image::ImageFormat::WebP));
    assert_ne!(png, webp);
    a.store.insert(&Clip::image(png, "PNG image".into()))?;
    b.store.insert(&Clip::image(webp, "WebP image".into()))?;

    pair(&a, &b);
    let both = [&a, &b];
    wait_until("histories merged", || {
        both.iter().all(|node| {
            let all = node.store.search_with_limit("", None, 100).unwrap();
            all.len() == 2 && all.iter().filter(|clip| clip.kind == Kind::Image).count() == 1
        })
    });
    assert_quiet(&both);
    Ok(())
}

fn write_file(path: &Path, size: usize, seed: u8) -> Vec<u8> {
    let mut state = u32::from(seed).wrapping_mul(2_654_435_761) | 1;
    let bytes: Vec<u8> = (0..size)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect();
    fs::write(path, &bytes).unwrap();
    bytes
}

fn saved_file(node: &Node, name: &str) -> Option<(PathBuf, bool)> {
    node.store
        .connection
        .query_row(
            "SELECT file_path,file_ready FROM history WHERE kind='file' AND body=?1",
            [name],
            |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, bool>(1)?)),
        )
        .ok()
        .map(|(path, ready)| (PathBuf::from(path.unwrap_or_default()), ready))
}

#[test]
fn files_sync_resume_respect_limits_and_delete_everywhere() -> Result<()> {
    let root = tempfile::tempdir()?;
    let a = Node::new(root.path(), "a")?;
    let b = Node::new(root.path(), "b")?;
    let c = Node::new(root.path(), "c")?;
    pair(&a, &b);
    pair(&b, &c);
    let all = [&a, &b, &c];
    let outside = root.path().join("picked");
    fs::create_dir_all(&outside)?;

    // A text file: searchable by name, type and contents on every device.
    fs::write(outside.join("notes.txt"), "Field notes: a brown pelican at dawn")?;
    assert!(files::add(&a.store, &outside.join("notes.txt"), None)?);
    a.devices().changed();
    wait_until("text file on C", || {
        saved_file(&c, "notes.txt").is_some_and(|(_, ready)| ready)
    });
    for node in all {
        assert_eq!(node.store.search("pelican", None)?.len(), 1);
        assert_eq!(node.store.search("notes", Some(Kind::File))?.len(), 1);
        assert_eq!(node.store.search("text file", None)?.len(), 1);
    }
    let (on_c, _) = saved_file(&c, "notes.txt").unwrap();
    assert_eq!(fs::read_to_string(&on_c)?, "Field notes: a brown pelican at dawn");
    assert!(on_c.starts_with(c.dir.join("files")));
    // Files are never written to other clipboards.
    assert!(b.clipboard.lock().unwrap().is_empty());

    // A larger file, with the first megabyte already on B from an interrupted transfer.
    let contents = write_file(&outside.join("video.mp4"), 3 * 1024 * 1024 + 123, 7);
    let hash = blake3::hash(&contents);
    let partial = b.dir.join("partial").join(format!("{}.part", hash.to_hex()));
    fs::create_dir_all(partial.parent().unwrap())?;
    fs::write(&partial, &contents[..1024 * 1024])?;
    assert!(files::add(&a.store, &outside.join("video.mp4"), None)?);
    a.devices().changed();
    wait_until("video on C", || {
        saved_file(&c, "video.mp4").is_some_and(|(_, ready)| ready)
    });
    for node in [&b, &c] {
        let (path, _) = saved_file(node, "video.mp4").unwrap();
        assert_eq!(blake3::hash(&fs::read(path)?), hash);
    }
    assert!(!partial.exists());

    // C accepts at most 1 MB per file; A refuses to add files over its own limit.
    c.store.set_value("file-limit-mb", "1")?;
    write_file(&outside.join("big.bin"), 2 * 1024 * 1024, 9);
    assert!(files::add(&a.store, &outside.join("big.bin"), None)?);
    a.devices().changed();
    wait_until("big file on B", || {
        saved_file(&b, "big.bin").is_some_and(|(_, ready)| ready)
    });
    assert_quiet(&all);
    assert!(saved_file(&c, "big.bin").is_none());
    a.store.set_value("file-limit-mb", "1")?;
    write_file(&outside.join("bigger.bin"), 2 * 1024 * 1024, 11);
    assert!(files::add(&a.store, &outside.join("bigger.bin"), None).is_err());

    // Deleting a file clip on C deletes the saved file on every device.
    let paths: Vec<PathBuf> = all
        .iter()
        .map(|node| saved_file(node, "notes.txt").unwrap().0)
        .collect();
    c.store.remove(c.store.search("pelican", None)?[0].id)?;
    c.devices().changed();
    wait_until("file clip deleted everywhere", || {
        all.iter().all(|node| saved_file(node, "notes.txt").is_none())
    });
    wait_until("saved files removed", || paths.iter().all(|path| !path.exists()));
    assert!(outside.join("notes.txt").exists(), "the picked original stays");
    assert_quiet(&all);
    Ok(())
}

/// Private text stays on its device unless "Sync private text" is on; synced private text
/// stays hidden on the other device, and expiring on one device removes it on the other.
#[test]
fn private_text_syncs_only_when_allowed_and_expires_everywhere() -> Result<()> {
    use crate::history::{PRIVATE_MASK, PRIVATE_SYNC};
    let root = tempfile::tempdir()?;
    let a = Node::new(root.path(), "a")?;
    let b = Node::new(root.path(), "b")?;
    pair(&a, &b);
    let send = |text: &str, keep: Option<i64>| -> Result<()> {
        a.store.capture(&Clip::private_text(text.into(), keep))?;
        a.devices().changed();
        Ok(())
    };
    send("local secret", None)?;
    a.copy("plain marker")?;
    wait_until("marker on b", || b.texts() == ["plain marker"]);
    assert_quiet(&[&a, &b]);
    assert_eq!(b.texts(), ["plain marker"], "private text stayed on a");

    a.store.set_preference(PRIVATE_SYNC, true)?;
    send("481516", Some(600))?;
    wait_until("private text on b", || b.texts().len() == 2);
    assert_eq!(b.texts(), ["plain marker", PRIVATE_MASK]);
    assert!(b.store.search("481516", None)?.is_empty());

    a.store.connection.execute("UPDATE private_clips SET expires_at=unixepoch()-1", [])?;
    assert_eq!(a.store.remove_expired()?.len(), 2);
    a.devices().changed();
    wait_until("expired on b", || b.texts() == ["plain marker"]);
    Ok(())
}

/// A clip a remote desktop session brought to one device never reaches the others, nor does
/// its deletion, through any route: live, catch-up after a restart, or relayed.
#[test]
fn remote_desktop_clips_never_reach_other_devices() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut a = Node::new(root.path(), "a")?;
    let b = Node::new(root.path(), "b")?;
    pair(&a, &b);
    let bring = |node: &Node, text: &str| -> Result<()> {
        node.store.capture(&Clip { source: Source::RemoteDesktop, ..Clip::text(text.into()) })?;
        node.devices().changed();
        Ok(())
    };
    let known = |node: &Node| -> i64 {
        node.store
            .connection
            .query_row("SELECT (SELECT count(*) FROM history)+(SELECT count(*) FROM tombstones)", [], |row| row.get(0))
            .unwrap()
    };
    bring(&a, "deleted later")?;
    bring(&a, "kept here")?;
    a.copy("marker 1")?;
    wait_until("marker 1 on b", || b.texts() == ["marker 1"]);
    a.store.toggle_pin(a.id_of("kept here"))?;
    a.store.remove(a.id_of("deleted later"))?;
    a.copy("marker 2")?;
    wait_until("marker 2 on b", || b.texts().len() == 2);
    a.stop();
    b.copy("marker 3")?;
    a.start()?;
    wait_until("marker 3 on a", || a.texts().len() == 4);
    assert_quiet(&[&a, &b]);
    // A third device gets the whole history of both, except that clip.
    let c = Node::new(root.path(), "c")?;
    pair(&b, &c);
    pair(&a, &c);
    wait_until("the markers on c", || c.texts().len() == 3);
    assert_quiet(&[&a, &b, &c]);
    for node in [&b, &c] {
        assert_eq!(known(node), 3, "{}: neither the clip nor its deletion", node.name);
        assert!(node.texts().iter().all(|text| text.starts_with("marker")));
    }
    assert!(a.texts().contains(&"kept here".to_owned()));
    Ok(())
}

/// The same content sent by a paired device, or copied normally, makes it an ordinary clip.
#[test]
fn a_peers_copy_turns_a_remote_desktop_clip_into_an_ordinary_one() -> Result<()> {
    let root = tempfile::tempdir()?;
    let a = Node::new(root.path(), "a")?;
    let b = Node::new(root.path(), "b")?;
    // Copied on b before the pair knows each other; brought to a (and pinned) afterwards,
    // so a's clocks are the newer ones.
    b.copy("shared words")?;
    b.copy("other words")?;
    thread::sleep(Duration::from_millis(20));
    for text in ["shared words", "other words"] {
        a.store.capture(&Clip { source: Source::RemoteDesktop, ..Clip::text(text.into()) })?;
    }
    a.store.toggle_pin(a.id_of("shared words"))?;
    pair(&a, &b);
    wait_until("the pin reaches b", || b.pinned("shared words"));
    assert_quiet(&[&a, &b]);
    assert_eq!((a.texts().len(), b.texts().len()), (2, 2));
    assert!(a.pinned("shared words") && !a.pinned("other words"));
    let local: i64 = a.store.connection.query_row("SELECT count(*) FROM local_clips", [], |row| row.get(0))?;
    assert_eq!(local, 0);
    // From here on it is one clip: a deletion on a syncs.
    a.store.remove(a.id_of("shared words"))?;
    a.devices().changed();
    wait_until("the deletion reaches b", || b.texts() == ["other words"]);

    // An edit elsewhere that ends in text a remote desktop session brought here.
    a.store.capture(&Clip { source: Source::RemoteDesktop, ..Clip::text("edited words".into()) })?;
    a.store.toggle_pin(a.id_of("edited words"))?;
    b.store.edit(b.id_of("other words"), "edited words".into())?;
    b.devices().changed();
    wait_until("the edit reaches a", || a.texts() == ["edited words"]);
    wait_until("the pin set on a reaches b", || b.pinned("edited words"));
    assert!(a.pinned("edited words"));
    let private: i64 = a.store.connection.query_row("SELECT count(*) FROM private_clips", [], |row| row.get(0))?;
    assert_eq!(private, 0, "ordinary clips stay ordinary");
    assert_quiet(&[&a, &b]);
    Ok(())
}

/// Private text a remote desktop session brought here stays private, with its expiry, when an
/// edit on another device ends in the same text, whichever comes first. The other device's own
/// clip stays as it is there, also with "Sync private text" on.
#[test]
fn an_edit_that_ends_in_brought_private_text_keeps_it_private() -> Result<()> {
    brought_private_text_and_edits(false)
}

#[test]
fn an_edit_that_ends_in_brought_private_text_with_private_sync_on() -> Result<()> {
    brought_private_text_and_edits(true)
}

fn brought_private_text_and_edits(private_sync: bool) -> Result<()> {
    use crate::history::{PRIVATE_MASK, PRIVATE_SYNC};
    let root = tempfile::tempdir()?;
    let mut a = Node::new(root.path(), "a")?;
    let b = Node::new(root.path(), "b")?;
    a.store.set_preference(PRIVATE_SYNC, private_sync)?;
    pair(&a, &b);
    let bring = |node: &Node, text: &str| -> Result<()> {
        let clip = Clip { source: Source::RemoteDesktop, ..Clip::private_text(text.into(), Some(600)) };
        node.store.capture(&clip)?;
        node.devices().changed();
        Ok(())
    };
    let private = |node: &Node| -> Vec<(i64, i64)> {
        let mut rows = node.store.connection
            .prepare("SELECT p.expires_at-unixepoch(),p.local FROM private_clips p JOIN history h ON h.uid=p.uid").unwrap();
        rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap().map(|row| row.unwrap()).collect()
    };
    let protected = |node: &Node| {
        let rows = private(node);
        rows.len() == 1 && (1..=600).contains(&rows[0].0) && rows[0].1 == 1
    };
    let edit = |from: &str, to: &str| -> Result<()> {
        b.store.edit(b.id_of(from), to.into())?;
        b.devices().changed();
        Ok(())
    };

    // Brought first, then the edit.
    b.copy("draft one")?;
    wait_until("the draft on a", || a.texts() == ["draft one"]);
    bring(&a, "same secret")?;
    a.store.connection.execute("UPDATE private_clips SET expires_at=unixepoch()+300", [])?;
    edit("draft one", "same secret")?;
    wait_until("one clip on a", || a.texts() == [PRIVATE_MASK]);
    assert!(protected(&a) && private(&a)[0].0 <= 300, "the expiry it had: {:?}", private(&a));
    assert!(a.store.search("secret", None)?.is_empty());
    assert_eq!(b.texts(), ["same secret"], "an ordinary clip where it was written");
    assert!(private(&b).is_empty());
    // Later changes from the other device, and a restart, leave it private.
    b.store.toggle_pin(b.id_of("same secret"))?;
    b.devices().changed();
    let pinned = |node: &Node| -> bool {
        node.store.connection.query_row("SELECT max(favorite) FROM history", [], |row| row.get(0)).unwrap()
    };
    wait_until("the pin on a", || pinned(&a));
    assert!(protected(&a));
    b.store.toggle_pin(b.id_of("same secret"))?;
    b.devices().changed();
    wait_until("unpinned on a", || !pinned(&a));
    a.stop();
    a.start()?;
    b.copy("marker")?;
    wait_until("the marker on a", || a.texts().len() == 2);
    assert!(protected(&a) && a.store.search("secret", None)?.is_empty());
    // Its time is up: gone here for good, still there where it was written.
    a.store.connection.execute("UPDATE private_clips SET expires_at=unixepoch()-1", [])?;
    assert_eq!(a.store.remove_expired()?, ["same secret"]);
    a.devices().changed();
    assert_quiet(&[&a, &b]);
    assert_eq!((a.texts(), b.texts().len()), (vec!["marker".to_owned()], 2));

    // The edit first, then brought.
    edit("marker", "second secret")?;
    wait_until("the edit on a", || a.texts() == ["second secret"]);
    bring(&a, "second secret")?;
    assert_eq!(a.texts(), [PRIVATE_MASK]);
    assert!(protected(&a) && a.store.search("secret", None)?.is_empty());
    assert_quiet(&[&a, &b]);
    assert!(private(&b).is_empty() && b.texts().contains(&"second secret".to_owned()));
    // Changed here afterwards, or timed out: the other device's clip stays.
    a.store.toggle_pin(a.store.search("", None)?[0].id)?;
    a.devices().changed();
    b.copy("third marker")?;
    wait_until("the third marker on a", || a.texts().len() == 2);
    assert!(private(&b).is_empty() && b.texts().contains(&"second secret".to_owned()));

    // Brought and pinned, then the edit; and the same text sent as a new clip.
    bring(&a, "third secret")?;
    let id = a.store.connection.query_row("SELECT id FROM history WHERE body='third secret'", [], |row| row.get(0))?;
    a.store.toggle_pin(id)?;
    bring(&a, "fourth secret")?;
    edit("third marker", "third secret")?;
    b.copy("fourth secret")?;
    wait_until("both on a", || a.texts() == [PRIVATE_MASK; 3]);
    assert_quiet(&[&a, &b]);
    assert_eq!(private(&a).iter().filter(|(_, local)| *local == 1).count(), 3, "{:?}", private(&a));
    assert!(private(&b).is_empty(), "ordinary clips there");
    a.store.connection.execute("UPDATE private_clips SET expires_at=unixepoch()-1", [])?;
    a.store.remove_expired()?;
    a.devices().changed();
    b.copy("last marker")?;
    wait_until("the last marker on a", || a.texts().contains(&"last marker".to_owned()));
    assert_quiet(&[&a, &b]);
    for text in ["second secret", "third secret", "fourth secret"] {
        assert!(b.texts().contains(&text.to_owned()), "{text} stays on b");
    }
    Ok(())
}
