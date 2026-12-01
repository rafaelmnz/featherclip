//! FeatherClip core: history, storage, pairing and sync. No UI or platform clipboard code.
pub mod about;
pub mod beacon;
pub mod clipboard_markup;
pub mod devices;
pub mod files;
pub mod history;
pub mod link_preview;
pub mod peer_transport;
pub mod preferences;
pub mod private_fs;
pub mod relay;
pub mod sound;
pub mod storage;
pub mod sync;
pub mod http;
pub mod ocr_languages;
pub mod otp;
pub mod protocol;
#[cfg(test)]
mod sync_tests;
