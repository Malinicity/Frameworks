//! What the runs share to drive a runner: frames to wait for, what it says, and
//! the members a visual graph would call by name.

use godot::classes::Node;
use godot::prelude::*;
use states_godot::StateTreeRunner;
use std::cell::RefCell;
use std::rc::Rc;

/// The arguments of each emission of one signal.
pub(crate) type Heard = Rc<RefCell<Vec<String>>>;

pub(crate) async fn frame(node: &Gd<Node>) {
    let tree = node.get_tree();
    tree.signals().process_frame().to_future().await;
}

/// Tick the runner, each time in a frame of its own.
pub(crate) async fn tick(runner: &mut Gd<StateTreeRunner>, times: u8) {
    let node = runner.clone().upcast::<Node>();
    for _ in 0..times {
        frame(&node).await;
        runner.bind_mut().tick_tree(0.1);
    }
}

pub(crate) fn listen(runner: &mut Gd<StateTreeRunner>, signal: &str) -> Heard {
    let heard: Heard = Rc::default();
    let log = Rc::clone(&heard);
    let hearing = Callable::from_fn("heard", move |arguments| {
        let said = arguments.iter().map(ToString::to_string);
        log.borrow_mut().push(said.collect::<Vec<_>>().join(" "));
    });
    runner.connect(signal, &hearing);
    heard
}

/// Why the last save or restore did nothing.
pub(crate) fn refusal(runner: &Gd<StateTreeRunner>) -> String {
    let said = runner.clone().try_call("record_refusal", &[]);
    said.map_or_else(|_| String::from("missing"), |said| said.to_string())
}

pub(crate) fn junk() -> PackedByteArray {
    PackedByteArray::from(&[1, 2, 3][..])
}
