//! The menu bar icon. Slint's `SystemTrayIcon` draws the image as it is and shows its title
//! next to it, so on macOS FeatherClip makes its own status item: the top-bar icon as a
//! template image (macOS tints it for light and dark menu bars) with the same three items as
//! `FeatherClipTray`. Left click opens or closes the history; right click shows the menu (`MACOS.md` §2).
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSApplication, NSCellImagePosition, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSMenu, NSMenuItem, NSStatusBar,
    NSStatusItem, NSVariableStatusItemLength,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    time::Duration,
};
use objc2_foundation::{NSData, NSObject, NSObjectProtocol, NSPoint, NSSize, NSString};

pub const OPEN_MAIN: isize = 0;
pub const HISTORY: isize = 1;
pub const QUIT: isize = 2;
/// A left click on the icon.
pub const TOGGLE_HISTORY: isize = 3;

thread_local! {
    static SHOWN: RefCell<Option<Retained<NSStatusItem>>> = const { RefCell::new(None) };
    /// The newest `notify`: an older one doesn't take its text away.
    static NOTICE: Cell<u64> = const { Cell::new(0) };
}

/// Shows a few words next to the menu bar icon for four seconds.
pub fn notify(message: &str) {
    let id = NOTICE.get() + 1;
    NOTICE.set(id);
    set_title(message);
    slint::Timer::single_shot(Duration::from_secs(4), move || {
        if NOTICE.get() == id {
            set_title("");
        }
    });
}

fn set_title(title: &str) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    SHOWN.with_borrow(|item| {
        if let Some(button) = item.as_ref().and_then(|item| item.button(mtm)) {
            button.setImagePosition(if title.is_empty() {
                NSCellImagePosition::ImageOnly
            } else {
                NSCellImagePosition::ImageLeft
            });
            button.setTitle(&NSString::from_str(title));
        }
    });
}

struct TargetIvars {
    handle: Box<dyn Fn(isize)>,
    /// The status item and its menu, shown only on a right click (or Control-click).
    menu: OnceCell<(Retained<NSStatusItem>, Retained<NSMenu>)>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = TargetIvars]
    struct MenuTarget;

    unsafe impl NSObjectProtocol for MenuTarget {}

    impl MenuTarget {
        #[unsafe(method(activated:))]
        fn activated(&self, sender: &NSMenuItem) {
            (self.ivars().handle)(sender.tag());
        }

        /// Left click opens or closes the history; right click (or Control-click) shows the menu.
        #[unsafe(method(clicked:))]
        fn clicked(&self, _sender: &AnyObject) {
            let Some(mtm) = MainThreadMarker::new() else { return };
            let event = NSApplication::sharedApplication(mtm).currentEvent();
            let menu_click = event.is_some_and(|event| {
                event.r#type() == NSEventType::RightMouseUp
                    || event.modifierFlags().contains(NSEventModifierFlags::Control)
            });
            if !menu_click {
                (self.ivars().handle)(TOGGLE_HISTORY);
                return;
            }
            if let Some((item, menu)) = self.ivars().menu.get()
                && let Some(button) = item.button(mtm)
            {
                // Just below the icon, like the menus of other menu bar items.
                let bounds = button.bounds();
                let y = if button.isFlipped() { bounds.size.height + 5. } else { -5. };
                menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(0., y), Some(&button));
            }
        }
    }
);

pub struct StatusItem {
    _item: Retained<NSStatusItem>,
    _menu: Retained<NSMenu>,
    _target: Retained<MenuTarget>,
}

impl StatusItem {
    /// `handle` receives `OPEN_MAIN`, `HISTORY`, `TOGGLE_HISTORY` or `QUIT` on the main thread.
    pub fn new(handle: impl Fn(isize) + 'static) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let target = MenuTarget::alloc(mtm).set_ivars(TargetIvars { handle: Box::new(handle), menu: OnceCell::new() });
        let target: Retained<MenuTarget> = unsafe { msg_send![super(target), init] };
        let menu = NSMenu::new(mtm);
        for (title, tag, key) in
            [("Open FeatherClip", OPEN_MAIN, ""), ("Clipboard History", HISTORY, ""), ("Quit FeatherClip", QUIT, "q")]
        {
            if tag == QUIT {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    Some(sel!(activated:)),
                    &NSString::from_str(key),
                )
            };
            item.setTag(tag);
            unsafe { item.setTarget(Some(&target)) };
            menu.addItem(&item);
        }
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = item.button(mtm) {
            let png = include_bytes!("../../desktop/ui/icons/featherclip-tray.png");
            if let Some(image) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png)) {
                image.setSize(NSSize { width: 18., height: 18. });
                image.setTemplate(true);
                button.setImage(Some(&image));
            }
            button.setToolTip(Some(&NSString::from_str("FeatherClip")));
            unsafe {
                button.setTarget(Some(&target));
                button.setAction(Some(sel!(clicked:)));
            }
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        }
        SHOWN.set(Some(item.clone()));
        let _ = target.ivars().menu.set((item.clone(), menu.clone()));
        Some(Self { _item: item, _menu: menu, _target: target })
    }
}
