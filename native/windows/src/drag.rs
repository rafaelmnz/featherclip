//! Dragging a history card into another app with OLE drag and drop: text as Unicode text,
//! images as a PNG file (in the private viewer folder, swept like "Open image" copies), file
//! clips as their file. The drag image is the card itself.
use featherclip_core::history::{self, Clip, Kind};
use featherclip_desktop::{DragGeometry, HistoryWindow};
use slint::ComponentHandle as _;
use windows::{
    Win32::{
        Foundation::{
            COLORREF, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, GlobalFree, HGLOBAL, POINT,
            S_OK, SIZE,
        },
        Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::{CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize},
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::Shell::{
            BHID_DataObject, CLSID_DragDropHelper, IDragSourceHelper, IShellItem, SHCreateDataObject, SHCreateItemFromParsingName,
            SHDRAGIMAGE,
        },
    },
    core::{BOOL, HRESULT, PCWSTR, implement},
};

#[implement(IDropSource)]
struct Source;

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & MK_LBUTTON.0 == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Prepares the drag of `clip` and runs it right after the current event (the drag loop is
/// modal, so it must not run inside a Slint callback); `ended(dropped)` follows on the main
/// thread when the button is let go.
pub fn start(
    ui: &HistoryWindow,
    clip: &Clip,
    geometry: DragGeometry,
    viewer_directory: Option<std::path::PathBuf>,
    ended: impl FnOnce(bool) + 'static,
) -> history::Result<()> {
    // winit has already set up OLE on this thread; this only makes sure of it.
    let _ = unsafe { OleInitialize(None) };
    let data: IDataObject = match clip.kind {
        Kind::Text | Kind::Link | Kind::Html => text_data(&clip.body)?,
        Kind::Image => {
            let png = clip.image.as_deref().ok_or("Missing image")?;
            file_data(&private_copy(viewer_directory, &clip.body, png)?)?
        }
        Kind::File => {
            let path = clip.file.as_ref().and_then(|file| file.path.clone()).ok_or("The file has not arrived yet")?;
            file_data(std::path::Path::new(&path))?
        }
    };
    // The card follows the pointer; without it Windows shows only the cursor.
    if let Ok((pixels, grab)) = featherclip_desktop::dock::card_snapshot(ui.window(), geometry) {
        let _ = set_drag_image(&data, &pixels, grab);
    }
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        let source: IDropSource = Source.into();
        let mut effect = DROPEFFECT::default();
        let result = unsafe { DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect) };
        ended(result == DRAGDROP_S_DROP && effect != DROPEFFECT::default());
    });
    Ok(())
}

/// A shell data object holding `text` as Unicode text.
fn text_data(text: &str) -> history::Result<IDataObject> {
    let data: IDataObject = unsafe { SHCreateDataObject(None, None, None) }?;
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let bytes = wide.len() * size_of::<u16>();
    unsafe {
        let global = GlobalAlloc(GMEM_MOVEABLE, bytes)?;
        let target = GlobalLock(global).cast::<u16>();
        if target.is_null() {
            let _ = GlobalFree(Some(global));
            return Err("Out of memory".into());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
        let _ = GlobalUnlock(global);
        let format = FORMATETC {
            cfFormat: CF_UNICODETEXT.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let medium = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: global },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        };
        // On success the data object owns the memory.
        if let Err(error) = data.SetData(&format, &medium, true) {
            let _ = GlobalFree(Some(HGLOBAL(global.0)));
            return Err(error.into());
        }
    }
    Ok(data)
}

/// The shell's own data object for a file, as Explorer makes when a file is dragged.
fn file_data(path: &std::path::Path) -> history::Result<IDataObject> {
    let wide = crate::win::wide(&path.to_string_lossy());
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }?;
    Ok(unsafe { item.BindToHandler(None, &BHID_DataObject) }?)
}

/// Gives the drag the card as its image, held where the pointer grabbed it.
fn set_drag_image(
    data: &IDataObject,
    pixels: &slint::SharedPixelBuffer<slint::Rgba8Pixel>,
    grab: [f32; 2],
) -> windows::core::Result<()> {
    let (width, height) = (pixels.width() as i32, pixels.height() as i32);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        // Premultiplied BGRA, top row first.
        let target = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), pixels.as_slice().len());
        for (out, pixel) in target.iter_mut().zip(pixels.as_slice()) {
            let premultiply = |channel: u8| (u16::from(channel) * u16::from(pixel.a) / 255) as u8;
            *out = [premultiply(pixel.b), premultiply(pixel.g), premultiply(pixel.r), pixel.a];
        }
        let image = SHDRAGIMAGE {
            sizeDragImage: SIZE { cx: width, cy: height },
            ptOffset: POINT { x: (grab[0] * width as f32) as i32, y: (grab[1] * height as f32) as i32 },
            hbmpDragImage: bitmap,
            crColorKey: COLORREF(0xFFFF_FFFF),
        };
        let helper: IDragSourceHelper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)?;
        // On success the helper owns the bitmap.
        helper.InitializeFromBitmap(&image, data).inspect_err(|_| {
            let _ = DeleteObject(bitmap.into());
        })
    }
}

/// A copy in a "view-" folder of the viewer directory, removed after ten minutes (or at the
/// next start), like the copies "Open image" makes. The folder lives under the user's own
/// %LOCALAPPDATA%, which other users can't read.
fn private_copy(directory: Option<std::path::PathBuf>, name: &str, bytes: &[u8]) -> history::Result<std::path::PathBuf> {
    use std::io::Write as _;
    let directory = directory.ok_or("No cache folder")?;
    std::fs::create_dir_all(&directory)?;
    let copy = tempfile::Builder::new().prefix("view-").tempdir_in(directory)?;
    let path = copy.path().join(name);
    std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?.write_all(bytes)?;
    slint::Timer::single_shot(std::time::Duration::from_secs(600), move || drop(copy));
    Ok(path)
}
