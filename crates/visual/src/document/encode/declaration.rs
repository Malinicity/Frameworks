//! What a document writes for some of its declarations, on its own.

use super::Writer;
use crate::semantic::Symbols;

/// The records of the declarations in `alone`, which holds only what is asked
/// about. They state a definition completely, in the words of the format.
pub fn declaration_records(alone: &Symbols) -> String {
    let mut out = Writer(String::new());
    out.symbols(alone);
    out.0
}
