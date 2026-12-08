use crate::history::Result;
use snow::{Builder, HandshakeState, TransportState};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};

const MAX_RECORD: usize = u16::MAX as usize;
const MAX_PAYLOAD: usize = MAX_RECORD - 16;
const PAIR: &[u8] = b"FC3P";
const SYNC: &[u8] = b"FC2S";
const PAIR_NOISE: &str = "Noise_XXpsk0_25519_ChaChaPoly_BLAKE2s";
const SYNC_NOISE: &str = "Noise_IK_25519_ChaChaPoly_BLAKE2s";
const TIMEOUT: Duration = Duration::from_secs(3);
const HANDSHAKE_BUDGET: Duration = Duration::from_secs(10);
const TRANSFER_BUDGET: Duration = Duration::from_secs(120);
/// SPAKE2 identities: the device that scanned (joins) and the one showing the code.
const JOINING: &[u8] = b"FeatherClip 3 joining device";
const SHOWING: &[u8] = b"FeatherClip 3 device showing the code";

pub type Key = [u8; 32];

pub fn keys() -> Result<(Key, Key)> {
    let keys = Builder::new(SYNC_NOISE.parse()?).generate_keypair()?;
    Ok((
        keys.private.as_slice().try_into()?,
        keys.public.as_slice().try_into()?,
    ))
}

/// X25519 between this device's key and a paired device's key: both sides get
/// the same secret without sending anything (used by the private beacon).
pub fn shared_secret(private: &Key, public: &Key) -> Result<Key> {
    use snow::resolvers::{CryptoResolver, DefaultResolver};
    let mut dh = DefaultResolver
        .resolve_dh(&snow::params::DHChoice::Curve25519)
        .ok_or("X25519 unavailable")?;
    dh.set(private);
    let mut out = [0; 32];
    dh.dh(public, &mut out)?;
    // A low-order public key gives an all-zero result that anyone can compute.
    if out.iter().fold(0u8, |acc, byte| acc | byte) == 0 {
        return Err("Invalid device key".into());
    }
    Ok(out)
}

enum Handshake {
    Pair(Key),
    Sync(Option<Key>),
}

// One short-lived value per incoming connection, so the size difference does not matter.
#[allow(clippy::large_enum_variant)]
pub enum Incoming {
    Sync(Channel, Key),
    /// A device that scanned this device's pairing QR code; continue with [`Pairing`].
    Pair(Pairing),
}

/// A pairing connection before the one-time code has been checked.
///
/// The code is short, so it never keys the Noise handshake directly (an impostor could
/// test guesses offline against one captured message). SPAKE2 turns it into a strong key
/// that each connection can test only once, and that key is the Noise pre-shared key.
pub struct Pairing {
    stream: TcpStream,
}

impl Pairing {
    /// Joining side: connects and waits until the other device accepts a joining device.
    pub fn open(address: SocketAddr) -> Result<Self> {
        Self::over(TcpStream::connect_timeout(&address, TIMEOUT)?)
    }

    /// Like [`Pairing::open`], over a connection that is already open (the internet route).
    pub fn over(mut stream: TcpStream) -> Result<Self> {
        let deadline = Instant::now() + HANDSHAKE_BUDGET;
        stream.set_nodelay(true)?;
        write_full(&mut stream, PAIR, deadline)?;
        let mut ready = [0; 1];
        read_full(&mut stream, &mut ready, deadline)?;
        if ready != [1] {
            return Err("The other device is not accepting new devices".into());
        }
        Ok(Self { stream })
    }

    /// Showing side: tells the joining device that its code can be checked now.
    pub fn ready(&mut self) -> Result<()> {
        write_full(&mut self.stream, &[1], Instant::now() + TIMEOUT)?;
        Ok(())
    }

    /// Joining side: the code typed by the person.
    pub fn join(mut self, key: &Key, code: &str) -> Result<(Channel, Key)> {
        let deadline = Instant::now() + HANDSHAKE_BUDGET;
        let (spake, message) = Spake2::<Ed25519Group>::start_a(
            &Password::new(code.as_bytes()),
            &Identity::new(JOINING),
            &Identity::new(SHOWING),
        );
        write_frame(&mut self.stream, &message, deadline)
            .map_err(|_| "The code expired. Ask for a new one on the other device.")?;
        let mut buffer = [0; 64];
        let reply = read_frame(&mut self.stream, &mut buffer, deadline)
            .map_err(|_| "The code expired. Ask for a new one on the other device.")?;
        let psk = pairing_key(&spake.finish(reply).map_err(|_| "Invalid pairing reply")?);
        Channel::handshake(self.stream, key, Handshake::Pair(psk), true, deadline)
            .map_err(|_| "Wrong code. Check the code on the other device.".into())
    }

    /// Showing side: `code` is the one on screen; `until` is when it expires.
    pub fn show(mut self, key: &Key, code: &str, until: Instant) -> Result<(Channel, Key)> {
        // The person may take a while to type the code: wait for it until the code expires.
        let remaining = until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("The code expired".into());
        }
        self.stream.set_read_timeout(Some(remaining))?;
        if self.stream.peek(&mut [0; 1])? == 0 {
            return Err("The other device cancelled pairing".into());
        }
        let mut buffer = [0; 64];
        let message = read_frame(&mut self.stream, &mut buffer, Instant::now() + TIMEOUT)?.to_vec();
        let deadline = Instant::now() + HANDSHAKE_BUDGET;
        let (spake, reply) = Spake2::<Ed25519Group>::start_b(
            &Password::new(code.as_bytes()),
            &Identity::new(JOINING),
            &Identity::new(SHOWING),
        );
        write_frame(&mut self.stream, &reply, deadline)?;
        let psk = pairing_key(&spake.finish(&message).map_err(|_| "Invalid pairing message")?);
        Channel::handshake(self.stream, key, Handshake::Pair(psk), false, deadline)
    }
}

fn pairing_key(secret: &[u8]) -> Key {
    blake3::derive_key(crate::protocol::PAIRING_KEY_CONTEXT, secret)
}

pub struct Channel {
    stream: TcpStream,
    deadline: Instant,
    noise: TransportState,
    encrypted: Vec<u8>,
    plain: Vec<u8>,
}

impl Channel {
    /// Opens an authenticated channel to a paired device with this public key.
    pub fn connect(address: SocketAddr, key: &Key, remote: Key) -> Result<(Self, Key)> {
        Self::over(TcpStream::connect_timeout(&address, TIMEOUT)?, key, remote)
    }

    /// Like [`Channel::connect`], over a connection that is already open (any route).
    pub fn over(mut stream: TcpStream, key: &Key, remote: Key) -> Result<(Self, Key)> {
        let deadline = Instant::now() + HANDSHAKE_BUDGET;
        stream.set_nodelay(true)?;
        write_full(&mut stream, SYNC, deadline)?;
        Self::handshake(stream, key, Handshake::Sync(Some(remote)), true, deadline)
    }

    pub fn accept(mut stream: TcpStream, key: &Key) -> Result<Incoming> {
        let deadline = Instant::now() + HANDSHAKE_BUDGET;
        stream.set_nodelay(true)?;
        let mut header = [0; 4];
        read_full(&mut stream, &mut header, deadline)?;
        match &header[..] {
            PAIR => Ok(Incoming::Pair(Pairing { stream })),
            SYNC => {
                let (channel, remote) =
                    Self::handshake(stream, key, Handshake::Sync(None), false, deadline)?;
                Ok(Incoming::Sync(channel, remote))
            }
            _ => Err("Unknown FeatherClip connection type".into()),
        }
    }

    fn handshake(
        mut stream: TcpStream,
        key: &Key,
        mode: Handshake,
        initiate: bool,
        deadline: Instant,
    ) -> Result<(Self, Key)> {
        let pairing = matches!(mode, Handshake::Pair(_));
        let mut builder = Builder::new(if pairing { PAIR_NOISE } else { SYNC_NOISE }.parse()?)
            .prologue(crate::protocol::NOISE_PROLOGUE)?
            .local_private_key(key)?;
        match &mode {
            Handshake::Pair(psk) => builder = builder.psk(0, psk)?,
            Handshake::Sync(Some(remote)) => builder = builder.remote_public_key(remote)?,
            Handshake::Sync(None) => {}
        }
        let mut noise = if initiate {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        let mut encrypted = vec![0; MAX_RECORD];
        let mut plain = vec![0; MAX_PAYLOAD];
        if initiate {
            send_handshake(&mut stream, &mut noise, &mut encrypted, deadline)?;
            receive_handshake(&mut stream, &mut noise, &mut encrypted, &mut plain, deadline)?;
            if pairing {
                send_handshake(&mut stream, &mut noise, &mut encrypted, deadline)?;
            }
        } else {
            receive_handshake(&mut stream, &mut noise, &mut encrypted, &mut plain, deadline)?;
            send_handshake(&mut stream, &mut noise, &mut encrypted, deadline)?;
            if pairing {
                receive_handshake(&mut stream, &mut noise, &mut encrypted, &mut plain, deadline)?;
            }
        }
        let remote = noise
            .get_remote_static()
            .ok_or("Missing device identity")?
            .try_into()?;
        Ok((
            Self {
                stream,
                deadline: Instant::now() + TRANSFER_BUDGET,
                noise: noise.into_transport_mode()?,
                encrypted,
                plain,
            },
            remote,
        ))
    }

    /// Extends the transfer deadline after progress, so long transfers (whole
    /// histories, large files) only fail when the other side stops responding.
    pub fn keep_alive(&mut self) {
        self.deadline = Instant::now() + TRANSFER_BUDGET;
    }

    /// Waits up to `limit` for the other side to start its next message (for answers a
    /// person gives), then gives the message the usual time to arrive.
    pub fn wait_for_data(&mut self, limit: Duration) -> Result<()> {
        self.stream.set_read_timeout(Some(limit.max(Duration::from_millis(1))))?;
        let waiting = loop {
            match self.stream.peek(&mut [0; 1]) {
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                result => break result,
            }
        };
        match waiting {
            Ok(0) => Err("The other device closed the connection".into()),
            Ok(_) => {
                self.keep_alive();
                Ok(())
            }
            Err(error) => Err(error.into()),
        }
    }

    pub fn send(&mut self, bytes: &[u8]) -> Result<()> {
        self.write(&(u32::try_from(bytes.len())?).to_be_bytes())?;
        for chunk in bytes.chunks(MAX_PAYLOAD) {
            self.write(chunk)?;
        }
        Ok(())
    }

    pub fn receive(&mut self, limit: usize) -> Result<Vec<u8>> {
        let length = u32::from_be_bytes(self.read()?.try_into()?) as usize;
        if length > limit {
            return Err("Device message exceeds size limit".into());
        }
        let mut bytes = Vec::with_capacity(length);
        while bytes.len() < length {
            let needed = (length - bytes.len()).min(MAX_PAYLOAD);
            let data = self.read()?;
            if data.len() != needed {
                return Err("Invalid device record size".into());
            }
            bytes.extend_from_slice(data);
        }
        Ok(bytes)
    }

    fn write(&mut self, plaintext: &[u8]) -> Result<()> {
        let length = self.noise.write_message(plaintext, &mut self.encrypted)?;
        write_frame(&mut self.stream, &self.encrypted[..length], self.deadline)
    }

    fn read(&mut self) -> Result<&[u8]> {
        let encrypted = read_frame(&mut self.stream, &mut self.encrypted, self.deadline)?;
        let size = self.noise.read_message(encrypted, &mut self.plain)?;
        Ok(&self.plain[..size])
    }
}

fn operation_timeout(deadline: Instant) -> io::Result<Duration> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(ErrorKind::TimedOut.into());
    }
    Ok(TIMEOUT.min(remaining))
}

fn read_full(stream: &mut TcpStream, mut buffer: &mut [u8], deadline: Instant) -> io::Result<()> {
    while !buffer.is_empty() {
        stream.set_read_timeout(Some(operation_timeout(deadline)?))?;
        match stream.read(buffer) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(read) => buffer = &mut buffer[read..],
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                return Err(ErrorKind::TimedOut.into());
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn write_full(stream: &mut TcpStream, mut buffer: &[u8], deadline: Instant) -> io::Result<()> {
    while !buffer.is_empty() {
        stream.set_write_timeout(Some(operation_timeout(deadline)?))?;
        match stream.write(buffer) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(written) => buffer = &buffer[written..],
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                return Err(ErrorKind::TimedOut.into());
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn send_handshake(
    stream: &mut TcpStream,
    noise: &mut HandshakeState,
    buffer: &mut [u8],
    deadline: Instant,
) -> Result<()> {
    let length = noise.write_message(&[], buffer)?;
    write_frame(stream, &buffer[..length], deadline)
}

fn receive_handshake(
    stream: &mut TcpStream,
    noise: &mut HandshakeState,
    encrypted: &mut [u8],
    plain: &mut [u8],
    deadline: Instant,
) -> Result<()> {
    let message = read_frame(stream, encrypted, deadline)?;
    if noise.read_message(message, plain)? != 0 {
        return Err("Unexpected handshake payload".into());
    }
    Ok(())
}

fn write_frame(stream: &mut TcpStream, data: &[u8], deadline: Instant) -> Result<()> {
    // Length and data in one write: with TCP_NODELAY two writes are two packets.
    let mut frame = Vec::with_capacity(2 + data.len());
    frame.extend_from_slice(&(u16::try_from(data.len())?).to_be_bytes());
    frame.extend_from_slice(data);
    write_full(stream, &frame, deadline)?;
    Ok(())
}

fn read_frame<'a>(
    stream: &mut TcpStream,
    buffer: &'a mut [u8],
    deadline: Instant,
) -> Result<&'a [u8]> {
    let mut length = [0; 2];
    read_full(stream, &mut length, deadline)?;
    let data = buffer
        .get_mut(..u16::from_be_bytes(length) as usize)
        .ok_or("Device record too large")?;
    read_full(stream, data, deadline)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};

    fn socket_pair() -> io::Result<(TcpStream, TcpStream)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let sender = TcpStream::connect(listener.local_addr()?)?;
        let (receiver, _) = listener.accept()?;
        Ok((sender, receiver))
    }

    #[test]
    fn partial_reads_share_one_deadline() -> io::Result<()> {
        let (mut sender, mut receiver) = socket_pair()?;
        let writer = thread::spawn(move || {
            for byte in 0..32 {
                if sender.write_all(&[byte]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
        let start = Instant::now();
        let result = read_full(
            &mut receiver,
            &mut [0; 32],
            start + Duration::from_millis(400),
        );
        let elapsed = start.elapsed();
        drop(receiver);
        writer.join().unwrap();
        assert_eq!(result.unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
        Ok(())
    }

    #[test]
    fn read_full_receives_a_prompt_payload() -> io::Result<()> {
        let (mut sender, mut receiver) = socket_pair()?;
        let expected = [42; 5000];
        let deadline = Instant::now() + Duration::from_secs(2);
        write_full(&mut sender, &expected, deadline)?;
        let mut received = [0; 5000];
        read_full(&mut receiver, &mut received, deadline)?;
        assert_eq!(received, expected);
        Ok(())
    }
}
