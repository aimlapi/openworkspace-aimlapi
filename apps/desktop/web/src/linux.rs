//! What a view needs of X11. `wry` puts WebKitGTK into a window of its own inside the client's, over GDK's connection to
//! the display, while GPUI has another connection. So one of them may still ask something of a window that the other has
//! destroyed, and GDK ends the program for that.

use gpui::{App, Subscription, Window};
use gtk::{gdk, glib::WeakRef, prelude::*};
use std::{
    collections::BTreeSet,
    ffi::c_int,
    sync::{Mutex, OnceLock},
};
use wry::WebViewExtUnix;
use x11::xlib;

/// Takes a view out of its window right before that is closed, or the client quits.
///
/// GPUI destroys the window first, with every window in it, and gives up what it showed afterwards. `wry` hides its own
/// window then, and destroys it: that has to be there still.
pub(crate) fn leaves_in_time(view: &wry::WebView, window: &Window, cx: &App) -> [Subscription; 2] {
    let view = view.webview().downgrade();
    let (quits, shown_in) = (view.clone(), window.window_handle().window_id());
    [
        cx.on_window_closed(move |_, closed| {
            if closed == shown_in {
                take_out(&view);
            }
        }),
        cx.on_app_quit(move |_| {
            take_out(&quits);
            async {}
        }),
    ]
}

/// Puts the window that `wry` made for a view beneath the screen itself, unseen. It keeps what is in it.
fn take_out(view: &WeakRef<webkit2gtk::WebView>) {
    let made = view
        .upgrade()
        .and_then(|view| view.toplevel())
        .and_then(|top| top.window())
        .and_then(|window| window.downcast::<gdkx11::X11Window>().ok());
    let (Some(made), Some((display, wire))) = (made, display()) else {
        return;
    };
    display.error_trap_push();
    // SAFETY: GDK's own connection, on its thread. The trap takes the error of a window that is gone already.
    unsafe {
        xlib::XUnmapWindow(wire, made.xid());
        xlib::XReparentWindow(wire, made.xid(), xlib::XDefaultRootWindow(wire), 0, 0);
    }
    // GPUI's connection is another one: it goes on when the display has done this.
    display.upcast_ref::<gdk::Display>().sync();
    display.error_trap_pop_ignored();
}

fn display() -> Option<(gdkx11::X11Display, *mut xlib::Display)> {
    use gtk::glib::translate::ToGlibPtr;
    let display = gdk::Display::default()?.downcast::<gdkx11::X11Display>();
    let display = display.ok()?;
    // SAFETY: The display is there, and its connection lives as long as it does.
    let wire = unsafe { gdkx11::ffi::gdk_x11_display_get_xdisplay(display.to_glib_none().0) };
    Some((display, wire))
}

type Handler = unsafe extern "C" fn(*mut xlib::Display, *mut xlib::XErrorEvent) -> c_int;
/// Who heard of errors before the client did: GDK, once it has begun.
static BEFORE: OnceLock<Option<Handler>> = OnceLock::new();
/// The kinds of requests that named a window that is gone.
static NOTED: Mutex<BTreeSet<u8>> = Mutex::new(BTreeSet::new());

/// From here on a request that comes too late for its window is noted, and the client goes on. Any other error stays
/// GDK's, which ends the program for it.
///
/// While GDK expects errors itself, between the push and the pop of a trap, it puts its own handler in this one's place.
pub(crate) fn outlive_gone_windows() {
    // SAFETY: `hear` keeps to what Xlib asks of a handler: it makes no request.
    BEFORE.get_or_init(|| unsafe { xlib::XSetErrorHandler(Some(hear)) });
}

unsafe extern "C" fn hear(wire: *mut xlib::Display, error: *mut xlib::XErrorEvent) -> c_int {
    // SAFETY: Xlib passes an error that is there as long as this runs.
    let (code, request, window) = unsafe {
        let error = &*error;
        (error.error_code, error.request_code, error.resourceid)
    };
    // For what draws into a window that is gone, it is a drawable that is.
    let gone = matches!(code, xlib::BadWindow | xlib::BadDrawable);
    #[cfg(feature = "testing")]
    let gone = gone && !testing::STRICT.load(std::sync::atomic::Ordering::Relaxed);
    if !gone {
        let before = BEFORE.get().copied().flatten();
        // SAFETY: The handler that Xlib had, with what Xlib passed.
        return before.map_or(0, |before| unsafe { before(wire, error) });
    }
    // Once for each kind. GDK lets some of its own come late on purpose, whenever a view goes, and they look the same.
    if NOTED.lock().is_ok_and(|mut noted| noted.insert(request)) {
        eprintln!("The X request {request} came too late for the window {window:#x}.");
    }
    0
}

#[cfg(feature = "testing")]
pub(crate) mod testing {
    use super::{NOTED, display};
    use std::{
        collections::BTreeSet,
        sync::atomic::{AtomicBool, Ordering},
    };
    use x11::xlib;

    pub(super) static STRICT: AtomicBool = AtomicBool::new(false);

    /// Whether GDK hears of windows that are gone as well, and ends the program for the first that it did not expect.
    pub fn end_for_gone_windows(ends: bool) {
        STRICT.store(ends, Ordering::Relaxed);
    }

    /// Asks something of a window that was just destroyed, and answers which kinds of requests were noted so far.
    pub fn ask_a_gone_window() -> BTreeSet<u8> {
        if let Some((_, wire)) = display() {
            // SAFETY: GDK's own connection, on its thread, and a window that nobody else knows.
            unsafe {
                let root = xlib::XDefaultRootWindow(wire);
                let gone = xlib::XCreateSimpleWindow(wire, root, 0, 0, 1, 1, 0, 0, 0);
                xlib::XDestroyWindow(wire, gone);
                xlib::XRaiseWindow(wire, gone);
                xlib::XSync(wire, xlib::False);
            }
        }
        NOTED.lock().map(|noted| noted.clone()).unwrap_or_default()
    }
}
