//! The Windows clipboard: a listener thread (`AddClipboardFormatListener`, no polling) that
//! records what other apps copy, and the writes FeatherClip makes (copy, cut, paste, received
//! clips).
use crate::{app::EventMessage, win::wide};
use featherclip_core::{
    clipboard_markup,
    history::{self, Clip, Kind, MAX_IMAGE_BYTES, MAX_TEXT_BYTES, RUSTDESK_FORMAT, Source},
};
use featherclip_desktop::images::{decode_image, image_clip};
use std::{
    sync::atomic::{AtomicIsize, Ordering},
    sync::{Arc, OnceLock},
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, EmptyClipboard, EnumClipboardFormats,
                GetClipboardData, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
            },
            LibraryLoader::GetModuleHandleW,
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
            RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WNDCLASSW,
        },
    },
    core::PCWSTR,
};

/// Formats that clipboard managers leave alone: password managers mark their copies with
/// them, and FeatherClip marks its quiet writes with them. "CanIncludeInClipboardHistory"
/// set to 0 also keeps a copy out of Windows' own clipboard history (Win+V).
const EXCLUDE: &str = "ExcludeClipboardContentFromMonitorProcessing";
const VIEWER_IGNORE: &str = "Clipboard Viewer Ignore";
const HISTORY: &str = "CanIncludeInClipboardHistory";
const CLOUD: &str = "CanUploadToCloudClipboard";
const HTML: &str = "HTML Format";
const PNG: &str = "PNG";
/// Copied files (Explorer) are never recorded: files enter only through + › Add file.
const FILE_DESCRIPTOR: &str = "FileGroupDescriptorW";

struct Formats {
    exclude: u32,
    viewer_ignore: u32,
    history: u32,
    cloud: u32,
    html: u32,
    png: u32,
    file_descriptor: u32,
    rustdesk: u32,
}

fn formats() -> &'static Formats {
    static FORMATS: OnceLock<Formats> = OnceLock::new();
    FORMATS.get_or_init(|| {
        let register = |name: &str| unsafe { RegisterClipboardFormatW(PCWSTR(wide(name).as_ptr())) };
        Formats {
            exclude: register(EXCLUDE),
            viewer_ignore: register(VIEWER_IGNORE),
            history: register(HISTORY),
            cloud: register(CLOUD),
            html: register(HTML),
            png: register(PNG),
            file_descriptor: register(FILE_DESCRIPTOR),
            rustdesk: register(RUSTDESK_FORMAT),
        }
    })
}

/// The listener's window owns FeatherClip's writes too (`SetClipboardData` needs an owner).
static OWNER: AtomicIsize = AtomicIsize::new(0);
static EMIT: OnceLock<Arc<dyn Fn(EventMessage) + Send + Sync>> = OnceLock::new();

#[derive(Clone)]
pub struct Clipboard;

impl Clipboard {
    pub fn start(emit: impl Fn(EventMessage) + Send + Sync + 'static) -> Self {
        let _ = EMIT.set(Arc::new(emit));
        let (ready, wait) = std::sync::mpsc::channel();
        thread::spawn(move || listen(ready));
        let _ = wait.recv_timeout(Duration::from_secs(2));
        Self
    }

    /// Puts a clip on the clipboard. A `quiet` write is marked so that neither FeatherClip,
    /// other clipboard managers nor Windows' clipboard history record it.
    pub fn write(&self, clip: &Clip, quiet: bool) -> history::Result<()> {
        let formats = formats();
        let mut items: Vec<(u32, Vec<u8>)> = Vec::new();
        match clip.kind {
            Kind::Text | Kind::Link | Kind::Html => {
                let text: Vec<u8> = clip.body.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect();
                items.push((u32::from(CF_UNICODETEXT.0), text));
            }
            Kind::Image => {
                let png = clip.image.as_deref().ok_or("Missing clipboard image")?;
                items.push((formats.png, png.to_vec()));
                let image = decode_image(png).map_err(|error| error.to_string())?;
                items.push((u32::from(CF_DIB.0), rgba_to_dib(image.width(), image.height(), image.as_raw())));
            }
            Kind::File => return Err("Open file clips from the history".into()),
        }
        if quiet {
            items.push((formats.exclude, Vec::new()));
        }
        // Private text (passwords, one-time codes) stays out of Windows' clipboard history
        // and cloud clipboard, like quiet writes.
        if quiet || clip.private {
            items.push((formats.history, 0u32.to_le_bytes().to_vec()));
            items.push((formats.cloud, 0u32.to_le_bytes().to_vec()));
        }
        let owner = HWND(OWNER.load(Ordering::Relaxed) as *mut _);
        let _open = OpenGuard::open(owner)?;
        unsafe { EmptyClipboard() }.map_err(|error| error.message())?;
        for (format, bytes) in items {
            let memory = global(&bytes)?;
            if unsafe { SetClipboardData(format, Some(HANDLE(memory.0))) }.is_err() {
                let _ = unsafe { GlobalFree(Some(memory)) };
                return Err("Could not write the clipboard".into());
            }
        }
        Ok(())
    }

    /// Empties the clipboard if it still holds one of these texts (private text whose time
    /// is up).
    pub fn clear_if_holding(&self, texts: &[String]) {
        let owner = HWND(OWNER.load(Ordering::Relaxed) as *mut _);
        let Ok(_open) = OpenGuard::open(owner) else {
            return;
        };
        let Some(bytes) = data(u32::from(CF_UNICODETEXT.0), TEXT_LIMIT) else {
            return;
        };
        if texts.contains(&utf16_text(&bytes)) {
            let _ = unsafe { EmptyClipboard() };
        }
    }
}

/// Largest CF_UNICODETEXT that can hold text within MAX_TEXT_BYTES: each UTF-16 unit is at
/// least one UTF-8 byte, plus the terminator.
const TEXT_LIMIT: usize = 2 * MAX_TEXT_BYTES + 2;
/// Largest packed bitmap within MAX_IMAGE_BYTES of pixels, with room for headers and masks.
const DIB_LIMIT: usize = MAX_IMAGE_BYTES + 4096;

fn utf16_text(bytes: &[u8]) -> String {
    let units: Vec<u16> =
        bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).take_while(|unit| *unit != 0).collect();
    String::from_utf16_lossy(&units)
}

/// Holds the clipboard open; it is closed when dropped.
struct OpenGuard;

impl OpenGuard {
    /// Another app may hold the clipboard for a moment: try for about half a second.
    fn open(owner: HWND) -> history::Result<Self> {
        for _ in 0..25 {
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(Self);
            }
            thread::sleep(Duration::from_millis(20));
        }
        Err("The clipboard is busy".into())
    }
}

impl Drop for OpenGuard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn global(bytes: &[u8]) -> history::Result<HGLOBAL> {
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) }.map_err(|error| error.message())?;
    let target = unsafe { GlobalLock(memory) };
    if target.is_null() {
        let _ = unsafe { GlobalFree(Some(memory)) };
        return Err("Out of memory".into());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(memory);
    }
    Ok(memory)
}

/// Size of a clipboard format's data (the clipboard must be open).
/// `CanIncludeInClipboardHistory` is a DWORD: 0 asks clipboard histories to skip the
/// content. Only its first four bytes count: `GlobalSize` can report a larger block
/// whose padding holds anything.
fn history_excluded(value: &[u8]) -> bool {
    value.get(..4) == Some(&[0, 0, 0, 0][..])
}

fn data_size(format: u32) -> Option<usize> {
    let handle = unsafe { GetClipboardData(format) }.ok()?;
    Some(unsafe { GlobalSize(HGLOBAL(handle.0)) })
}

/// The bytes of a clipboard format (the clipboard must be open); `None` when it is larger
/// than `limit`, checked before anything is copied.
fn data(format: u32, limit: usize) -> Option<Vec<u8>> {
    let handle = unsafe { GetClipboardData(format) }.ok()?;
    let memory = HGLOBAL(handle.0);
    let size = unsafe { GlobalSize(memory) };
    if size > limit {
        return None;
    }
    let source = unsafe { GlobalLock(memory) };
    if source.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(source.cast::<u8>(), size) }.to_vec();
    let _ = unsafe { GlobalUnlock(memory) };
    Some(bytes)
}

fn listen(ready: std::sync::mpsc::Sender<()>) {
    let class = wide("FeatherClipClipboard");
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&window_class);
        let Ok(window) = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class.as_ptr()),
            PCWSTR(class.as_ptr()),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        ) else {
            let _ = ready.send(());
            return;
        };
        OWNER.store(window.0 as isize, Ordering::Relaxed);
        let _ = AddClipboardFormatListener(window);
        let _ = ready.send(());
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_CLIPBOARDUPDATE {
        if let Some(emit) = EMIT.get() {
            match read(window) {
                Ok(Some(clip)) => emit(EventMessage::Captured(clip)),
                Err(error) => emit(EventMessage::Status(error)),
                Ok(None) => {}
            }
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn read(owner: HWND) -> Result<Option<Clip>, String> {
    let formats = formats();
    let _open = OpenGuard::open(owner).map_err(|error| error.to_string())?;
    let mut available = Vec::new();
    let mut format = 0;
    loop {
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        available.push(format);
    }
    let source = if available.contains(&formats.rustdesk) { Source::RemoteDesktop } else { Source::Here };
    Ok(read_contents(formats, &available)?.map(|clip| Clip { source, ..clip }))
}

/// Reads the open clipboard, which offers the `available` formats.
fn read_contents(formats: &Formats, available: &[u32]) -> Result<Option<Clip>, String> {
    let has = |format: u32| available.contains(&format);
    if has(formats.exclude) || has(formats.viewer_ignore) || has(u32::from(CF_HDROP.0)) || has(formats.file_descriptor) {
        return Ok(None);
    }
    if has(formats.history) && data(formats.history, 64).is_some_and(|value| history_excluded(&value)) {
        return Ok(None);
    }
    let text_format = u32::from(CF_UNICODETEXT.0);
    if has(text_format) && data_size(text_format).is_some_and(|size| size > TEXT_LIMIT) {
        return Err("Clipboard text exceeds the 8 MiB limit".into());
    }
    if has(text_format)
        && let Some(bytes) = data(text_format, TEXT_LIMIT)
    {
        let text = utf16_text(&bytes);
        if text.len() > MAX_TEXT_BYTES {
            return Err("Clipboard text exceeds the 8 MiB limit".into());
        }
        if !text.is_empty() {
            return Ok(Some(Clip::text(text)));
        }
    }
    if has(formats.html) && data_size(formats.html).is_some_and(|size| size > MAX_TEXT_BYTES) {
        return Err("Clipboard HTML exceeds the 8 MiB limit".into());
    }
    if has(formats.html)
        && let Some(bytes) = data(formats.html, MAX_TEXT_BYTES)
    {
        let html = html_fragment(&bytes);
        return Ok(clipboard_markup::visible_text(&html).map(Clip::text));
    }
    if has(formats.png) && data_size(formats.png).is_some_and(|size| size > MAX_IMAGE_BYTES) {
        return Err("Clipboard image exceeds the 48 MiB limit".into());
    }
    let image = if has(formats.png)
        && let Some(png) = data(formats.png, MAX_IMAGE_BYTES)
    {
        let image = decode_image(&png).map_err(|error| error.to_string())?;
        Some((image.width(), image.height(), image.into_raw()))
    } else {
        [CF_DIBV5, CF_DIB]
            .into_iter()
            .map(|format| u32::from(format.0))
            .filter(|format| has(*format))
            .find_map(|format| data(format, DIB_LIMIT).and_then(|bytes| dib_to_rgba(&bytes)))
    };
    if let Some((width, height, rgba)) = image {
        if rgba.len() > MAX_IMAGE_BYTES * 4 {
            return Err("Clipboard image exceeds the 48 MiB limit".into());
        }
        return image_clip(width, height, &rgba, None).map(Some).map_err(|error| error.to_string());
    }
    Ok(None)
}

/// The fragment of a "HTML Format" offer (its header gives byte offsets into itself).
fn html_fragment(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let offset = |name: &str| {
        text.lines()
            .take(12)
            .find_map(|line| line.strip_prefix(name))
            .and_then(|value| value.trim().parse::<usize>().ok())
    };
    match (offset("StartFragment:"), offset("EndFragment:")) {
        (Some(start), Some(end)) if start < end && end <= bytes.len() => {
            String::from_utf8_lossy(&bytes[start..end]).into_owned()
        }
        _ => text.into_owned(),
    }
}

/// A packed device-independent bitmap (CF_DIB or CF_DIBV5, 24 or 32 bits) as RGBA rows.
fn dib_to_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let read_u32 = |at: usize| bytes.get(at..at + 4).map(|value| u32::from_le_bytes(value.try_into().unwrap()));
    let read_u16 = |at: usize| bytes.get(at..at + 2).map(|value| u16::from_le_bytes(value.try_into().unwrap()));
    let header = read_u32(0)? as usize;
    let width = read_u32(4)? as i32;
    let height = read_u32(8)? as i32;
    let bits = read_u16(14)?;
    let compression = read_u32(16)?;
    let colors_used = read_u32(32)? as usize;
    if width <= 0 || height == 0 || !matches!(bits, 24 | 32) {
        return None;
    }
    // BI_RGB = 0, BI_BITFIELDS = 3 (three masks follow a plain 40-byte header).
    let (masks, extra) = match compression {
        0 => ([0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000u32], 0),
        3 if bits == 32 => {
            let base = if header >= 52 { 40 } else { header };
            let masks = [read_u32(base)?, read_u32(base + 4)?, read_u32(base + 8)?, if header >= 56 { read_u32(52)? } else { 0 }];
            (masks, if header == 40 { 12 } else { 0 })
        }
        _ => return None,
    };
    let (width, top_down, height) = (width as usize, height < 0, height.unsigned_abs() as usize);
    // Refuse sizes beyond the image limit before allocating anything for them.
    if width.checked_mul(height)?.checked_mul(4)? > MAX_IMAGE_BYTES {
        return None;
    }
    let stride = (width * usize::from(bits) / 8).div_ceil(4) * 4;
    let start = header.checked_add(extra)?.checked_add(colors_used.checked_mul(4)?)?;
    let pixels = bytes.get(start..start.checked_add(stride.checked_mul(height)?)?)?;
    let channel = |value: u32, mask: u32| {
        if mask == 0 {
            return None;
        }
        Some(((value & mask) >> mask.trailing_zeros()) as u8)
    };
    let mut rgba = vec![0u8; width * height * 4];
    let mut any_alpha = false;
    for row in 0..height {
        let source = &pixels[(if top_down { row } else { height - 1 - row }) * stride..][..stride];
        for column in 0..width {
            let target = &mut rgba[(row * width + column) * 4..][..4];
            if bits == 24 {
                let pixel = &source[column * 3..column * 3 + 3];
                target.copy_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            } else {
                let value = u32::from_le_bytes(source[column * 4..column * 4 + 4].try_into().unwrap());
                let alpha = channel(value, masks[3]);
                any_alpha |= alpha.is_some_and(|alpha| alpha != 0);
                target.copy_from_slice(&[
                    channel(value, masks[0]).unwrap_or(0),
                    channel(value, masks[1]).unwrap_or(0),
                    channel(value, masks[2]).unwrap_or(0),
                    alpha.unwrap_or(255),
                ]);
            }
        }
    }
    // Most apps leave the alpha byte of a 32-bit bitmap at 0: the image is opaque then.
    if bits == 32 && !any_alpha {
        rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = 255);
    }
    Some((width as u32, height as u32, rgba))
}

/// RGBA rows as a packed 32-bit bottom-up CF_DIB (alpha kept in the fourth byte).
fn rgba_to_dib(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let (width_px, height_px) = (width as usize, height as usize);
    let mut dib = Vec::with_capacity(40 + rgba.len());
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(width as i32).to_le_bytes());
    dib.extend_from_slice(&(height as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&((width_px * height_px * 4) as u32).to_le_bytes());
    dib.extend_from_slice(&[0; 16]);
    for row in (0..height_px).rev() {
        for pixel in rgba[row * width_px * 4..(row + 1) * width_px * 4].as_chunks::<4>().0 {
            dib.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    dib
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_exclusion_reads_only_the_dword() {
        assert!(history_excluded(&[0, 0, 0, 0]));
        assert!(history_excluded(&[0, 0, 0, 0, 0xcd, 0xcd, 0xcd, 0xcd]), "padding is ignored");
        assert!(!history_excluded(&[1, 0, 0, 0]));
        assert!(!history_excluded(&[0, 0]), "too short to be a DWORD");
    }

    #[test]
    fn dib_round_trip_keeps_pixels_and_orientation() {
        let rgba = [255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 10, 20, 30, 255];
        let dib = rgba_to_dib(2, 2, &rgba);
        assert_eq!(dib_to_rgba(&dib), Some((2, 2, rgba.to_vec())));
    }

    #[test]
    fn opaque_bitmaps_with_empty_alpha_become_visible() {
        let mut dib = rgba_to_dib(1, 1, &[1, 2, 3, 0]);
        let last = dib.len() - 1;
        dib[last] = 0;
        assert_eq!(dib_to_rgba(&dib).unwrap().2, vec![1, 2, 3, 255]);
    }

    #[test]
    fn html_offers_give_their_fragment() {
        let body = "<html><body><!--StartFragment--><b>Hi</b><!--EndFragment--></body></html>";
        let header_len = 105;
        let start = header_len + body.find("<b>").unwrap();
        let end = header_len + body.find("<!--EndFragment").unwrap();
        let header = format!(
            "Version:0.9\r\nStartHTML:{header_len:010}\r\nEndHTML:{:010}\r\nStartFragment:{start:010}\r\nEndFragment:{end:010}\r\n",
            header_len + body.len()
        );
        assert_eq!(header.len(), header_len);
        assert_eq!(html_fragment(format!("{header}{body}").as_bytes()), "<b>Hi</b>");
    }
}
