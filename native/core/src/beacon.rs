//! Private beacon: paired devices find each other's new address on a shared network
//! (new Wi-Fi, new DHCP lease) without telling anyone else anything.
//!
//! A packet is a random nonce plus a fixed number of tag slots. Each tag is a keyed hash
//! of the nonce and the current minute under a key only the sender and one paired device
//! share (from X25519 of their device keys, so nothing is exchanged or stored for it).
//! Unused slots hold random bytes. To anyone else every packet is fresh random data:
//! no name, no device key, no peer count, nothing that links two packets together.

use crate::peer_transport::{Key, shared_secret};

pub const SLOTS: usize = 8;
const NONCE: usize = 16;
const TAG: usize = 12;
pub const SIZE: usize = NONCE + SLOTS * TAG;
pub type Nonce = [u8; NONCE];

/// Key for packets sent by `sender` and read by `receiver`. Directional, so a device never
/// mistakes its own looped-back broadcast for one from the device it was meant for.
pub fn key(own_private: &Key, other_public: &Key, sender: &Key) -> Option<Key> {
    let secret = shared_secret(own_private, other_public).ok()?;
    let mut material = [0; 64];
    material[..32].copy_from_slice(&secret);
    material[32..].copy_from_slice(sender);
    Some(blake3::derive_key(crate::protocol::BEACON_CONTEXT, &material))
}

fn tag(key: &Key, nonce: &[u8], minute: u64) -> [u8; TAG] {
    let mut hasher = blake3::Hasher::new_keyed(key);
    hasher.update(nonce);
    hasher.update(&minute.to_le_bytes());
    hasher.finalize().as_bytes()[..TAG].try_into().unwrap()
}

pub fn minute() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() / 60)
}

/// Packets announcing this device to every paired device whose sending key is listed.
pub fn packets(keys: &[Key], minute: u64) -> Vec<[u8; SIZE]> {
    keys.chunks(SLOTS)
        .filter_map(|chunk| {
            let mut packet = [0; SIZE];
            getrandom::fill(&mut packet).ok()?;
            // Random slot order, so a tag's position says nothing either.
            let mut order: Vec<usize> = (0..SLOTS).collect();
            let mut random = [0; SLOTS];
            getrandom::fill(&mut random).ok()?;
            for index in (1..SLOTS).rev() {
                order.swap(index, random[index] as usize % (index + 1));
            }
            for (key, slot) in chunk.iter().zip(order) {
                let tag = tag(key, &packet[..NONCE], minute);
                packet[NONCE + slot * TAG..][..TAG].copy_from_slice(&tag);
            }
            Some(packet)
        })
        .collect()
}

pub fn nonce(packet: &[u8]) -> Option<Nonce> {
    (packet.len() == SIZE).then(|| packet[..NONCE].try_into().unwrap())
}

/// Whether this packet was sent by the device that `key` (its receiving key) belongs to.
/// Accepts the neighbouring minutes for clock drift; older packets are replays.
pub fn matches(key: &Key, packet: &[u8], minute: u64) -> bool {
    if packet.len() != SIZE {
        return false;
    }
    let nonce = &packet[..NONCE];
    [minute.wrapping_sub(1), minute, minute + 1].into_iter().any(|minute| {
        let expected = tag(key, nonce, minute);
        packet[NONCE..]
            .chunks(TAG)
            .fold(false, |found, slot| found | constant_time_eq(slot, &expected))
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_intended_device_recognises_a_beacon() {
        let (a_private, a_public) = crate::peer_transport::keys().unwrap();
        let (b_private, b_public) = crate::peer_transport::keys().unwrap();
        let (c_private, c_public) = crate::peer_transport::keys().unwrap();
        let send = key(&a_private, &b_public, &a_public).unwrap();
        let minute = minute();
        let packets = packets(&[send], minute);
        assert_eq!(packets.len(), 1);
        let packet = &packets[0];
        // B recognises A.
        assert!(matches(&key(&b_private, &a_public, &a_public).unwrap(), packet, minute));
        // A's own looped-back packet is not mistaken for B.
        assert!(!matches(&key(&a_private, &b_public, &b_public).unwrap(), packet, minute));
        // A stranger paired with neither learns nothing.
        assert!(!matches(&key(&c_private, &a_public, &a_public).unwrap(), packet, minute));
        assert!(!matches(&key(&c_private, &c_public, &c_public).unwrap(), packet, minute));
        // Old packets are refused.
        assert!(!matches(&key(&b_private, &a_public, &a_public).unwrap(), packet, minute + 5));
        // Two packets share nothing.
        let again = &super::packets(&[send], minute)[0];
        assert_ne!(packet[..NONCE], again[..NONCE]);
    }
}
