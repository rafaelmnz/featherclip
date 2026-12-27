//! Small AppKit helpers: the `NSWindow` behind a Slint window, and screen geometry.
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSEvent, NSScreen, NSView, NSWindow, NSWindowCollectionBehavior};
use objc2_foundation::{NSPoint, NSRect};
use slint::winit_030::{
    WinitWindowAccessor,
    winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
};

/// The `NSWindow` of a shown Slint window.
pub fn ns_window(window: &slint::Window) -> Option<Retained<NSWindow>> {
    window
        .with_winit_window(|native| {
            let RawWindowHandle::AppKit(handle) = native.window_handle().ok()?.as_raw() else {
                return None;
            };
            // SAFETY: winit hands out the content view of a live window on the main thread.
            let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
            view.window()
        })
        .flatten()
}

/// The history window floats over full-screen apps on every Space and stays out of the Dock
/// and ⌘Tab (it belongs to a menu-bar app).
pub fn make_panel(window: &slint::Window) {
    if let Some(window) = ns_window(window) {
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::Transient,
        );
        window.setHidesOnDeactivate(false);
        // The software renderer's surface is opaque, so the history card's rounded top
        // corners would show black: clip the content to the same 28 pt corners.
        window.setOpaque(false);
        window.setBackgroundColor(Some(&objc2_app_kit::NSColor::clearColor()));
        if let Some(view) = window.contentView() {
            view.setWantsLayer(true);
            use objc2::{msg_send, runtime::AnyObject};
            // SAFETY: a layer-backed view returns its CALayer, which takes these messages.
            unsafe {
                let layer: Option<Retained<AnyObject>> = msg_send![&*view, layer];
                if let Some(layer) = layer {
                    let _: () = msg_send![&*layer, setCornerRadius: 28.0f64];
                    // The top corners: MinY ones in a flipped view, MaxY ones otherwise.
                    let top: usize = if view.isFlipped() { 1 | 2 } else { 4 | 8 };
                    let _: () = msg_send![&*layer, setMaskedCorners: top];
                    let _: () = msg_send![&*layer, setMasksToBounds: true];
                }
            }
        }
    }
}

/// How long a window stays hidden before its memory is given back: reopening it right away
/// costs nothing extra.
const RELEASE_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

/// FeatherClip spends most of its life with no window showing, but a hidden window keeps its
/// last picture (twice: Slint's and Core Animation's copy; tens of MB on a large Retina
/// display). Drops it once the window has been hidden for a moment; Slint draws the whole
/// window again when it shows.
pub fn release_when_hidden<T: slint::ComponentHandle + 'static>(view: slint::Weak<T>) {
    slint::Timer::single_shot(RELEASE_AFTER, move || {
        let Some(ui) = view.upgrade().filter(|ui| !ui.window().is_visible()) else {
            return;
        };
        if let Some(view) = ns_window(ui.window()).and_then(|window| window.contentView()) {
            use objc2::{msg_send, runtime::AnyObject};
            // SAFETY: `layer` and `sublayers` return a CALayer and an array of them (or nil),
            // and nil contents are allowed. The picture is in a sublayer Slint's renderer adds.
            unsafe {
                let layer: Option<Retained<AnyObject>> = msg_send![&*view, layer];
                let layers: Option<Retained<objc2_foundation::NSArray<AnyObject>>> =
                    layer.and_then(|layer| msg_send![&*layer, sublayers]);
                for layer in layers.iter().flat_map(|layers| layers.iter()) {
                    let _: () = msg_send![&*layer, setContents: std::ptr::null::<AnyObject>()];
                }
            }
        }
    });
}

/// FeatherClip is a menu-bar app (`LSUIElement`): while the main window shows it becomes a
/// regular app with a Dock icon and app menu, and goes back to the menu bar when it hides.
/// Event driven: call the returned function when the main window may have been shown or
/// hidden (its focus changes on both); it checks again shortly after, once Slint and AppKit
/// agree on the window's visibility.
pub fn follow_main_window(main: slint::Weak<featherclip_desktop::FeatherClip>) -> impl Fn() + Clone + 'static {
    use objc2_app_kit::NSApplicationActivationPolicy;
    let regular = std::rc::Rc::new(std::cell::Cell::new(None::<bool>));
    let apply = move || {
        let (Some(ui), Some(mtm)) = (main.upgrade(), MainThreadMarker::new()) else {
            return;
        };
        let visible = slint::ComponentHandle::window(&ui).is_visible();
        if regular.get() != Some(visible) {
            regular.set(Some(visible));
            let policy = if visible { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
            NSApplication::sharedApplication(mtm).setActivationPolicy(policy);
            if !visible {
                release_when_hidden(main.clone());
            }
        }
    };
    apply();
    move || {
        apply();
        let again = apply.clone();
        slint::Timer::single_shot(std::time::Duration::from_millis(300), again);
    }
}

/// Whether the system appearance is dark (System Settings › Appearance).
pub fn system_dark() -> bool {
    MainThreadMarker::new().is_some_and(|mtm| {
        NSApplication::sharedApplication(mtm).effectiveAppearance().name().to_string().contains("Dark")
    })
}

/// A screen area in winit's logical coordinates (origin at the top left of the main screen).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The usable area (without the menu bar and the Dock) of the screen with the pointer.
pub fn pointer_screen_area() -> Option<Area> {
    let mtm = MainThreadMarker::new()?;
    let screens = NSScreen::screens(mtm);
    let main_height = screens.firstObject()?.frame().size.height;
    let pointer = NSEvent::mouseLocation();
    let screen = screens
        .iter()
        .find(|screen| contains(screen.frame(), pointer.x, pointer.y))
        .or_else(|| NSScreen::mainScreen(mtm))?;
    Some(flip(screen.visibleFrame(), main_height))
}

fn contains(rect: NSRect, x: f64, y: f64) -> bool {
    x >= rect.origin.x
        && x < rect.origin.x + rect.size.width
        && y >= rect.origin.y
        && y < rect.origin.y + rect.size.height
}

/// AppKit measures from the bottom left of the main screen, winit from its top left.
fn flip(rect: NSRect, main_height: f64) -> Area {
    Area {
        x: rect.origin.x,
        y: main_height - rect.origin.y - rect.size.height,
        width: rect.size.width,
        height: rect.size.height,
    }
}

/// Where the history window goes when it slides out: below the bottom of its screen, or, if
/// another display lies there, in place (it then only fades). The second value is the alpha.
pub fn slid_out_frame(shown: NSRect) -> (NSRect, f64) {
    // A few points stay on the screen: AppKit takes the focus from a window that is entirely
    // off screen.
    let below = NSRect::new(NSPoint::new(shown.origin.x, shown.origin.y - shown.size.height + 4.), shown.size);
    let Some(mtm) = MainThreadMarker::new() else {
        return (shown, 0.);
    };
    let blocked = NSScreen::screens(mtm).iter().any(|screen| {
        let area = screen.frame();
        // The window's own screen does not count.
        let own = shown.origin.x >= area.origin.x
            && shown.origin.x < area.origin.x + area.size.width
            && shown.origin.y >= area.origin.y
            && shown.origin.y < area.origin.y + area.size.height;
        if own {
            return false;
        }
        let overlap_x = below.origin.x < area.origin.x + area.size.width && area.origin.x < below.origin.x + below.size.width;
        let overlap_y = below.origin.y < area.origin.y + area.size.height && area.origin.y < below.origin.y + below.size.height;
        overlap_x && overlap_y
    });
    if blocked { (shown, 0.) } else { (below, 1.) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::{NSPoint, NSSize};

    #[test]
    fn flips_appkit_rectangles_to_top_left_coordinates() {
        // A 1440×900 main screen with a 25 pt menu bar and a 70 pt Dock.
        let visible = NSRect::new(NSPoint::new(0., 70.), NSSize::new(1440., 805.));
        assert_eq!(flip(visible, 900.), Area { x: 0., y: 25., width: 1440., height: 805. });
        // A second screen above the main one.
        let above = NSRect::new(NSPoint::new(0., 900.), NSSize::new(1920., 1080.));
        assert_eq!(flip(above, 900.), Area { x: 0., y: -1080., width: 1920., height: 1080. });
    }
}

