//! Sync over the internet when paired devices cannot reach each other directly (phone on
//! mobile data, laptop on another Wi-Fi, no Tailscale): an iroh endpoint tries a direct
//! path through NAT (hole punching) and otherwise passes traffic through n0's public relay
//! servers.
//!
//! The relay only ever carries the usual Noise IK sync connection, so clips stay end-to-end
//! encrypted and authenticated with the device keys exchanged at pairing; the relay and
//! n0's address lookup only see iroh endpoint ids, IP addresses and timing. Connections are
//! accepted only from the iroh ids of paired devices, and the endpoint runs only while a
//! paired device is out of direct reach (see `devices`), so it costs nothing at home.
//!
//! Each QUIC stream is bridged to an ordinary local TCP connection, so the sync code stays
//! the same for every route.

use crate::history::Result;
use crate::peer_transport::Key;
use iroh::{
    Endpoint, EndpointId, SecretKey,
    endpoint::{Connection, RecvStream, SendStream, presets},
};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const ALPN: &[u8] = b"featherclip/sync/2";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// The iroh secret for this device, derived from its device key (nothing new to store).
pub fn secret(device_private: &Key) -> Key {
    blake3::derive_key("FeatherClip 3 internet endpoint key", device_private)
}

/// The iroh endpoint id other devices dial to reach this device over the internet.
pub fn endpoint_id(device_private: &Key) -> Key {
    *SecretKey::from_bytes(&secret(device_private)).public().as_bytes()
}

pub struct Relay {
    runtime: tokio::runtime::Runtime,
    endpoint: Endpoint,
    /// Local addresses of the connections this endpoint makes to the sync listener, so the
    /// listener can tell them from other local connections.
    bridged: Arc<Mutex<HashSet<SocketAddr>>>,
}

impl Relay {
    /// Binds the endpoint and serves paired devices (`allowed`) by passing their streams to
    /// this device's own sync listener on `local_port`.
    pub fn start(
        device_private: &Key,
        local_port: u16,
        allowed: Arc<dyn Fn(&Key) -> bool + Send + Sync>,
    ) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("featherclip-internet")
            .enable_all()
            .build()?;
        let secret = SecretKey::from_bytes(&secret(device_private));
        let endpoint = runtime.block_on(
            Endpoint::builder(presets::N0)
                .secret_key(secret)
                .alpns(vec![ALPN.to_vec()])
                .bind(),
        )?;
        // A home relay first, so this device can be dialled (and its address published).
        runtime.block_on(async {
            let _ = tokio::time::timeout(Duration::from_secs(5), endpoint.online()).await;
        });
        let accepting = endpoint.clone();
        let bridged: Arc<Mutex<HashSet<SocketAddr>>> = Arc::default();
        let serving = bridged.clone();
        // Acquire capacity before spawning work or opening a local socket.
        let sessions = Arc::new(tokio::sync::Semaphore::new(16));
        let streams = Arc::new(tokio::sync::Semaphore::new(6));
        runtime.spawn(async move {
            while let Some(incoming) = accepting.accept().await {
                let Ok(session) = sessions.clone().try_acquire_owned() else {
                    incoming.refuse();
                    continue;
                };
                let streams = streams.clone();
                let allowed = allowed.clone();
                let serving = serving.clone();
                tokio::spawn(async move {
                    let _session = session;
                    let Ok(Ok(connection)) = tokio::time::timeout(CONNECT_TIMEOUT, incoming).await else {
                        return;
                    };
                    if !allowed(connection.remote_id().as_bytes()) {
                        connection.close(0u32.into(), b"not paired");
                        return;
                    }
                    while let Ok((send, receive)) = connection.accept_bi().await {
                        if !allowed(connection.remote_id().as_bytes()) {
                            connection.close(0u32.into(), b"not paired");
                            break;
                        }
                        let Ok(permit) = streams.clone().try_acquire_owned() else {
                            connection.close(0u32.into(), b"busy");
                            break;
                        };
                        let connection = connection.clone();
                        let serving = serving.clone();
                        tokio::spawn(async move {
                            let _permit = permit;
                            let Ok(socket) = tokio::net::TcpSocket::new_v4() else {
                                return;
                            };
                            if socket.bind(SocketAddr::from(([127, 0, 0, 1], 0))).is_err() {
                                return;
                            }
                            let Ok(source) = socket.local_addr() else {
                                return;
                            };
                            serving.lock().unwrap().insert(source);
                            let address = SocketAddr::from(([127, 0, 0, 1], local_port));
                            if let Ok(local) = socket.connect(address).await {
                                bridge(local, send, receive, connection).await;
                            }
                            serving.lock().unwrap().remove(&source);
                        });
                    }
                });
            }
        });
        Ok(Self { runtime, endpoint, bridged })
    }

    /// Whether a connection to the sync listener from `address` came through this endpoint.
    pub fn carries(&self, address: SocketAddr) -> bool {
        let address = SocketAddr::new(address.ip().to_canonical(), address.port());
        self.bridged.lock().unwrap().contains(&address)
    }

    /// Opens a stream to a paired device's endpoint and returns a local TCP connection
    /// carrying it.
    pub fn connect(&self, remote: &Key) -> Result<std::net::TcpStream> {
        let id = EndpointId::from_bytes(remote)?;
        let endpoint = self.endpoint.clone();
        let (connection, send, receive) = self.runtime.block_on(async move {
            tokio::time::timeout(CONNECT_TIMEOUT, async move {
                let connection = endpoint.connect(id, ALPN).await?;
                let (send, receive) = connection.open_bi().await?;
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>((connection, send, receive))
            })
            .await
            .map_err(|_| "The device could not be reached over the internet")?
        }).map_err(|error| error.to_string())?;
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        let address = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let listener = {
            let _context = self.runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        self.runtime.spawn(async move {
            if let Ok(Ok((local, _))) = tokio::time::timeout(Duration::from_secs(10), listener.accept()).await {
                bridge(local, send, receive, connection).await;
            }
        });
        Ok(std::net::TcpStream::connect_timeout(&address, Duration::from_secs(3))?)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        let endpoint = self.endpoint.clone();
        let _ = self.runtime.block_on(async move {
            tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await
        });
    }
}

/// Copies both ways until each side finishes; the QUIC connection lives as long as this.
async fn bridge(local: tokio::net::TcpStream, mut send: SendStream, mut receive: RecvStream, connection: Connection) {
    let (mut local_read, mut local_write) = local.into_split();
    let upload = async {
        let _ = tokio::io::copy(&mut local_read, &mut send).await;
        let _ = send.finish();
    };
    let download = async {
        let _ = tokio::io::copy(&mut receive, &mut local_write).await;
        let _ = local_write.shutdown().await;
    };
    tokio::join!(upload, download);
    // Let the last bytes reach the other side before the connection is dropped.
    let _ = tokio::time::timeout(Duration::from_secs(2), send.stopped()).await;
    drop(connection);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// Needs internet access: cargo test -p featherclip-core relay -- --ignored
    #[test]
    #[ignore]
    fn carries_a_stream_between_two_devices_over_the_internet() {
        let (a_private, _) = crate::peer_transport::keys().unwrap();
        let (b_private, _) = crate::peer_transport::keys().unwrap();
        let echo = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let echo_port = echo.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = echo.accept().unwrap();
            let mut buffer = [0; 5];
            stream.read_exact(&mut buffer).unwrap();
            stream.write_all(&buffer).unwrap();
        });
        let a_id = endpoint_id(&a_private);
        let b = Relay::start(&b_private, echo_port, Arc::new(move |id: &Key| *id == a_id)).unwrap();
        let a = Relay::start(&a_private, 1, Arc::new(|_: &Key| false)).unwrap();
        // Let B's address reach n0's lookup service.
        std::thread::sleep(Duration::from_secs(5));
        let mut stream = a.connect(&endpoint_id(&b_private)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        stream.write_all(b"hello").unwrap();
        let mut reply = [0; 5];
        stream.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"hello");
        drop(b);
    }
}
