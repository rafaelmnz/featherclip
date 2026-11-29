use crate::{
    history::{Clip, Result, Store},
    beacon,
    peer_transport::{Channel, Incoming, Key, Pairing},
    preferences::Portable,
    relay::{self, Relay},
    sync,
};
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    io::{self, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

pub const DEFAULT_PORT: u16 = 24940;

pub fn configured_port(store: &Store) -> u16 {
    store
        .value("sync-port")
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|port| *port >= 1024)
        .unwrap_or(DEFAULT_PORT)
}

pub fn check_port(port: u16) -> Result<()> {
    let _tcp = listen_tcp(port)?;
    let _udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?;
    Ok(())
}
/// How long a one-time pairing code stays valid on screen.
pub const CODE_LIFETIME: Duration = Duration::from_secs(30);
/// Pairing closes by itself if the Pairing screen is left open this long.
const PAIRING_WINDOW: Duration = Duration::from_secs(10 * 60);
/// Failed attempts allowed per pairing session before it closes. Every attempt gets a new
/// random code (one guess in 32^6), so this is a backstop, not the guessing defence; a low
/// limit only let anyone on the network close pairing with a few junk connections.
const MAX_FAILED_CODES: u8 = if cfg!(test) { 3 } else { 20 };
/// Pause after a failed attempt before the next one is accepted.
const FAILED_CODE_PAUSE: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 2000 });
/// Beacons go out at once when this device's addresses change, then every minute while a
/// paired device is out of reach and every 10 minutes otherwise (Wi-Fi radio wakeups).
const BEACON_SEARCHING: Duration = Duration::from_secs(60);
const BEACON_IDLE: Duration = Duration::from_secs(10 * 60);
const ADDRESS_CHECK: Duration = Duration::from_secs(15);
const MAX_PEERS: usize = 32;
const MAX_PAIR_ANNOUNCEMENT: usize = 16 * 1024;
const MAX_NAME_CHARS: usize = 32;
const MAX_NAME_BYTES: usize = MAX_NAME_CHARS * 4;

pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= MAX_NAME_CHARS && displayable_name(name)
}

/// Rejects control characters and bidirectional overrides, which a peer could
/// use to make its name look like another device in the device list.
fn displayable_name(name: &str) -> bool {
    !name.chars().any(|character| {
        character.is_control()
            || matches!(
                character,
                '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            )
    })
}

/// At most this many connections from one address may wait for a worker or
/// run a handshake at once, so one host cannot occupy every sync worker (a paired
/// device may sync, say hello and fetch a file at the same time).
const MAX_CONNECTIONS_PER_ADDRESS: usize = 3;
const CONNECTION_WORKERS: usize = 6;

#[derive(Default)]
struct Admission {
    active: Mutex<HashMap<IpAddr, usize>>,
}

struct Ticket {
    admission: Arc<Admission>,
    address: IpAddr,
}

impl Admission {
    fn admit(self: &Arc<Self>, address: IpAddr) -> Option<Ticket> {
        let address = address.to_canonical();
        let mut active = self.active.lock().unwrap();
        let count = active.entry(address).or_default();
        if *count >= MAX_CONNECTIONS_PER_ADDRESS {
            return None;
        }
        *count += 1;
        Some(Ticket {
            admission: self.clone(),
            address,
        })
    }
}

impl Ticket {
    fn unlimited(admission: &Arc<Admission>) -> Self {
        let address = IpAddr::V4(Ipv4Addr::LOCALHOST);
        *admission.active.lock().unwrap().entry(address).or_default() += 1;
        Self { admission: admission.clone(), address }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut active = self.admission.active.lock().unwrap();
        if let Some(count) = active.get_mut(&self.address) {
            *count -= 1;
            if *count == 0 {
                active.remove(&self.address);
            }
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct Identity {
    public: Key,
    name: String,
    port: u16,
    /// Operating system, shown in the device list ("Android", "macOS", ...).
    #[serde(default)]
    platform: String,
}

pub fn platform_name() -> &'static str {
    match std::env::consts::OS {
        "android" => "Android",
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

#[derive(Deserialize, Serialize)]
struct PairAnnouncement {
    #[serde(flatten)]
    identity: Identity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    settings: Option<Portable>,
}

#[derive(Debug)]
pub struct PairedDevice {
    pub name: String,
    pub settings: Option<Portable>,
}

impl Identity {
    fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= 128
            && displayable_name(&self.name)
            && self.port != 0
            && self.platform.len() <= 32
            && displayable_name(&self.platform)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Peer {
    identity: Identity,
    /// The address it was last reached at (tried first).
    address: SocketAddr,
    /// Other addresses it was reached at or announced: LAN, Tailscale, IPv6 (newest first),
    /// so turning a VPN off or moving between networks does not lose the device.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    addresses: Vec<SocketAddr>,
    /// Its endpoint id for syncing over the internet (see `relay`), from its hello.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    internet: Option<Key>,
}

impl Peer {
    pub fn id(&self) -> String {
        hex(&self.identity.public)
    }

    pub fn endpoint(&self) -> String {
        self.address.to_string()
    }

    pub fn name(&self) -> &str {
        &self.identity.name
    }

    pub fn platform(&self) -> &str {
        &self.identity.platform
    }

    fn candidates(&self) -> Vec<SocketAddr> {
        let mut list = vec![self.address];
        for address in &self.addresses {
            if !list.contains(address) {
                list.push(*address);
            }
        }
        list
    }

    /// Puts `address` first among the known addresses.
    fn remember(&mut self, address: SocketAddr) -> bool {
        if address.ip().is_loopback() || address.ip().is_unspecified() {
            return false;
        }
        let changed = self.address != address;
        if changed {
            let previous = self.address;
            self.addresses.retain(|known| *known != address && *known != previous);
            self.addresses.insert(0, previous);
            self.address = address;
        }
        self.addresses.truncate(MAX_ADDRESSES);
        changed
    }
}

const MAX_ADDRESSES: usize = 8;

#[derive(Deserialize, Serialize)]
struct Configuration {
    private: Key,
    public: Key,
    peers: Vec<Peer>,
}

struct State {
    path: PathBuf,
    configuration: Configuration,
}

impl State {
    fn open(path: &Path) -> Result<Self> {
        match fs::read(path) {
            Ok(data) => {
                // The file holds the device's private key: tighten files copied
                // in or written by older versions.
                let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
                Ok(Self {
                    path: path.into(),
                    configuration: serde_json::from_slice(&data)?,
                })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let (private, public) = crate::peer_transport::keys()?;
                let state = Self {
                    path: path.into(),
                    configuration: Configuration {
                        private,
                        public,
                        peers: Vec::new(),
                    },
                };
                state.save()?;
                Ok(state)
            }
            Err(error) => Err(error.into()),
        }
    }

    fn save(&self) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(
            self.path.parent().ok_or("Invalid device profile path")?,
        )?;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(&serde_json::to_vec(&self.configuration)?)?;
        file.as_file().sync_all()?;
        file.persist(&self.path)?;
        Ok(())
    }

    fn update(&mut self, update: impl FnOnce(&mut Vec<Peer>)) -> Result<Vec<Peer>> {
        let previous = self.configuration.peers.clone();
        update(&mut self.configuration.peers);
        if self.configuration.peers.len() > MAX_PEERS {
            self.configuration.peers = previous;
            return Err("The paired device list is full".into());
        }
        if let Err(error) = self.save() {
            self.configuration.peers = previous;
            return Err(error);
        }
        Ok(self.configuration.peers.clone())
    }

    fn register(&mut self, identity: Identity, source: SocketAddr) -> Result<Vec<Peer>> {
        let mut address = source;
        address.set_ip(source.ip().to_canonical());
        address.set_port(identity.port);
        self.update(|peers| {
            peers.retain(|peer| peer.identity.public != identity.public);
            peers.push(Peer { identity, address, addresses: Vec::new(), internet: None });
        })
    }

    fn forget(&mut self, id: &str) -> Result<Vec<Peer>> {
        self.update(|peers| peers.retain(|peer| peer.id() != id))
    }
}

pub enum Request {
    /// Pairing screen opened: accept one new device until it closes.
    OpenPairing,
    ClosePairing,
    /// Joining device: a scanned pairing link, or an address typed by hand.
    Join(String),
    /// Joining device: the one-time code shown on the other device.
    Code(String),
    CancelJoin,
    Forget(String),
}

pub enum Event {
    Paired(Vec<Peer>),
    /// Pairing is open: the link for the QR code (this device's addresses and port).
    PairingLink(String),
    PairingClosed,
    /// A device connected to pair: show this one-time code (None: hide it again).
    ShowCode(Option<String>),
    /// This device accepted a new device with this name.
    PairedWith(String),
    /// Joining device: connected; ask the person for the code shown on the other device.
    EnterCode,
    PairResult(std::result::Result<PairedDevice, String>),
    /// Other devices changed the history: reload it.
    Changed,
    /// A clip copied on another device: put it on this device's clipboard.
    Clipboard(Clip),
    /// File download progress for the clip with this id (hex).
    Transfer {
        uid: String,
        received: u64,
        total: u64,
    },
    Status(String),
}

type Notify = dyn Fn(Event) + Send + Sync;
type Shared = Arc<Mutex<State>>;

#[derive(Clone)]
pub struct Options {
    preferences: Portable,
    /// Settings › Sync over the internet: reach paired devices through n0's public relays
    /// when they cannot be reached directly (on by default).
    internet: bool,
}
impl Options {
    pub fn from_store(store: &Store) -> Self {
        Self {
            preferences: Portable::from_store(store),
            internet: store.value(INTERNET_PREFERENCE).as_deref() != Some("0"),
        }
    }
}

pub const INTERNET_PREFERENCE: &str = "internet-sync";

/// The outcome of the last attempt to reach a paired device.
#[derive(Clone, Copy)]
struct Reach {
    ok: bool,
    at: i64,
    internet: bool,
}

/// How long a successful contact keeps a device shown as online. Devices out of contact
/// are checked every `AWAY_PROBE`, so the status is never older than that.
const ONLINE_FOR: i64 = 6 * 60;
const AWAY_PROBE: Duration = Duration::from_secs(5 * 60);
/// The internet endpoint stays up this long after a device was last out of direct reach.
const INTERNET_HOLD: Duration = Duration::from_secs(15 * 60);
const DIRECT_TIMEOUT: Duration = Duration::from_secs(3);

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64)
}

#[derive(Default)]
struct PairingWindow {
    until: Option<Instant>,
    busy: bool,
    failures: u8,
    /// After a failed attempt, the next one waits until then (slows guessing and junk).
    retry_after: Option<Instant>,
}

impl PairingWindow {
    fn open(&self) -> bool {
        self.until.is_some_and(|until| until > Instant::now())
    }
}

struct Hub {
    private: Key,
    public: Key,
    shared: Shared,
    history: PathBuf,
    notify: Arc<Notify>,
    options: Arc<Mutex<Options>>,
    workers: Mutex<HashMap<String, SyncSender<()>>>,
    files: SyncSender<()>,
    stopping: AtomicBool,
    /// Last successful contact with each peer (unix seconds).
    seen: Mutex<HashMap<String, i64>>,
    probes: AtomicU64,
    pairing: Mutex<PairingWindow>,
    /// Joining device: hands the typed code to the waiting join.
    joining: Mutex<Option<SyncSender<Option<String>>>>,
    reach: Mutex<HashMap<String, Reach>>,
    internet: Mutex<Option<Arc<Relay>>>,
    internet_until: Mutex<Option<Instant>>,
    /// Serialises starting the internet endpoint without holding `internet` meanwhile.
    internet_starting: Mutex<()>,
    /// Addresses heard in beacons, tried on the next connection and kept only once a
    /// handshake there proves the device (a beacon's source address can be spoofed).
    beacon_hints: Mutex<HashMap<String, SocketAddr>>,
    /// Asks the hello thread to tell paired devices this device's name and addresses.
    announce: SyncSender<()>,
    port: u16,
}

impl Hub {
    fn stopped(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    /// Records whether a paired device was just reached, and by which route.
    fn record(&self, id: &str, ok: bool, internet: bool) {
        let now = now_seconds();
        if ok {
            self.seen.lock().unwrap().insert(id.to_owned(), now);
        }
        self.reach.lock().unwrap().insert(id.to_owned(), Reach { ok, at: now, internet });
    }

    fn reach(&self, id: &str) -> Option<Reach> {
        self.reach.lock().unwrap().get(id).copied()
    }

    fn online(&self, id: &str) -> bool {
        self.reach(id).is_some_and(|reach| reach.ok && now_seconds() - reach.at < ONLINE_FOR)
    }

    /// Whether a connection to the sync listener came through the internet endpoint.
    fn via_relay(&self, address: SocketAddr) -> bool {
        address.ip().to_canonical().is_loopback()
            && self.internet.lock().unwrap().as_ref().is_some_and(|relay| relay.carries(address))
    }

    fn announce(&self) {
        let _ = self.announce.try_send(());
    }

    /// Starts (or keeps) the internet endpoint while a paired device is out of direct reach.
    fn want_internet(self: &Arc<Self>) -> Option<Arc<Relay>> {
        if !self.options.lock().unwrap().internet {
            return None;
        }
        *self.internet_until.lock().unwrap() = Some(Instant::now() + INTERNET_HOLD);
        if let Some(internet) = self.internet.lock().unwrap().clone() {
            return Some(internet);
        }
        // Starting can wait up to 5 s for a relay: hold only `internet_starting` meanwhile, so
        // the listener's `via_relay` check never blocks on it.
        let _starting = self.internet_starting.lock().unwrap();
        if let Some(internet) = self.internet.lock().unwrap().clone() {
            return Some(internet);
        }
        let hub = Arc::downgrade(self);
        let allowed = Arc::new(move |id: &Key| {
            hub.upgrade().is_some_and(|hub| {
                hub.shared.lock().unwrap().configuration.peers.iter().any(|peer| peer.internet == Some(*id))
            })
        });
        let started = Relay::start(&self.private, self.port, allowed).ok().map(Arc::new);
        let mut internet = self.internet.lock().unwrap();
        if self.stopped() {
            return None;
        }
        internet.clone_from(&started);
        started
    }

    /// Stops the internet endpoint once every device has been in direct reach for a while.
    fn idle_internet(&self) {
        let expired = self.internet_until.lock().unwrap().is_none_or(|until| until <= Instant::now())
            || !self.options.lock().unwrap().internet;
        if expired {
            let stopped = self.internet.lock().unwrap().take();
            drop(stopped);
        }
    }

    fn peer(&self, id: &str) -> Option<Peer> {
        self.shared
            .lock()
            .unwrap()
            .configuration
            .peers
            .iter()
            .find(|peer| peer.id() == id)
            .cloned()
    }

    /// Wakes the delivery worker for one peer, starting it if needed.
    fn kick(self: &Arc<Self>, id: &str) {
        if self.stopped() {
            return;
        }
        let mut workers = self.workers.lock().unwrap();
        if let Some(wake) = workers.get(id) {
            match wake.try_send(()) {
                Ok(()) | Err(mpsc::TrySendError::Full(())) => return,
                Err(mpsc::TrySendError::Disconnected(())) => {
                    workers.remove(id);
                }
            }
        }
        if self.peer(id).is_none() {
            return;
        }
        let (wake, wakes) = mpsc::sync_channel(1);
        let _ = wake.try_send(());
        let hub = self.clone();
        let peer = id.to_owned();
        if thread::Builder::new()
            .name("device-sync".into())
            .spawn(move || peer_worker(&hub, &peer, &wakes))
            .is_ok()
        {
            workers.insert(id.into(), wake);
        }
    }

    fn kick_all(self: &Arc<Self>, except: Option<&str>) {
        let peers: Vec<String> = self
            .shared
            .lock()
            .unwrap()
            .configuration
            .peers
            .iter()
            .map(Peer::id)
            .collect();
        for id in peers {
            if except != Some(id.as_str()) {
                self.kick(&id);
            }
        }
    }

    /// Reaches a paired device: every known address at once, then (if that fails) over the
    /// internet. Returns whether the internet route was used.
    fn connect(self: &Arc<Self>, peer: &Peer) -> Result<(Channel, bool)> {
        let remote = peer.identity.public;
        let lately_internet = self.reach(&peer.id()).is_some_and(|reach| reach.ok && reach.internet);
        let direct = |hub: &Arc<Self>| -> Result<Channel> {
            let mut candidates = peer.candidates();
            if let Some(hint) = hub.beacon_hints.lock().unwrap().remove(&peer.id())
                && !candidates.contains(&hint)
            {
                candidates.push(hint);
            }
            let (stream, address) = connect_any(&candidates)?;
            let channel = Channel::over(stream, &hub.private, remote)?.0;
            hub.learn_address(remote, address, None);
            Ok(channel)
        };
        // A device last reached over the internet is tried there first (direct attempts to
        // its home addresses would only time out), and directly afterwards.
        if !lately_internet && let Ok(channel) = direct(self) {
            return Ok((channel, false));
        }
        if let Some(endpoint) = peer.internet
            && let Some(internet) = self.want_internet()
            && let Ok(stream) = internet.connect(&endpoint)
        {
            return Ok((Channel::over(stream, &self.private, remote)?.0, true));
        }
        if lately_internet {
            return direct(self).map(|channel| (channel, false));
        }
        Err("The device is not reachable".into())
    }

    fn open_store(&self, wakes: Option<&Receiver<()>>) -> Option<Store> {
        loop {
            if self.stopped() { return None; }
            if let Ok(store) = Store::open(&self.history) {
                return Some(store);
            }
            if let Err(RecvTimeoutError::Disconnected) = wakes?.recv_timeout(Duration::from_secs(5)) {
                return None;
            }
        }
    }

    /// Follows a paired device to the address it was last heard from.
    fn learn_address(&self, remote: Key, address: SocketAddr, port: Option<u16>) {
        let result = {
            let mut state = self.shared.lock().unwrap();
            let Some(index) = state.configuration.peers.iter().position(|peer| peer.identity.public == remote) else {
                return;
            };
            let mut address = address;
            address.set_ip(address.ip().to_canonical());
            address.set_port(port.unwrap_or(state.configuration.peers[index].address.port()));
            if address == state.configuration.peers[index].address || address.ip().is_loopback() {
                return;
            }
            state.update(|peers| {
                peers[index].remember(address);
            })
        };
        if let Ok(peers) = result {
            (self.notify)(Event::Paired(peers));
        }
    }
}

/// Delivers this device's changes to one peer, in order, with backoff while it
/// is offline. Woken by local changes, by forwarded changes, and whenever the
/// peer connects to this device.
fn peer_worker(hub: &Arc<Hub>, id: &str, wakes: &Receiver<()>) {
    const BASE: Duration = Duration::from_secs(2);
    const MAX: Duration = Duration::from_secs(60);
    const IDLE: Duration = Duration::from_secs(300);
    let Some(store) = hub.open_store(Some(wakes)) else {
        return;
    };
    let mut backoff = BASE;
    // The first connection also tells the peer this device is back online, so
    // it delivers what it queued without waiting for its retry timer.
    let mut announce = true;
    let mut probe = hub.probes.load(Ordering::Relaxed);
    loop {
        if hub.stopped() {
            return;
        }
        let Some(peer) = hub.peer(id) else {
            return;
        };
        let mut failed = false;
        let current_probe = hub.probes.load(Ordering::Relaxed);
        if std::mem::take(&mut announce)
            || current_probe != probe
            || sync::has_pending(&store.connection, id).unwrap_or(true)
        {
            probe = current_probe;
            let result = hub
                .connect(&peer)
                .and_then(|(mut channel, internet)| sync::push(&mut channel, &store, id).map(|_| internet));
            failed = result.is_err();
            hub.record(id, !failed, *result.as_ref().unwrap_or(&false));
            // A device paired before 0.6.1 has not told this one its addresses yet.
            if !failed && peer.internet.is_none() {
                hub.announce();
            }
        }
        let wait = if failed {
            let wait = backoff;
            backoff = (backoff * 2).min(MAX);
            wait
        } else {
            backoff = BASE;
            IDLE
        };
        if let Err(RecvTimeoutError::Disconnected) = wakes.recv_timeout(wait) {
            return;
        }
    }
}

/// Downloads files announced by peers, resuming interrupted transfers.
fn file_worker(hub: &Arc<Hub>, wakes: &Receiver<()>) {
    let Some(store) = hub.open_store(Some(wakes)) else {
        return;
    };
    let _ = sync::prune(&store.connection);
    loop {
        if hub.stopped() {
            return;
        }
        let wait = match sync::next_file_job(&store) {
            Ok(Ok(job)) => {
                let uid = hex(&job.uid);
                let notify = hub.notify.clone();
                let mut progress = |received, total| {
                    notify(Event::Transfer {
                        uid: uid.clone(),
                        received,
                        total,
                    });
                };
                // The announcing device first, then any other paired device.
                let mut sources: Vec<Peer> = hub.peer(&job.peer).into_iter().collect();
                sources.extend(
                    hub.shared
                        .lock()
                        .unwrap()
                        .configuration
                        .peers
                        .iter()
                        .filter(|peer| peer.id() != job.peer)
                        .cloned(),
                );
                let mut outcome = Err::<bool, Box<dyn std::error::Error>>("No device has this file".into());
                for source in sources {
                    if hub.stopped() {
                        return;
                    }
                    outcome = sync::fetch_file(
                        &store,
                        &job,
                        &source.id(),
                        || hub.connect(&source).map(|(channel, _)| channel),
                        &mut progress,
                    );
                    if outcome.is_ok() {
                        if let Ok(true) = outcome {
                            (hub.notify)(Event::Changed);
                            hub.kick_all(Some(&source.id()));
                        }
                        break;
                    }
                }
                if outcome.is_err() {
                    let _ = sync::postpone_file_job(&store, &job);
                }
                continue;
            }
            Ok(Err(wait)) => wait.unwrap_or(Duration::from_secs(3600)),
            Err(_) => Duration::from_secs(5),
        };
        if let Err(RecvTimeoutError::Disconnected) = wakes.recv_timeout(wait) {
            return;
        }
    }
}

pub struct Devices {
    identity: Arc<Mutex<Identity>>,
    name_updates: SyncSender<()>,
    requests: SyncSender<Request>,
    listeners_closed: Mutex<Receiver<()>>,
    hub: Arc<Hub>,
    port: u16,
}

impl Devices {
    pub fn start(
        path: &Path,
        name: &str,
        port: u16,
        options: Options,
        notify: impl Fn(Event) + Send + Sync + 'static,
    ) -> Result<Self> {
        Self::listen(path, name, port, options, Arc::new(notify))
    }

    fn listen(
        path: &Path,
        name: &str,
        port: u16,
        options: Options,
        notify: Arc<Notify>,
    ) -> Result<Self> {
        let state = State::open(path)?;
        let listener = listen_tcp(port)?;
        let port = listener.local_addr()?.port();
        let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?;
        let public = state.configuration.public;
        let identity = Arc::new(Mutex::new(Identity {
            public,
            name: name.into(),
            port,
            platform: platform_name().into(),
        }));
        let private = state.configuration.private;
        notify(Event::Paired(state.configuration.peers.clone()));
        let shared = Arc::new(Mutex::new(state));
        let options = Arc::new(Mutex::new(options));
        let (files, file_wakes) = mpsc::sync_channel(1);
        let (name_updates, pending_names) = mpsc::sync_channel(1);
        let hub = Arc::new(Hub {
            private,
            public,
            shared: shared.clone(),
            history: path.with_file_name("history.sqlite3"),
            notify: notify.clone(),
            options: options.clone(),
            workers: Mutex::new(HashMap::new()),
            files: files.clone(),
            stopping: AtomicBool::new(false),
            seen: Mutex::new(HashMap::new()),
            probes: AtomicU64::new(0),
            pairing: Mutex::new(PairingWindow::default()),
            joining: Mutex::new(None),
            reach: Mutex::new(HashMap::new()),
            internet: Mutex::new(None),
            internet_until: Mutex::new(None),
            internet_starting: Mutex::new(()),
            beacon_hints: Mutex::new(HashMap::new()),
            announce: name_updates.clone(),
            port,
        });
        let file_hub = hub.clone();
        thread::Builder::new()
            .name("device-files".into())
            .spawn(move || file_worker(&file_hub, &file_wakes))?;
        let _ = files.try_send(());

        let (closed, listeners_closed) = mpsc::channel();
        let beacon_hub = hub.clone();
        let beacon_closed = closed.clone();
        thread::Builder::new()
            .name("device-beacon".into())
            .spawn(move || {
                run_beacon(udp, &beacon_hub);
                let _ = beacon_closed.send(());
            })?;

        // Room for a burst (hellos and syncs from every paired device after a pairing or a
        // network change) while a pairing holds a worker; beyond that, connections are refused.
        let (incoming, connections) = mpsc::sync_channel(16);
        let connections = Arc::new(Mutex::new(connections));
        for _ in 0..CONNECTION_WORKERS {
            let (shared, connections, identity, notify, options, hub) = (
                shared.clone(),
                connections.clone(),
                identity.clone(),
                notify.clone(),
                options.clone(),
                hub.clone(),
            );
            thread::Builder::new()
                .name("device-connection".into())
                .spawn(move || {
                    let mut store = None;
                    loop {
                        let next = connections.lock().unwrap().recv();
                        let Ok((stream, address, _ticket)) = next else {
                            break;
                        };
                        let own = identity.lock().unwrap().clone();
                        let _ = accept(
                            stream,
                            address,
                            &own,
                            &shared,
                            &options,
                            notify.as_ref(),
                            &hub,
                            &mut store,
                        );
                    }
                })?;
        }
        let admission = Arc::new(Admission::default());
        let listener_hub = hub.clone();
        thread::Builder::new()
            .name("device-listener".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if listener_hub.stopped() {
                        break;
                    }
                    match stream {
                        Ok(stream) => {
                            // Everything from the internet endpoint shares 127.0.0.1; it only
                            // passes on paired devices, so it is not limited per address.
                            if let Ok(address) = stream.peer_addr()
                                && let Some(ticket) = admission.admit(address.ip())
                                    .or_else(|| {
                                        // Tests run every device on 127.0.0.1.
                                        let local_test = cfg!(test) && address.ip().to_canonical().is_loopback();
                                        (local_test || listener_hub.via_relay(address)).then(|| Ticket::unlimited(&admission))
                                    })
                            {
                                let _ = incoming.try_send((stream, address, ticket));
                            }
                        }
                        Err(_) => thread::sleep(Duration::from_millis(100)),
                    }
                }
                drop(listener);
                let _ = closed.send(());
            })?;

        let (name_identity, name_hub) = (identity.clone(), hub.clone());
        thread::Builder::new()
            .name("device-hello".into())
            .spawn(move || {
                while pending_names.recv().is_ok() && !name_hub.stopped() {
                    exchange_hellos(&name_hub, &name_identity);
                }
            })?;
        let _ = name_updates.try_send(());
        let (requests, commands) = mpsc::sync_channel(8);
        let command_identity = identity.clone();
        let (command_state, command_notify, command_hub) =
            (shared.clone(), notify.clone(), hub.clone());
        thread::Builder::new()
            .name("device-actions".into())
            .spawn(move || {
                for request in commands {
                    match request {
                        Request::OpenPairing => {
                            *command_hub.pairing.lock().unwrap() = PairingWindow {
                                until: Some(Instant::now() + PAIRING_WINDOW),
                                ..Default::default()
                            };
                            command_notify(Event::PairingLink(pair_link(port)));
                        }
                        Request::ClosePairing => {
                            command_hub.pairing.lock().unwrap().until = None;
                        }
                        Request::Join(target) => {
                            let (codes, typed) = mpsc::sync_channel(1);
                            if let Some(previous) = command_hub.joining.lock().unwrap().replace(codes) {
                                let _ = previous.try_send(None);
                            }
                            let own = command_identity.lock().unwrap().clone();
                            let (state, notify, hub) =
                                (command_state.clone(), command_notify.clone(), command_hub.clone());
                            let spawned = thread::Builder::new().name("device-join".into()).spawn(move || {
                                let result = join(&target, &typed, &private, &own, &state, notify.as_ref());
                                if let Ok((_, id)) = &result {
                                    hub.kick(id);
                                    hub.announce();
                                }
                                notify(Event::PairResult(
                                    result.map(|(device, _)| device).map_err(|error| error.to_string()),
                                ));
                            });
                            if spawned.is_err() {
                                command_notify(Event::PairResult(Err("Could not start pairing".into())));
                            }
                        }
                        Request::Code(code) => {
                            if let Some(codes) = command_hub.joining.lock().unwrap().as_ref() {
                                let _ = codes.try_send(Some(code));
                            }
                        }
                        Request::CancelJoin => {
                            if let Some(codes) = command_hub.joining.lock().unwrap().take() {
                                let _ = codes.try_send(None);
                            }
                        }
                        Request::Forget(id) => {
                            let result = command_state.lock().unwrap().forget(&id);
                            if result.is_ok()
                                && let Some(store) = command_hub.open_store(None)
                            {
                                let _ = sync::forget_peer(&store.connection, &id);
                            }
                            match result {
                                Ok(peers) => command_notify(Event::Paired(peers)),
                                Err(error) => command_notify(Event::Status(error.to_string())),
                            }
                        }
                    }
                }
            })?;

        hub.kick_all(None);
        Ok(Self {
            identity,
            name_updates,
            requests,
            listeners_closed: Mutex::new(listeners_closed),
            hub,
            port,
        })
    }

    pub fn rename(&self, name: &str) -> std::result::Result<(), &'static str> {
        self.identity.lock().unwrap().name = name.into();
        match self.name_updates.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(())) => Ok(()),
            Err(mpsc::TrySendError::Disconnected(())) => {
                Err("The device name service is unavailable.")
            }
        }
    }

    pub fn set_options(&self, options: Options) {
        *self.hub.options.lock().unwrap() = options;
    }

    /// Stops listening and syncing; pending changes are kept for the next start.
    pub fn stop(&self) {
        if self.hub.stopping.swap(true, Ordering::Relaxed) {
            return;
        }
        self.hub.workers.lock().unwrap().clear();
        let stopped = self.hub.internet.lock().unwrap().take();
        drop(stopped);
        let _ = self.hub.files.try_send(());
        self.hub.announce();
        // Wake both sockets so a background-service restart can bind the same port.
        if let Ok(wake) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) {
            let _ = wake.send_to(&[], (Ipv4Addr::LOCALHOST, self.port));
        }
        let _ = TcpStream::connect_timeout(
            &(Ipv4Addr::LOCALHOST, self.port).into(),
            Duration::from_millis(500),
        );
        // A platform callback may still be busy. Keep synchronous shutdown bounded.
        let closed = self.listeners_closed.lock().unwrap();
        let until = Instant::now() + Duration::from_millis(500);
        for _ in 0..2 {
            if closed.recv_timeout(until.saturating_duration_since(Instant::now())).is_err() {
                break;
            }
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Checks which paired devices are reachable now (updates `last_seen`).
    pub fn probe(&self) {
        self.hub.probes.fetch_add(1, Ordering::Relaxed);
        self.hub.kick_all(None);
    }

    /// Unix time of the last successful contact with a paired device.
    pub fn last_seen(&self, id: &str) -> Option<i64> {
        self.hub.seen.lock().unwrap().get(id).copied()
    }

    /// Whether the paired device answered the last attempt to reach it, recently.
    pub fn online(&self, id: &str) -> bool {
        self.hub.online(id)
    }

    /// Whether the last contact with the device went over the internet (relay).
    pub fn via_internet(&self, id: &str) -> bool {
        self.hub.online(id) && self.hub.reach(id).is_some_and(|reach| reach.internet)
    }

    pub fn peers(&self) -> Vec<Peer> {
        self.hub.shared.lock().unwrap().configuration.peers.clone()
    }

    /// Call after any local history change (capture, add, edit, pin, delete):
    /// delivers it to every paired device, now or as soon as each is reachable.
    pub fn changed(&self) {
        self.hub.kick_all(None);
    }

    pub fn request(&self, request: Request) -> std::result::Result<(), &'static str> {
        self.requests
            .try_send(request)
            .map_err(|_| "Device service is busy. Try again.")
    }
}

impl Drop for Devices {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Connects to whichever address answers first (the first one gets a short head start).
fn connect_any(candidates: &[SocketAddr]) -> Result<(TcpStream, SocketAddr)> {
    let (results, received) = mpsc::channel();
    // Set once one address answers: the others that have not started yet stay quiet.
    let done = Arc::new(AtomicBool::new(false));
    for (index, address) in candidates.iter().copied().enumerate() {
        let results = results.clone();
        let done = done.clone();
        thread::Builder::new().name("device-connect".into()).spawn(move || {
            if index > 0 {
                thread::sleep(Duration::from_millis(150));
                if done.load(Ordering::Relaxed) {
                    return;
                }
            }
            let _ = results.send(TcpStream::connect_timeout(&address, DIRECT_TIMEOUT).map(|stream| (stream, address)));
        })?;
    }
    drop(results);
    let mut last = None;
    for result in received {
        match result {
            Ok(connected) => {
                done.store(true, Ordering::Relaxed);
                return Ok(connected);
            }
            Err(error) => last = Some(error),
        }
    }
    Err(last.map_or_else(|| "No address for this device".into(), Into::into))
}

fn listen_tcp(port: u16) -> Result<TcpListener> {
    let address: SocketAddr = (std::net::Ipv6Addr::UNSPECIFIED, port).into();
    let dual_stack = (|| {
        let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
        socket.set_only_v6(false)?;
        socket.set_reuse_address(true)?;
        socket.bind(&address.into())?;
        socket.listen(16)?;
        Ok::<_, io::Error>(TcpListener::from(socket))
    })();
    Ok(dual_stack.or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)))?)
}

/// Sends the private beacon now and then (and at once when this device's addresses
/// change) and follows paired devices that announce a new address.
fn run_beacon(socket: UdpSocket, hub: &Arc<Hub>) {
    let _ = socket.set_broadcast(true);
    let own = hub.public;
    let mut next_send = Instant::now();
    let mut addresses = String::new();
    let mut next_check = Instant::now();
    let mut next_probe = Instant::now() + AWAY_PROBE;
    let mut recent: HashMap<beacon::Nonce, Instant> = HashMap::new();
    // Receiving keys per paired device, rebuilt when the peer list changes.
    let mut keys: Vec<(Key, Key, Key)> = Vec::new();
    let mut known: Vec<Key> = Vec::new();
    let mut buffer = [0; beacon::SIZE + 1];
    while !hub.stopped() {
        let peers = hub.shared.lock().unwrap().configuration.peers.clone();
        let publics: Vec<Key> = peers.iter().map(|peer| peer.identity.public).collect();
        if publics != known {
            keys = publics
                .iter()
                .filter_map(|public| {
                    Some((
                        *public,
                        beacon::key(&hub.private, public, &own)?,
                        beacon::key(&hub.private, public, public)?,
                    ))
                })
                .collect();
            known = publics;
            next_send = Instant::now();
        }
        let now = Instant::now();
        if now >= next_check {
            next_check = now + ADDRESS_CHECK;
            let current = local_ipv4_addresses();
            if current != addresses {
                // New network: look for paired devices and tell them where this one is.
                let first = addresses.is_empty();
                addresses = current;
                next_send = now;
                if !first {
                    hub.announce();
                    hub.probes.fetch_add(1, Ordering::Relaxed);
                    hub.kick_all(None);
                }
            }
        }
        let searching = peers.iter().any(|peer| !hub.online(&peer.id()));
        if now >= next_send && !keys.is_empty() {
            next_send = now + if searching { BEACON_SEARCHING } else { BEACON_IDLE };
            let sending: Vec<Key> = keys.iter().map(|(_, send, _)| *send).collect();
            let ports: BTreeSet<u16> = peers.iter().map(|peer| peer.identity.port).collect();
            for packet in beacon::packets(&sending, beacon::minute()) {
                for (_, address) in local_interfaces() {
                    if let Some(broadcast) = address.broadcast {
                        for port in &ports {
                            let _ = socket.send_to(&packet, (broadcast, *port));
                        }
                    }
                }
            }
        }
        if now >= next_probe {
            // Devices out of contact are checked now and then, so "online" stays accurate and
            // the internet route starts when a device can only be reached that way.
            next_probe = now + AWAY_PROBE;
            // Also devices that are online but quiet, so a reachable device never ages into
            // "offline" (one short connection each, every few minutes).
            let quiet = |id: &String| hub.reach(id).is_none_or(|reach| now_seconds() - reach.at >= AWAY_PROBE.as_secs() as i64 - 5);
            let away: Vec<String> = peers.iter().map(Peer::id).filter(quiet).collect();
            if !away.is_empty() {
                hub.probes.fetch_add(1, Ordering::Relaxed);
                for id in away {
                    hub.kick(&id);
                }
            }
        }
        hub.idle_internet();
        // Sleep until the next thing to do (or a beacon arrives), not on a fixed tick.
        let wake = next_check.min(next_probe);
        let wake = if keys.is_empty() { wake } else { wake.min(next_send) };
        let wait = wake.saturating_duration_since(Instant::now()).clamp(Duration::from_millis(200), ADDRESS_CHECK);
        let _ = socket.set_read_timeout(Some(wait));
        let (length, source) = match socket.recv_from(&mut buffer) {
            Ok(received) => received,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            // Some platforms report ICMP errors from earlier sends here.
            Err(_) => {
                thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        let packet = &buffer[..length];
        let Some(nonce) = beacon::nonce(packet) else {
            continue;
        };
        if recent.get(&nonce).is_some_and(|at| at.elapsed() < Duration::from_secs(180)) {
            continue;
        }
        let minute = beacon::minute();
        if let Some((public, _, _)) = keys
            .iter()
            .find(|(_, _, receive)| beacon::matches(receive, packet, minute))
        {
            recent.retain(|_, at| at.elapsed() < Duration::from_secs(180));
            if recent.len() >= 4096 { continue; }
            recent.insert(nonce, Instant::now());
            // Only a hint: the address becomes the device's once a handshake there succeeds.
            let id = hex(public);
            if let Some(port) = peers.iter().find(|peer| peer.identity.public == *public).map(|peer| peer.identity.port) {
                let mut hint = source;
                hint.set_ip(source.ip().to_canonical());
                hint.set_port(port);
                if !hint.ip().is_loopback() && !hint.ip().is_unspecified() {
                    hub.beacon_hints.lock().unwrap().insert(id.clone(), hint);
                }
            }
            hub.kick(&id);
        }
    }
}

pub fn local_interfaces() -> Vec<(String, if_addrs::Ifv4Addr)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(address) if !address.is_loopback() => {
                Some((interface.name, address))
            }
            _ => None,
        })
        .collect()
}

/// Crockford base32: no I, L, O or U, so codes survive being read aloud.
const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_CHARS: usize = 6;

fn generate_code() -> Result<String> {
    let mut random = [0; CODE_CHARS];
    getrandom::fill(&mut random)?;
    Ok(random
        .iter()
        .map(|byte| CODE_ALPHABET[(*byte & 31) as usize] as char)
        .collect())
}

/// Link encoded in the pairing QR code: where to reach this device. It holds no secret;
/// the one-time code shown after scanning is what proves the person is in front of it.
pub fn pair_link(port: u16) -> String {
    let hosts: Vec<String> = local_interfaces()
        .into_iter()
        .map(|(_, address)| address.ip.to_string())
        .take(6)
        .collect();
    format!("featherclip:pair?v=3&a={}&p={port}", hosts.join(","))
}

/// Reads a scanned pairing link: the addresses to try, in order.
pub fn parse_pair_link(text: &str) -> Option<Vec<SocketAddr>> {
    let query = text.trim().strip_prefix("featherclip:pair?")?;
    let mut hosts = Vec::new();
    let mut port = DEFAULT_PORT;
    let mut version = None;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=')?;
        match key {
            "v" => version = Some(value),
            "a" => {
                hosts = value
                    .split(',')
                    .filter_map(|host| host.parse::<IpAddr>().ok())
                    .take(6)
                    .collect()
            }
            "p" => port = value.parse().ok().filter(|port| *port != 0)?,
            _ => {}
        }
    }
    (version == Some("3") && !hosts.is_empty())
        .then(|| hosts.into_iter().map(|host| SocketAddr::new(host, port)).collect())
}

/// Upper case, no separators; O→0 and I/L→1, as people read them.
pub fn canonical_code(code: &str) -> Option<String> {
    let mut canonical = String::with_capacity(CODE_CHARS);
    for character in code.trim().chars() {
        let character = match character.to_ascii_uppercase() {
            '-' | ' ' => continue,
            'O' => '0',
            'I' | 'L' => '1',
            other if other.is_ascii() && CODE_ALPHABET.contains(&(other as u8)) => other,
            _ => return None,
        };
        canonical.push(character);
    }
    (canonical.len() == CODE_CHARS).then_some(canonical)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(encoded, "{byte:02x}");
    }
    encoded
}

pub fn local_ipv4_addresses() -> String {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|interface| !interface.is_loopback())
        .filter_map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(address) => Some(address.ip.to_string()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Pairing links are never stored or synced.
pub fn is_pairing_code(clip: &Clip) -> bool {
    [&clip.body, &clip.search_text]
        .into_iter()
        .any(|text| parse_pair_link(text).is_some())
}

fn addresses(host: &str, port: u16) -> Result<Vec<SocketAddr>> {
    let host = host.trim();
    if host.is_empty() || host.len() > 253 {
        return Err("Enter an IP address or hostname".into());
    }
    if let Ok(address) = host.parse::<SocketAddr>() {
        return if address.port() == 0 {
            Err("Enter a port between 1 and 65535.".into())
        } else {
            Ok(vec![address])
        };
    }
    if let Ok(ip) = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<std::net::IpAddr>()
    {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let address = if host.contains(':') {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    };
    let addresses: Vec<_> = address
        .to_socket_addrs()?
        .filter(|endpoint| endpoint.port() != 0)
        .take(4)
        .collect();
    if addresses.is_empty() {
        return Err("The hostname did not resolve to an IP address".into());
    }
    Ok(addresses)
}

/// Joining device: reach the device showing the QR code, wait for the person to type
/// the code it then shows, and exchange identities.
fn join(
    target: &str,
    typed: &Receiver<Option<String>>,
    private: &Key,
    own: &Identity,
    shared: &Shared,
    notify: &Notify,
) -> Result<(PairedDevice, String)> {
    let candidates = match parse_pair_link(target) {
        Some(candidates) => candidates,
        None => addresses(target, DEFAULT_PORT)?,
    };
    let (pairing, address) = candidates
        .into_iter()
        .find_map(|address| Pairing::open(address).ok().map(|pairing| (pairing, address)))
        .ok_or("Could not reach the other device. Open Pairing there and check that both devices share a network.")?;
    notify(Event::EnterCode);
    let code = loop {
        match typed.recv_timeout(Duration::from_secs(120)) {
            Ok(Some(code)) => match canonical_code(&code) {
                Some(code) => break code,
                None => notify(Event::Status("Enter the 6-character code".into())),
            },
            Ok(None) | Err(_) => return Err("Pairing cancelled".into()),
        }
    };
    let (mut channel, remote) = pairing.join(private, &code)?;
    if remote == own.public {
        return Err("Choose another device to pair with".into());
    }
    channel.send(&serde_json::to_vec(own)?)?;
    let response = read_pair_announcement(&mut channel, remote)?;
    let name = response.identity.name.clone();
    let (peers, may_inherit) = {
        let mut state = shared.lock().unwrap();
        let first_peer = state.configuration.peers.is_empty();
        (state.register(response.identity, address)?, first_peer)
    };
    notify(Event::Paired(peers));
    Ok((
        PairedDevice {
            name,
            settings: response.settings.filter(|_| may_inherit),
        },
        hex(&remote),
    ))
}

/// Device showing the QR code: one joining device at a time, a fresh code for each,
/// and the session closes after repeated wrong codes.
fn show_code(
    mut pairing: Pairing,
    address: SocketAddr,
    own: &Identity,
    shared: &Shared,
    options: &Mutex<Options>,
    notify: &Notify,
    hub: &Arc<Hub>,
) -> Result<()> {
    {
        let mut window = hub.pairing.lock().unwrap();
        if !window.open() || window.busy {
            return Err("Not accepting new devices".into());
        }
        window.busy = true;
        if let Some(wait) = window.retry_after.and_then(|at| at.checked_duration_since(Instant::now())) {
            drop(window);
            thread::sleep(wait);
        }
    }
    struct Busy<'a>(&'a Hub);
    impl Drop for Busy<'_> {
        fn drop(&mut self) {
            self.0.pairing.lock().unwrap().busy = false;
            (self.0.notify)(Event::ShowCode(None));
        }
    }
    let _busy = Busy(hub);
    let code = generate_code()?;
    let until = Instant::now() + CODE_LIFETIME;
    notify(Event::ShowCode(Some(code.clone())));
    pairing.ready()?;
    let (mut channel, remote) = match pairing.show(&hub.private, &code, until) {
        Ok(result) => result,
        Err(error) => {
            let mut window = hub.pairing.lock().unwrap();
            window.failures += 1;
            if window.failures >= MAX_FAILED_CODES {
                window.until = None;
                drop(window);
                notify(Event::PairingClosed);
                notify(Event::Status(format!("Pairing closed after {MAX_FAILED_CODES} failed attempts. Open it again to retry.")));
            } else {
                window.retry_after = Some(Instant::now() + FAILED_CODE_PAUSE);
            }
            return Err(error);
        }
    };
    if remote == own.public {
        return Err("Cannot pair a device with itself".into());
    }
    let identity = read_pair_announcement(&mut channel, remote)?.identity;
    let name = identity.name.clone();
    let peers = shared.lock().unwrap().register(identity, address)?;
    hub.pairing.lock().unwrap().until = None;
    notify(Event::Paired(peers));
    let announcement = PairAnnouncement {
        identity: own.clone(),
        settings: Some(options.lock().unwrap().preferences.clone()),
    };
    channel.send(&serde_json::to_vec(&announcement)?)?;
    notify(Event::PairedWith(name));
    hub.kick(&hex(&remote));
    hub.announce();
    Ok(())
}

fn read_pair_announcement(channel: &mut Channel, remote: Key) -> Result<PairAnnouncement> {
    let announcement: PairAnnouncement =
        serde_json::from_slice(&channel.receive(MAX_PAIR_ANNOUNCEMENT)?)?;
    let identity = &announcement.identity;
    if identity.public != remote || !identity.valid() {
        return Err("The other device supplied an invalid identity".into());
    }
    Ok(announcement)
}

#[allow(clippy::too_many_arguments)]
fn accept(
    stream: TcpStream,
    address: SocketAddr,
    own: &Identity,
    shared: &Shared,
    options: &Mutex<Options>,
    notify: &Notify,
    hub: &Arc<Hub>,
    store: &mut Option<Store>,
) -> Result<()> {
    let (mut channel, remote) = match Channel::accept(stream, &hub.private)? {
        Incoming::Pair(pairing) => {
            return show_code(pairing, address, own, shared, options, notify, hub);
        }
        Incoming::Sync(channel, remote) => (channel, remote),
    };
    if remote == own.public {
        return Err("Cannot connect a device to itself".into());
    }
    let id = hex(&remote);
    if hub.peer(&id).is_none() {
        return Err("Clipboard sender is not paired".into());
    }
    let internet = hub.via_relay(address);
    if !internet {
        hub.learn_address(remote, address, None);
    }
    hub.record(&id, true, internet);
    // The peer is reachable: deliver anything waiting for it.
    hub.kick(&id);
    let kind = String::from_utf8(channel.receive(8)?)?;
    match kind.as_str() {
        "hello" => {
            let hello: Hello = serde_json::from_slice(&channel.receive(MAX_HELLO_BYTES)?)?;
            apply_hello(shared, remote, hello, notify)?;
            channel.send(&serde_json::to_vec(&own_hello(hub, &own.name))?)?;
        }
        // FeatherClip 0.6.0 and earlier.
        "name" => {
            let name = read_name(&mut channel)?;
            update_peer_name(shared, remote, name, notify)?;
            channel.send(own.name.as_bytes())?;
        }
        "sync2" => {
            let store = open_store(store, hub)?;
            let applied = sync::receive(&mut channel, store, &id)?;
            if applied.changed {
                notify(Event::Changed);
                hub.kick_all(Some(&id));
            }
            if let Some(clip) = sync::clipboard_clip(store, &applied) {
                notify(Event::Clipboard(clip));
            }
            if applied.files_queued {
                let _ = hub.files.try_send(());
            }
        }
        "file" => sync::serve_file(&mut channel, open_store(store, hub)?)?,
        _ => return Err("Unsupported request".into()),
    }
    Ok(())
}

fn open_store<'a>(store: &'a mut Option<Store>, hub: &Hub) -> Result<&'a Store> {
    if store.is_none() {
        *store = Some(Store::open(&hub.history)?);
    }
    Ok(store.as_ref().unwrap())
}

fn read_name(channel: &mut Channel) -> Result<String> {
    let name = String::from_utf8(channel.receive(MAX_NAME_BYTES)?)?;
    if !valid_name(&name) {
        return Err("The peer supplied an invalid device name".into());
    }
    Ok(name)
}

fn update_peer_name(shared: &Shared, remote: Key, name: String, notify: &Notify) -> Result<()> {
    let peers = {
        let mut state = shared.lock().unwrap();
        let index = state
            .configuration
            .peers
            .iter()
            .position(|peer| peer.identity.public == remote)
            .ok_or("Device is no longer paired")?;
        if state.configuration.peers[index].identity.name == name {
            return Ok(());
        }
        state.update(|peers| peers[index].identity.name = name)?
    };
    notify(Event::Paired(peers));
    Ok(())
}

/// What paired devices tell each other at start, on rename and when their addresses
/// change: the name, where they can be reached, and their internet endpoint id.
#[derive(Deserialize, Serialize)]
struct Hello {
    name: String,
    #[serde(default)]
    addresses: Vec<SocketAddr>,
    #[serde(default)]
    internet: Option<String>,
}

const MAX_HELLO_BYTES: usize = 4096;

fn own_hello(hub: &Hub, name: &str) -> Hello {
    Hello {
        name: name.to_owned(),
        addresses: advertised_addresses(hub.port),
        internet: Some(hex(&relay::endpoint_id(&hub.private))),
    }
}

/// Every address this device can be reached at: LAN and VPN (Tailscale) IPv4 and
/// non-link-local IPv6.
fn advertised_addresses(port: u16) -> Vec<SocketAddr> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|interface| !interface.is_loopback())
        .filter_map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(address) => Some(IpAddr::V4(address.ip)),
            if_addrs::IfAddr::V6(address) if (address.ip.segments()[0] & 0xffc0) != 0xfe80 => {
                Some(IpAddr::V6(address.ip))
            }
            _ => None,
        })
        .map(|ip| SocketAddr::new(ip, port))
        .take(MAX_ADDRESSES)
        .collect()
}

fn unhex(text: &str) -> Option<Key> {
    let bytes: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(|index| text.get(index..index + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok()))
        .collect::<Option<_>>()?;
    bytes.try_into().ok()
}

fn apply_hello(shared: &Shared, remote: Key, hello: Hello, notify: &Notify) -> Result<()> {
    if !valid_name(&hello.name) {
        return Err("The peer supplied an invalid device name".into());
    }
    let peers = {
        let mut state = shared.lock().unwrap();
        let index = state
            .configuration
            .peers
            .iter()
            .position(|peer| peer.identity.public == remote)
            .ok_or("Device is no longer paired")?;
        let current = &state.configuration.peers[index];
        let port = current.identity.port;
        let mut updated = current.clone();
        updated.identity.name = hello.name;
        updated.internet = hello.internet.as_deref().and_then(unhex).or(current.internet);
        for mut address in hello.addresses.into_iter().take(MAX_ADDRESSES) {
            address.set_ip(address.ip().to_canonical());
            address.set_port(port);
            let usable = !address.ip().is_loopback() && !address.ip().is_unspecified();
            if usable && address != updated.address && !updated.addresses.contains(&address) {
                updated.addresses.push(address);
            }
        }
        updated.addresses.truncate(MAX_ADDRESSES);
        let changed = updated.identity.name != current.identity.name
            || updated.internet != current.internet
            || updated.addresses != current.addresses;
        if !changed {
            return Ok(());
        }
        state.update(|peers| peers[index] = updated)?
    };
    notify(Event::Paired(peers));
    Ok(())
}

fn exchange_hellos(hub: &Arc<Hub>, own: &Mutex<Identity>) {
    let peers = hub.shared.lock().unwrap().configuration.peers.clone();
    for peer in peers {
        let name = own.lock().unwrap().name.clone();
        let result = (|| -> Result<()> {
            let (mut channel, internet) = hub.connect(&peer)?;
            hub.record(&peer.id(), true, internet);
            channel.send(b"hello")?;
            channel.send(&serde_json::to_vec(&own_hello(hub, &name))?)?;
            let hello: Hello = serde_json::from_slice(&channel.receive(MAX_HELLO_BYTES)?)?;
            apply_hello(&hub.shared, peer.identity.public, hello, hub.notify.as_ref())
        })();
        // Offline devices hear it the next time this device's addresses change or it starts.
        let _ = result;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn test_png(width: u32, height: u32, shade: u8) -> Vec<u8> {
        let mut pixels = image::RgbaImage::new(width, height);
        for (x, y, pixel) in pixels.enumerate_pixels_mut() {
            *pixel = image::Rgba([shade, (x * 30) as u8, (y * 40) as u8, 255]);
        }
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(pixels)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png
    }

    fn unused_port() -> u16 {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    fn event<T>(receiver: &mpsc::Receiver<Event>, select: impl Fn(Event) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let event = receiver
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("expected device event");
            if let Some(value) = select(event) {
                return value;
            }
        }
    }

    #[test]
    fn rejects_spoofing_names_and_limits_connections_per_address() {
        assert!(valid_name("Studio laptop"));
        assert!(!valid_name("Laptop\u{202e}potpaL"));
        assert!(!valid_name("Line\nbreak"));
        let admission = Arc::new(Admission::default());
        let address: IpAddr = "192.0.2.7".parse().unwrap();
        let first = admission.admit(address).unwrap();
        let _second = admission.admit(address).unwrap();
        let _third = admission.admit(address).unwrap();
        assert!(admission.admit(address).is_none());
        assert!(admission.admit("192.0.2.8".parse().unwrap()).is_some());
        drop(first);
        assert!(admission.admit(address).is_some());
    }

    #[test]
    fn pairs_persists_and_syncs_only_trusted_devices() -> Result<()> {
        let root = tempfile::tempdir()?;
        fs::create_dir_all(root.path().join("client"))?;
        fs::create_dir_all(root.path().join("server"))?;
        let client_path = root.path().join("client/devices.json");
        let server_path = root.path().join("server/devices.json");
        let source_store = Store::open(&root.path().join("server/history.sqlite3"))?;
        source_store.set_preference("auto-ocr", false)?;
        source_store.set_value("dock-height", "420")?;
        source_store.set_value("sync-port", "12222")?;
        let mut client_store = Store::open(&root.path().join("client/history.sqlite3"))?;
        let server_port = unused_port();
        let client_port = unused_port();
        let (server_tx, server_rx) = mpsc::channel();
        let (client_tx, client_rx) = mpsc::channel();
        let server = Devices::listen(
            &server_path,
            "Server",
            server_port,
            Options::from_store(&source_store),
            Arc::new(move |event| {
                let _ = server_tx.send(event);
            }),
        )?;
        let client = Devices::listen(
            &client_path,
            "Client",
            client_port,
            Options::from_store(&client_store),
            Arc::new(move |event| {
                let _ = client_tx.send(event);
            }),
        )?;
        let server_address: SocketAddr = (Ipv4Addr::LOCALHOST, server_port).into();
        let client_public = State::open(&client_path)?.configuration.public;
        let server_public = State::open(&server_path)?.configuration.public;

        // Not accepting new devices until the Pairing screen opens.
        assert!(Pairing::open(server_address).is_err());

        let (unknown_private, _) = crate::peer_transport::keys()?;
        let stranger = tempfile::tempdir()?;
        let stranger_store = Store::open(&stranger.path().join("history.sqlite3"))?;
        stranger_store.capture(&Clip::text("Unpaired text".into()))?;
        let attempt = Channel::connect(server_address, &unknown_private, server_public)
            .and_then(|(mut channel, _)| sync::push(&mut channel, &stranger_store, "server"));
        assert!(attempt.is_err());

        let open = || {
            server.request(Request::OpenPairing).unwrap();
            let link = event(&server_rx, |event| match event {
                Event::PairingLink(link) => Some(link),
                _ => None,
            });
            assert!(is_pairing_code(&Clip::text(link.clone())));
            assert!(parse_pair_link(&link).is_some());
        };
        let attempt = |code: Option<&str>| {
            client.request(Request::Join(server_address.to_string())).unwrap();
            let shown = event(&server_rx, |event| match event {
                Event::ShowCode(Some(code)) => Some(code),
                _ => None,
            });
            event(&client_rx, |event| matches!(event, Event::EnterCode).then_some(()));
            let typed = code.map_or(shown.to_lowercase(), |code| {
                // A wrong code that still has the right shape.
                if canonical_code(code) == Some(shown.clone()) { "ZZZZZZ".into() } else { code.into() }
            });
            client.request(Request::Code(typed)).unwrap();
            event(&client_rx, |event| match event {
                Event::PairResult(result) => Some(result),
                _ => None,
            })
        };

        // Enough wrong codes close pairing (3 in tests, 20 in the app); nothing is paired.
        open();
        for _ in 0..3 {
            assert!(attempt(Some("000000")).is_err());
        }
        event(&server_rx, |event| matches!(event, Event::PairingClosed).then_some(()));
        assert!(Pairing::open(server_address).is_err());
        assert!(State::open(&server_path)?.configuration.peers.is_empty());

        open();
        let joined = attempt(None).unwrap();
        event(&server_rx, |event| match event {
            Event::PairedWith(name) => {
                assert_eq!(name, "Client");
                Some(())
            }
            _ => None,
        });
        assert_eq!(joined.name, "Server");
        let profile = joined.settings.expect("first pairing inherits settings");
        assert!(client_store.inherit_preferences(&profile)?);
        assert!(!client_store.preference("auto-ocr", true));
        assert_eq!(client_store.value("dock-height").as_deref(), Some("420"));
        assert_eq!(client_store.value("sync-port"), None);
        assert!(!client_store.inherit_preferences(&profile)?);
        assert_eq!(
            State::open(&server_path)?.configuration.peers[0].name(),
            "Client"
        );
        assert_eq!(
            State::open(&client_path)?.configuration.peers[0].name(),
            "Server"
        );
        // Pairing closed after one device.
        assert!(Pairing::open(server_address).is_err());

        client.rename("Studio laptop")?;
        let renamed = event(&server_rx, |event| match event {
            Event::Paired(peers) if peers.iter().any(|peer| peer.name() == "Studio laptop") => {
                Some(peers)
            }
            _ => None,
        });
        assert_eq!(renamed[0].id(), hex(&client_public));
        assert_eq!(
            State::open(&server_path)?.configuration.peers[0].name(),
            "Studio laptop"
        );
        let server_store = Store::open(&root.path().join("server/history.sqlite3"))?;
        assert!(server_store.search("Unpaired", None)?.is_empty());
        client_store.capture(&Clip::text("Paired text".into()))?;
        client.changed();
        let incoming = event(&server_rx, |event| match event {
            Event::Clipboard(clip) => Some(clip),
            _ => None,
        });
        assert_eq!(incoming.body, "Paired text");
        assert_eq!(server_store.search("Paired", None)?.len(), 1);

        let png = test_png(3, 2, 40);
        server_store.insert(&Clip::image(png.clone(), "PNG image".into()))?;
        server.changed();
        let received = event(&client_rx, |event| match event {
            Event::Clipboard(clip) => Some(clip),
            _ => None,
        });
        assert_eq!(received.image, Some(png));

        client.request(Request::Forget(hex(&server_public)))?;
        let peers = event(&client_rx, |event| match event {
            Event::Paired(peers) => Some(peers),
            _ => None,
        });
        assert!(peers.is_empty());
        assert!(State::open(&client_path)?.configuration.peers.is_empty());
        Ok(())
    }
}
