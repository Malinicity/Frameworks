//! The Linux end: an AT-SPI provider that answers for the editor's window.

use super::Request;
use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Rect, TreeUpdate,
};
use accesskit_unix::Adapter;
use iced::futures::channel::mpsc::UnboundedSender;
use std::cell::RefCell;

thread_local! {
    // Every call reaches this from the thread that runs the window.
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
}

// The provider calls the three handlers from a thread of its own.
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

struct Deactivation;

impl DeactivationHandler for Deactivation {
    // Nothing is held for one client: the next one asks for the tree again.
    fn deactivate_accessibility(&mut self) {}
}

pub fn attach(requests: UnboundedSender<Request>, focused: bool) {
    let mut adapter = Adapter::new(
        Activation(requests.clone()),
        Actions(requests),
        Deactivation,
    );
    adapter.update_window_focus_state(focused);
    ADAPTER.with_borrow_mut(|slot| *slot = Some(adapter));
}

pub fn publish(update: TreeUpdate) {
    ADAPTER.with_borrow_mut(|slot| {
        if let Some(adapter) = slot {
            adapter.update_if_active(|| update);
        }
    });
}

/// Screen positions are taken from the inner area alone, and iced reports no
/// outer size: one area stands for both.
pub fn place(area: Rect) {
    ADAPTER.with_borrow_mut(|slot| {
        if let Some(adapter) = slot {
            adapter.set_root_window_bounds(area, area);
        }
    });
}

/// The provider cannot see the window: it is told when it holds the keyboard.
pub fn focus(held: bool) {
    ADAPTER.with_borrow_mut(|slot| {
        if let Some(adapter) = slot {
            adapter.update_window_focus_state(held);
        }
    });
}
