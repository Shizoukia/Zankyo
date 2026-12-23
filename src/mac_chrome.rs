use cpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use objc2::{msg_send, runtime::AnyObject};
use objc2_foundation::NSRect;

pub fn align_window_buttons(ui: &cpui::Ui, height: f32) {
    let insets = ui.title_bar_insets();
    if insets.left <= 0. || insets.height <= 0. {
        return;
    }
    let Ok(handle) = ui.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(view) = handle.as_raw() else {
        return;
    };
    // AppKit can reset the title bar during live resizing. Only move its enclosing view.
    unsafe {
        let view = &*view.ns_view.as_ptr().cast::<AnyObject>();
        let window: *mut AnyObject = msg_send![view, window];
        let Some(window) = window.as_ref() else {
            return;
        };
        let behavior: usize = msg_send![window, collectionBehavior];
        let fullscreen_none = (behavior & !((1 << 7) | (1 << 8))) | (1 << 9);
        if behavior != fullscreen_none {
            let _: () = msg_send![window, setCollectionBehavior: fullscreen_none];
        }
        let zoom: *mut AnyObject = msg_send![window, standardWindowButton: 2usize];
        if let Some(zoom) = zoom.as_ref() {
            let hidden: bool = msg_send![zoom, isHidden];
            if !hidden {
                let _: () = msg_send![zoom,setEnabled:false];
                let _: () = msg_send![zoom,setHidden:true];
            }
        }
        let close: *mut AnyObject = msg_send![window, standardWindowButton: 0usize];
        let Some(close) = close.as_ref() else { return };
        let bar: *mut AnyObject = msg_send![close, superview];
        let Some(bar) = bar.as_ref() else { return };
        let container: *mut AnyObject = msg_send![bar, superview];
        let Some(container) = container.as_ref() else {
            return;
        };
        let frame: NSRect = msg_send![container, frame];
        if (frame.size.height - f64::from(insets.height)).abs() > 1. {
            return;
        }
        let window_rect: NSRect = msg_send![window, frame];
        let bounds: NSRect = msg_send![close, bounds];
        let actual: NSRect =
            msg_send![close, convertRect: bounds, toView: std::ptr::null::<AnyObject>()];
        let delta = window_rect.size.height
            - actual.origin.y
            - actual.size.height * 0.5
            - f64::from(height) * 0.5;
        if delta.abs() >= 0.5 && delta.abs() <= 16. {
            let mut origin = frame.origin;
            origin.y += delta;
            let _: () = msg_send![container, setFrameOrigin: origin];
        }
    }
}
