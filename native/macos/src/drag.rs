//! Dragging a history card into another app with an `NSDraggingSession`: text as a string,
//! images as a PNG file (in the private viewer folder, swept like "Open image" copies), file
//! clips as their file. The drag image is the card itself.
use crate::appkit;
use featherclip_core::history::{self, Clip, Kind};
use featherclip_desktop::{DragGeometry, HistoryWindow};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource,
    NSImage, NSPasteboardWriting,
};
use objc2_foundation::{NSArray, NSData, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL};
use slint::ComponentHandle;
use std::cell::RefCell;

struct SourceIvars {
    ended: Box<dyn Fn(bool)>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = SourceIvars]
    struct DragSource;

    unsafe impl NSObjectProtocol for DragSource {}

    unsafe impl NSDraggingSource for DragSource {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn mask(&self, _session: &NSDraggingSession, _context: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _session: &NSDraggingSession, _point: NSPoint, operation: NSDragOperation) {
            (self.ivars().ended)(operation != NSDragOperation::None);
        }
    }
);

thread_local! {
    /// The source of the drag in progress (AppKit holds it weakly).
    static SOURCE: RefCell<Option<Retained<DragSource>>> = const { RefCell::new(None) };
}

/// Starts the drag; `ended(dropped)` runs on the main thread when it is over.
pub fn start(
    ui: &HistoryWindow,
    clip: &Clip,
    geometry: DragGeometry,
    viewer_directory: Option<std::path::PathBuf>,
    ended: impl Fn(bool) + 'static,
) -> history::Result<()> {
    let mtm = MainThreadMarker::new().ok_or("Not on the main thread")?;
    let window = appkit::ns_window(ui.window()).ok_or("The history window is not open")?;
    let view = window.contentView().ok_or("The history window has no view")?;
    let event = NSApplication::sharedApplication(mtm).currentEvent().ok_or("No pointer event to drag from")?;

    let writer: Retained<ProtocolObject<dyn NSPasteboardWriting>> = match clip.kind {
        Kind::Text | Kind::Link | Kind::Html => ProtocolObject::from_retained(NSString::from_str(&clip.body)),
        Kind::Image => {
            let png = clip.image.as_deref().ok_or("Missing image")?;
            let path = private_copy(viewer_directory, &clip.body, png)?;
            ProtocolObject::from_retained(NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy())))
        }
        Kind::File => {
            let path = clip.file.as_ref().and_then(|file| file.path.clone()).ok_or("The file has not arrived yet")?;
            ProtocolObject::from_retained(NSURL::fileURLWithPath(&NSString::from_str(&path)))
        }
    };
    let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), &writer);

    // The card as drag image, where it sits in the window (AppKit views count from the bottom
    // unless flipped).
    let (pixels, _) = featherclip_desktop::dock::card_snapshot(ui.window(), geometry.clone())?;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(pixels.as_bytes(), pixels.width(), pixels.height(), image::ExtendedColorType::Rgba8)
        .map_err(|error| error.to_string())?;
    let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&png)).ok_or("Could not draw the card")?;
    let height = view.bounds().size.height;
    let y = if view.isFlipped() { geometry.y as f64 } else { height - geometry.y as f64 - geometry.height as f64 };
    let frame = NSRect::new(NSPoint::new(geometry.x as f64, y), NSSize::new(geometry.width as f64, geometry.height as f64));
    image.setSize(frame.size);
    unsafe { item.setDraggingFrame_contents(frame, Some(&*(Retained::as_ptr(&image) as *const AnyObject))) };

    let source = DragSource::alloc(mtm).set_ivars(SourceIvars {
        ended: Box::new(move |dropped| {
            ended(dropped);
            SOURCE.with(|source| source.borrow_mut().take());
        }),
    });
    let source: Retained<DragSource> = unsafe { msg_send![super(source), init] };
    let items = NSArray::from_retained_slice(&[item]);
    view.beginDraggingSessionWithItems_event_source(&items, &event, ProtocolObject::from_ref(&*source));
    SOURCE.with(|slot| *slot.borrow_mut() = Some(source));
    Ok(())
}

/// A 0600 copy in a 0700 "view-" folder of the viewer directory, removed after ten minutes
/// (or at the next start), like the copies "Open image" makes.
fn private_copy(directory: Option<std::path::PathBuf>, name: &str, bytes: &[u8]) -> history::Result<std::path::PathBuf> {
    use std::{
        io::Write as _,
        os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    };
    let directory = directory.ok_or("No cache folder")?;
    std::fs::DirBuilder::new().mode(0o700).recursive(true).create(&directory)?;
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
    let copy = tempfile::Builder::new()
        .prefix("view-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(directory)?;
    let path = copy.path().join(name);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?.write_all(bytes)?;
    slint::Timer::single_shot(std::time::Duration::from_secs(600), move || drop(copy));
    Ok(path)
}

use image::ImageEncoder as _;
use objc2::AllocAnyThread as _;
