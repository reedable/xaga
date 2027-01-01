//! In macOS full screen, the title bar slides over the toolbar to show the
//! window buttons. This switches that bar off and puts the system's own buttons
//! in the window instead, where they fade in under the pointer.

use std::cell::{Cell, OnceCell};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSViewFrameDidChangeNotification, NSWindow, NSWindowButton,
    NSWindowDidEnterFullScreenNotification, NSWindowStyleMask,
    NSWindowWillExitFullScreenNotification, NSWorkspace,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize};
use tauri::Manager;

/// The toolbar row, and the space the page reserves for the window buttons.
const HEIGHT: f64 = 52.0;
const WIDTH: f64 = 82.0;

struct Ivars {
    app: tauri::AppHandle,
    hovered: Cell<bool>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements that this breaks.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Buttons;

    impl Buttons {
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: Option<&AnyObject>) {
            self.show(true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: Option<&AnyObject>) {
            self.show(false);
        }

        /// AppKit asks a button's superview this to draw the hover symbols.
        #[unsafe(method(_mouseInGroup:))]
        fn mouse_in_group(&self, _button: Option<&AnyObject>) -> bool {
            self.ivars().hovered.get()
        }

        /// `wry` and `tao` move the buttons that `standardWindowButton` returns, and
        /// that includes some of these.
        #[unsafe(method(xagaButtonMoved:))]
        fn button_moved(&self, _notification: Option<&AnyObject>) {
            self.place();
        }

        /// Closes through Tauri, so the shutdown that guards unsaved work runs.
        #[unsafe(method(xagaClose:))]
        fn close(&self, _sender: Option<&AnyObject>) {
            if let Some(window) = self.ivars().app.get_webview_window("main")
                && let Err(error) = window.close()
            {
                log::error!("close from full screen: {error}");
            }
        }
    }
);

impl Buttons {
    fn place(&self) {
        for (index, button) in self.subviews().into_iter().enumerate() {
            button.setFrameOrigin(NSPoint::new(19.0 + 23.0 * index as f64, HEIGHT / 2.0 - 7.0));
        }
    }

    fn show(&self, hovered: bool) {
        self.ivars().hovered.set(hovered);
        for button in self.subviews() {
            button.setNeedsDisplay(true);
        }
        let alpha: f64 = if hovered { 1.0 } else { 0.0 };
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
            self.setAlphaValue(alpha);
        } else {
            // SAFETY: the animator proxy accepts the view's own setters.
            unsafe {
                let animator: Retained<AnyObject> = msg_send![self, animator];
                let _: () = msg_send![&animator, setAlphaValue: alpha];
            }
        }
    }

    fn new(mtm: MainThreadMarker, app: tauri::AppHandle, window: &NSWindow) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            app,
            hovered: Cell::new(false),
        });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDTH, HEIGHT));
        // SAFETY: `initWithFrame:` is NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // SAFETY: the view owns the tracking area that names it.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                mtm.alloc(),
                frame,
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveAlways
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&this),
                None,
            )
        };
        this.addTrackingArea(&area);
        let style = window.styleMask();
        for kind in [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            let Some(button) = NSWindow::standardWindowButton_forStyleMask(kind, style, mtm) else {
                continue;
            };
            if kind == NSWindowButton::MiniaturizeButton {
                button.setEnabled(false);
            }
            if kind == NSWindowButton::CloseButton {
                // SAFETY: the view implements the action and outlives its button.
                unsafe {
                    button.setTarget(Some(&this));
                    button.setAction(Some(sel!(xagaClose:)));
                }
            }
            this.addSubview(&button);
            button.setPostsFrameChangedNotifications(true);
            // SAFETY: the view implements the selector, and AppKit drops the
            // observer when the view is deallocated.
            unsafe {
                NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                    &this,
                    sel!(xagaButtonMoved:),
                    Some(NSViewFrameDidChangeNotification),
                    Some(&button),
                );
            }
        }
        this.place();
        this.setAlphaValue(0.0);
        this
    }
}

thread_local! {
    static WATCHING: OnceCell<()> = const { OnceCell::new() };
    static BUTTONS: std::cell::RefCell<Option<Retained<Buttons>>> =
        const { std::cell::RefCell::new(None) };
}

fn main_window(app: &tauri::AppHandle) -> Option<(&'static NSWindow, MainThreadMarker)> {
    let pointer = app.get_webview_window("main")?.ns_window().ok()?;
    let mtm = MainThreadMarker::new()?;
    // SAFETY: Tauri returns the live main NSWindow, which lasts as long as the
    // app, and the marker shows that we are on the main thread.
    Some((unsafe { &*pointer.cast::<NSWindow>() }, mtm))
}

/// Hides or restores the sliding bar. In full screen AppKit moves the window's
/// own buttons into it.
fn set_bar_hidden(window: &NSWindow, hidden: bool) {
    let Some(close) = window.standardWindowButton(NSWindowButton::CloseButton) else {
        return;
    };
    let Some(bar) = close.window() else {
        return;
    };
    // The title view and its container.
    // SAFETY: views are read on the main thread while their window is alive.
    if let Some(container) = unsafe { close.superview().and_then(|title| title.superview()) } {
        container.setHidden(hidden);
    }
    if !std::ptr::eq(&*bar, window) {
        bar.setIgnoresMouseEvents(hidden);
    }
}

fn enter(app: &tauri::AppHandle) {
    let Some((window, mtm)) = main_window(app) else {
        return;
    };
    set_bar_hidden(window, true);
    BUTTONS.with_borrow_mut(|slot| {
        let Some(content) = window.contentView() else {
            return;
        };
        let buttons = slot.get_or_insert_with(|| Buttons::new(mtm, app.clone(), window));
        let (y, margin) = if content.isFlipped() {
            (0.0, NSAutoresizingMaskOptions::ViewMaxYMargin)
        } else {
            (
                content.bounds().size.height - HEIGHT,
                NSAutoresizingMaskOptions::ViewMinYMargin,
            )
        };
        buttons.setFrameOrigin(NSPoint::new(0.0, y));
        buttons.setAutoresizingMask(margin);
        content.addSubview(buttons);
    });
}

fn leave(app: &tauri::AppHandle) {
    let Some((window, _)) = main_window(app) else {
        return;
    };
    set_bar_hidden(window, false);
    if let Some(buttons) = BUTTONS.with_borrow_mut(Option::take) {
        buttons.removeFromSuperview();
    }
}

/// Follows the main window into and out of full screen. Safe to call often.
pub(crate) fn watch(app: &tauri::AppHandle) {
    let Some((window, _)) = main_window(app) else {
        return;
    };
    WATCHING.with(|once| {
        once.get_or_init(|| {
            type Handler = fn(&tauri::AppHandle);
            // SAFETY: AppKit's notification names are constant for the process.
            let changes: [(_, Handler); 2] = unsafe {
                [
                    (NSWindowDidEnterFullScreenNotification, enter),
                    (NSWindowWillExitFullScreenNotification, leave),
                ]
            };
            for (name, handle) in changes {
                let app = app.clone();
                let block = RcBlock::new(move |_: NonNull<NSNotification>| handle(&app));
                // SAFETY: AppKit posts window notifications on the main thread,
                // where the block runs.
                let observer = unsafe {
                    NSNotificationCenter::defaultCenter()
                        .addObserverForName_object_queue_usingBlock(
                            Some(name),
                            Some(window),
                            None,
                            &block,
                        )
                };
                // Observed until the app exits.
                std::mem::forget(observer);
            }
            // A window restored into full screen may already be there.
            if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
                enter(app);
            }
        });
    });
}
