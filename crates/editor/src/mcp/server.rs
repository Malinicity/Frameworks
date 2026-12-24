//! The server at work. One thread reads, so a cancellation is heard while
//! another runs the calls, one at a time and in the order they came.

use super::protocol::{Reply, Session, complete};
use super::wire::{
    self, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, Incoming, Line, Out, held,
};
use crate::api::{self, VERSION, Verb, Workspace, number, object, text};
use builder::Json;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;

/// Calls taken and not yet answered, the one that runs included.
const WAITING: usize = 16;

struct Call {
    id: Json,
    verb: Verb,
    arguments: Vec<(String, Json)>,
    current: bool,
    cancel: Arc<AtomicBool>,
}

/// The calls that can still be cancelled.
type Waiting = Mutex<Vec<(Json, Arc<AtomicBool>)>>;

/// Serve `input` until it ends, which stops what is running. False when the
/// client could not be heard or spoken to.
pub(super) fn serve(workspace: &Workspace, input: impl BufRead, output: impl Write + Send) -> bool {
    let out = Out::new(output);
    let waiting = Waiting::default();
    let (calls, queue) = channel();
    let heard = thread::scope(|scope| {
        scope.spawn(|| work(workspace, queue, &waiting, &out));
        let heard = listen(workspace, input, &calls, &waiting, &out);
        // Nothing can be answered any more, so nothing goes on.
        for (_, cancel) in held(&waiting).iter() {
            cancel.store(true, Ordering::Release);
        }
        drop(calls);
        heard
    });
    heard && !out.lost()
}

fn listen(
    workspace: &Workspace,
    mut input: impl BufRead,
    calls: &Sender<Call>,
    waiting: &Waiting,
    out: &Out<impl Write>,
) -> bool {
    let mut session = Session::default();
    let most = workspace.limits().request;
    loop {
        let bytes = match wire::line(&mut input, most) {
            Ok(Line::Held(bytes)) => bytes,
            Ok(Line::TooLong) => {
                let why = "The message is over the limit";
                out.send(&wire::error(None, INVALID_REQUEST, why, None));
                continue;
            }
            Ok(Line::End) => return true,
            Err(_) => return false,
        };
        if bytes.trim_ascii().is_empty() {
            continue;
        }
        match wire::read(&bytes) {
            Err(fault) => {
                let id = fault.id.as_ref();
                out.send(&wire::error(id, fault.code, fault.message, None));
            }
            Ok(Incoming::Response) => {}
            Ok(Incoming::Notification { method, params }) => {
                if method == "notifications/cancelled" {
                    cancel(&params, waiting);
                }
            }
            Ok(Incoming::Request { id, method, params }) => {
                match session.answer(workspace, &method, params) {
                    Reply::Result(result) => out.send(&wire::result(&id, result)),
                    Reply::Error {
                        code,
                        message,
                        data,
                    } => out.send(&wire::error(Some(&id), code, message, data)),
                    Reply::Call {
                        verb,
                        arguments,
                        current,
                    } => {
                        let call = Call {
                            id,
                            verb,
                            arguments,
                            current,
                            cancel: Arc::default(),
                        };
                        take(call, calls, waiting, out);
                    }
                }
            }
        }
    }
}

/// Queue `call`, unless its identity is in use or too many are waiting.
fn take(call: Call, calls: &Sender<Call>, waiting: &Waiting, out: &Out<impl Write>) {
    let mut open = held(waiting);
    let taken = open
        .iter()
        .any(|(id, cancel)| *id == call.id && !cancel.load(Ordering::Acquire));
    if taken {
        let why = "A request with this id is still running";
        out.send(&wire::error(Some(&call.id), INVALID_REQUEST, why, None));
    } else if open.len() >= WAITING {
        out.send(&wire::busy(&call.id, WAITING));
    } else {
        open.push((call.id.clone(), Arc::clone(&call.cancel)));
        let id = call.id.clone();
        if calls.send(call).is_err() {
            let why = "The server can no longer run tools";
            out.send(&wire::error(Some(&id), INTERNAL_ERROR, why, None));
        }
    }
}

/// One that names no running call is ignored.
fn cancel(params: &[(String, Json)], waiting: &Waiting) {
    let Some((_, id)) = params.iter().find(|(name, _)| name == "requestId") else {
        return;
    };
    for (_, cancel) in held(waiting).iter().filter(|(held, _)| held == id) {
        cancel.store(true, Ordering::Release);
    }
}

/// A cancelled call is not answered, whether or not it had already run.
fn work(workspace: &Workspace, queue: Receiver<Call>, waiting: &Waiting, out: &Out<impl Write>) {
    for call in queue {
        let stopped = Arc::clone(&call.cancel);
        let answer = (!stopped.load(Ordering::Acquire)).then(|| run(workspace, call));
        held(waiting).retain(|(_, cancel)| !Arc::ptr_eq(cancel, &stopped));
        if let Some(answer) = answer
            && !stopped.load(Ordering::Acquire)
        {
            out.send(&answer);
        }
    }
}

/// Ask the interface, as `editor api` does, and wrap what it answers. A
/// refusal and a failure are errors of the tool.
fn run(workspace: &Workspace, call: Call) -> Json {
    let mut arguments = call.arguments;
    let at = arguments.iter().position(|(name, _)| name == "version");
    let version = match at {
        Some(at) => arguments.swap_remove(at).1,
        None => number(VERSION),
    };
    let request = object([
        ("version", version),
        ("id", text("mcp")),
        ("verb", text(call.verb.name())),
        ("params", Json::Object(arguments)),
    ]);
    let Some(request) = request.write() else {
        // The reader takes a few numbers that JSON does not write so.
        let why = "The arguments are not JSON";
        return wire::error(Some(&call.id), INVALID_PARAMS, why, None);
    };
    let session = workspace.stopped_by(call.cancel);
    let response = api::answer(&session, request.as_bytes());
    let written = response.write(session.limits().response);
    let content = object([("type", text("text")), ("text", Json::Text(written.text))]);
    let members = Vec::from([
        ("content", Json::List(Vec::from([content]))),
        ("isError", Json::Bool(!written.done)),
    ]);
    wire::result(&call.id, complete(members, call.current))
}
