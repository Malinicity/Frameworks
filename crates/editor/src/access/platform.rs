//! The Windows end: a UI Automation provider attached to the editor window.

use super::Request;
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use accesskit_windows::{HWND, SubclassingAdapter};
use iced::futures::channel::mpsc::UnboundedSender;
use iced::window::raw_window_handle::RawWindowHandle;
use std::cell::RefCell;

thread_local! {
    // The adapter belongs to the thread that owns the window.
    static ADAPTER: RefCell<Option<SubclassingAdapter>> = const { RefCell::new(None) };
}

struct Activation(UnboundedSender<Request>);

impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        super::activate();
        // A closed channel means the editor is shutting down.
        drop(self.0.unbounded_send(Request::Activated));
        None
    }
}

struct Actions(UnboundedSender<Request>);

impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let request = match request.action {
            Action::Click => Request::Press(request.target_node),
            Action::Focus => Request::Focus(request.target_node),
            _ => return,
        };
        drop(self.0.unbounded_send(request));
    }
}

/// Must run on the window's thread, before the window is first shown.
#[must_use]
pub fn attach(window: &dyn iced::window::Window, requests: UnboundedSender<Request>) -> bool {
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return false;
    };
    let hwnd = HWND(handle.hwnd.get() as *mut std::ffi::c_void);
    let adapter = SubclassingAdapter::new(hwnd, Activation(requests.clone()), Actions(requests));
    ADAPTER.with_borrow_mut(|slot| *slot = Some(adapter));
    true
}

pub fn publish(update: TreeUpdate) {
    let events = ADAPTER.with_borrow_mut(|slot| {
        slot.as_mut()
            .and_then(|adapter| adapter.update_if_active(|| update))
    });
    // Raising calls into UI Automation, which may call back into the window.
    if let Some(events) = events {
        events.raise();
    }
}
