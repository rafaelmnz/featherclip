//! Wire identifiers for FeatherClip 0.6 (pairing protocol 3, sync protocol 2).
//! Devices paired by 0.5 keep syncing; pairing needs 0.6 on both sides.
pub const PAIRING_KEY_CONTEXT: &str = "FeatherClip 3 pairing key";
pub const BEACON_CONTEXT: &str = "FeatherClip 3 private beacon";
pub const NOISE_PROLOGUE: &[u8] = b"FeatherClip 2";
