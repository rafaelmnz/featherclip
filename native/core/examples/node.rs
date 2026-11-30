//! Headless FeatherClip node for manual sync testing against real devices.
//!
//! cargo run -p featherclip-core --example node -- <data-dir> <name> <port>
//! Commands (stdin): open (show a code) | join <code or link> | joinat <host:port> <code> |
//! allow yes|no | newcode |
//! file <path> | add <text> | pin <id> | delete <id> | list | peers | quit

use featherclip_core::devices::{Devices, Event, Options, Request};
use featherclip_core::history::{Clip, Store};
use std::io::BufRead;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(args.get(1).ok_or("data dir")?);
    let name = args.get(2).cloned().unwrap_or_else(|| "Test node".into());
    let port: u16 = args.get(3).map(|p| p.parse()).transpose()?.unwrap_or(24950);
    std::fs::create_dir_all(&dir)?;
    let history = dir.join("history.sqlite3");
    let store = Store::open(&history)?;
    if store.value("files-folder").is_none() {
        store.set_value("files-folder", dir.join("files").to_str().unwrap())?;
    }
    let events_history = history.clone();
    let devices = Devices::start(&dir.join("devices.json"), &name, port, Options::from_store(&store), move |event| {
        match event {
            Event::Clipboard(clip) => {
                println!("event: clipboard {:?} {:?}", clip.kind, clip.body.chars().take(60).collect::<String>());
                // Like a desktop clipboard watcher seeing the written clip.
                if let Ok(store) = Store::open(&events_history) {
                    let _ = store.capture(&clip);
                }
            }
            Event::Changed => println!("event: changed"),
            Event::PairingCode { code, link } => println!("event: code {code} link {link}"),
            Event::AskAllow(name) => println!("event: allow {name:?}? (answer: allow yes|no)"),
            Event::AwaitingApproval => println!("event: waiting for the other device"),
            Event::PairedWith(name) => println!("event: paired with {name}"),
            Event::PairResult(result) => println!("event: pair {:?}", result.map(|d| d.name)),
            Event::Paired(_) => println!("event: paired"),
            Event::Transfer { uid, received, total } => println!("event: transfer {uid} {received}/{total}"),
            Event::Status(message) => println!("event: status {message}"),
            _ => {}
        }
    })?;
    println!("node {name} listening on {}", devices.port());
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let mut parts = line.splitn(3, ' ');
        let result: Result<(), Box<dyn std::error::Error>> = (|| {
            match parts.next().unwrap_or("") {
                "open" => devices.request(Request::OpenPairing)?,
                "join" => devices.request(Request::Join(parts.next().ok_or("code")?.into()))?,
                "joinat" => {
                    let address = parts.next().ok_or("address")?.into();
                    let code = parts.next().ok_or("code")?.into();
                    devices.request(Request::JoinAddress { address, code })?
                }
                "allow" => devices.request(Request::Allow(parts.next() == Some("yes")))?,
                "newcode" => devices.request(Request::NewCode)?,
                "add" => {
                    let text = line.split_once(' ').map(|x| x.1).ok_or("text")?;
                    println!("added: {}", store.capture(&Clip::text(text.into()))?);
                    devices.changed();
                }
                "file" => {
                    let path = line.split_once(' ').map(|x| x.1).ok_or("path")?;
                    println!("file added: {}", featherclip_core::files::add(&store, std::path::Path::new(path), None)?);
                    devices.changed();
                }
                "pin" => {
                    store.toggle_pin(parts.next().ok_or("id")?.parse()?)?;
                    devices.changed();
                }
                "delete" => {
                    store.remove(parts.next().ok_or("id")?.parse()?)?;
                    devices.changed();
                }
                "list" => {
                    for row in store.search_with_limit("", None, 20)? {
                        println!(
                            "  #{} {:?} pinned={} {:?}",
                            row.id,
                            row.kind,
                            row.pinned,
                            row.text.chars().take(60).collect::<String>()
                        );
                    }
                }
                "peers" => {
                    for peer in devices.peers() {
                        println!("  {} {:?} seen={:?}", peer.name(), peer.platform(), devices.last_seen(&peer.id()));
                    }
                }
                "quit" => std::process::exit(0),
                "" => {}
                other => println!("unknown command {other}"),
            }
            Ok(())
        })();
        if let Err(error) = result {
            println!("error: {error}");
        }
    }
    Ok(())
}
