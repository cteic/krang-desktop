//! The mark in the Mac's menu bar: a press brings the window to the front,
//! and a number beside it says how many chats wait for the person.

use std::cell::Cell;

/// What stands beside the mark: nothing, or how many chats need an answer.
fn words(waiting: usize) -> String {
    match waiting {
        0 => String::new(),
        count => format!(" {count}"),
    }
}

/// Shows the mark with this count, or with none takes it away. It does
/// nothing off a Mac, or off the window's own thread.
pub fn show(waiting: Option<usize>) {
    thread_local! {
        static SHOWN: Cell<Option<usize>> = const { Cell::new(None) };
    }
    if SHOWN.replace(waiting) == waiting {
        return;
    }
    #[cfg(target_os = "macos")]
    mac::show(waiting);
    #[cfg(not(target_os = "macos"))]
    let _ = waiting.map(words);
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{NSApplication, NSImage, NSStatusBar, NSStatusItem};
    use objc2_foundation::{NSData, NSSize, NSString};

    const MARK: &[u8] = include_bytes!("../../assets/icon/menu-bar.png");
    /// The picture is twice this, so it is sharp on a Retina screen.
    const SIDE: f64 = 18.0;
    /// As wide as what is in it: `NSVariableStatusItemLength`.
    const FITTED: f64 = -1.0;

    define_class!(
        // SAFETY: NSObject has no rules for a subclass, and this one has no
        // Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "KrangMenuBarPress"]
        struct Press;

        impl Press {
            #[unsafe(method(open:))]
            fn open(&self, _sender: Option<&AnyObject>) {
                let app = NSApplication::sharedApplication(self.mtm());
                #[allow(deprecated)]
                app.activateIgnoringOtherApps(true);
                for window in app.windows() {
                    if window.canBecomeKeyWindow() {
                        window.deminiaturize(None);
                        window.makeKeyAndOrderFront(None);
                    }
                }
            }
        }
    );

    struct Item {
        item: Retained<NSStatusItem>,
        /// The button holds its target weakly, so it is kept here.
        _press: Retained<Press>,
    }

    thread_local! {
        static ITEM: RefCell<Option<Item>> = const { RefCell::new(None) };
    }

    fn add(main: MainThreadMarker) -> Option<Item> {
        let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(MARK))?;
        image.setSize(NSSize::new(SIDE, SIDE));
        image.setTemplate(true);
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(FITTED);
        let button = item.button(main)?;
        button.setImage(Some(&image));
        // SAFETY: `init` of a subclass of NSObject that has no fields.
        let press: Retained<Press> = unsafe { msg_send![Press::alloc(main), init] };
        let target: &AnyObject = press.as_ref();
        // SAFETY: the target answers `open:` with one object, and lives as
        // long as the item.
        unsafe {
            button.setTarget(Some(target));
            button.setAction(Some(sel!(open:)));
        }
        Some(Item {
            item,
            _press: press,
        })
    }

    pub fn show(waiting: Option<usize>) {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        ITEM.with_borrow_mut(|kept| match waiting {
            None => {
                if let Some(gone) = kept.take() {
                    NSStatusBar::systemStatusBar().removeStatusItem(&gone.item);
                }
            }
            Some(waiting) => {
                if kept.is_none() {
                    *kept = add(main);
                }
                if let Some(button) = kept.as_ref().and_then(|kept| kept.item.button(main)) {
                    button.setTitle(&NSString::from_str(&super::words(waiting)));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_count_is_shown_only_when_a_chat_waits() {
        assert_eq!(super::words(0), "");
        assert_eq!(super::words(3), " 3");
    }
}
