//! The semantic identity of a compilation: what the artifact means, apart from
//! the machine that will build it. Positions, views, sessions, times and
//! breakpoints are not part of it.

use crate::emit::Generated;
use crate::fnv::Fnv;
use crate::origin::{Origin, PartKind};
use visual::graph::Pin;

/// The version of the compiler.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The shape of what the emitter writes; raised when it changes.
// A fault says which input caused it.
pub const SCHEMA: u32 = 7;
/// The catalog of operations the compiler understands.
pub const CATALOG: u32 = 1;

/// The inputs that are ever to blame for a fault.
fn pinned(hash: &mut Fnv, pin: Option<Pin>) {
    let (kind, number) = match pin {
        None => (0, 0),
        Some(Pin::Target) => (1, 0),
        Some(Pin::Right) => (2, 0),
        Some(Pin::Value) => (3, 0),
        Some(Pin::Port(id)) => (4, id.number()),
        Some(_) => (5, 0),
    };
    hash.feed(&[kind]);
    hash.number(u128::from(number));
}

fn origin(hash: &mut Fnv, held: &Origin) {
    match held {
        Origin::Node {
            document,
            graph,
            node,
            through,
            pin,
        } => {
            hash.feed(&[1]);
            hash.number(*document);
            hash.number(u128::from(graph.number()));
            hash.number(node.number() as u128);
            hash.number(through.len() as u128);
            for step in through {
                hash.number(u128::from(step.graph.number()));
                hash.number(step.node.number() as u128);
            }
            pinned(hash, *pin);
        }
        Origin::Declaration { document, symbol } => {
            hash.feed(&[2]);
            hash.number(*document);
            hash.number(u128::from(symbol.number()));
        }
        Origin::Glue { document, why } => {
            hash.feed(&[3]);
            hash.number(*document);
            hash.blob(why.as_bytes());
        }
        Origin::Part {
            document,
            symbol,
            part,
        } => {
            hash.feed(&[5]);
            hash.number(*document);
            hash.number(u128::from(symbol.number()));
            hash.feed(&[match part.kind {
                PartKind::Rule => 0,
                PartKind::Task => 1,
                PartKind::Test => 2,
            }]);
            hash.number(u128::from(part.id));
            hash.number(u128::from(part.state));
            hash.number(u128::from(part.at));
        }
        Origin::State {
            document,
            symbol,
            state,
            name,
        } => {
            hash.feed(&[4]);
            hash.number(*document);
            hash.number(u128::from(symbol.number()));
            hash.number(u128::from(*state));
            hash.blob(name.as_bytes());
        }
    }
}

impl Generated {
    /// The same program, compiled by the same compiler, has the same number.
    pub fn identity(&self) -> u64 {
        let mut hash = Fnv::new();
        hash.blob(VERSION.as_bytes());
        hash.number(u128::from(SCHEMA));
        hash.number(u128::from(CATALOG));

        let mut documents = self.documents.clone();
        if let Some(dependencies) = documents.get_mut(1..) {
            dependencies.sort_unstable();
        }
        hash.number(documents.len() as u128);
        for document in documents {
            hash.number(document);
        }
        hash.number(self.declarations.len() as u128);
        for (document, symbol) in &self.declarations {
            hash.number(*document);
            hash.number(u128::from(*symbol));
        }
        let mut files: Vec<_> = self.files.iter().collect();
        files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        hash.number(files.len() as u128);
        for file in files {
            hash.blob(file.path.as_bytes());
            hash.blob(file.text.as_bytes());
        }
        hash.number(self.cores.len() as u128);
        for file in &self.cores {
            hash.blob(file.path.as_bytes());
            hash.blob(file.text.as_bytes());
        }
        hash.number(self.map.sites.len() as u128);
        for (_, held) in self.map.sites.iter() {
            origin(&mut hash, held);
        }
        hash.number(self.map.spans.len() as u128);
        for span in &self.map.spans {
            hash.number(u128::from(span.file));
            hash.number(u128::from(span.start));
            hash.number(u128::from(span.end));
            hash.number(u128::from(span.site.number()));
            hash.feed(&[span.role as u8, u8::from(span.stop)]);
            hash.number(u128::from(span.occurrence));
        }
        hash.finish()
    }
}
