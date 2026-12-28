//! Taking what another document of the project declares, and taking it again
//! after it changed there.

use super::super::contract::{Code, Refusal};
use super::super::params::{Params, wrong};
use super::super::project::read_document;
use super::super::query::{opened, restore};
use super::batch::{Batch, Made, missing, refused};
use visual::authoring::{Authoring, Refactor};
use visual::graph::SymbolId;

fn refusal(message: &str) -> Refusal {
    Refusal::new(Code::EditRefused, message)
}

/// What the editor offers of `source`: a class, a type, a macro or a table of its own
/// by identity, or without one the functions that belong to no class.
fn offered(source: &Authoring, symbol: Option<SymbolId>) -> Result<Refactor, Refusal> {
    let symbols = source.symbols();
    let document = source.id();
    let Some(symbol) = symbol else {
        if symbols.functions.iter().all(|held| held.owner.is_some()) {
            return Err(refusal(
                "That document has no functions outside its classes",
            ));
        }
        let name = symbols.settings.library().into();
        return Ok(Refactor::ImportLibrary { document, name });
    };
    if let Some(class) = symbols.class(symbol) {
        let name = String::from(&*class.name);
        return Ok(Refactor::Import {
            document,
            symbol,
            name,
        });
    }
    let structure = symbols.structure(symbol);
    let enumeration = symbols.enumeration(symbol);
    let expansion = symbols.expansion(symbol);
    let own = structure.is_some_and(|held| held.source.is_here())
        || enumeration.is_some_and(|held| held.source.is_here())
        || expansion.is_some_and(|held| held.source.is_here() && held.parent.is_none())
        || symbols
            .content(symbol)
            .and_then(|held| held.table())
            .is_some_and(|held| held.source.is_here());
    if !own {
        return Err(refusal("That is not something a document offers"));
    }
    let loans = source.lend(&[symbol]).map_err(refused)?;
    Ok(Refactor::Borrow(Box::new(loans)))
}

impl Batch<'_> {
    pub(super) fn import(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let path = params.text("path")?;
        // Its identity is one of the other document, never of an `@name`.
        let symbol = params.take("symbol").map(|held| {
            let number = held.whole().and_then(|held| u32::try_from(held).ok());
            number.ok_or_else(|| wrong("symbol", "a number of the other document"))
        });
        let symbol = symbol.transpose()?.map(SymbolId::new);
        params.end()?;
        let (stamp, data) = read_document(self.workspace, &path)?;
        if stamp.id == self.home.id {
            return Err(refusal("A document does not import from itself"));
        }
        let source = restore(&stamp.path, &data)?;
        let outcome = self.refactor(&offered(&source, symbol)?)?;
        Ok(Made {
            symbol: outcome.symbol,
            ..Made::default()
        })
    }

    pub(super) fn update_import(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let types = params.flag("types")? == Some(true);
        params.end()?;
        let (others, _) = opened(self.workspace, self.home, &self.held)?;
        let open = |wanted| others.iter().find(|other| other.id() == wanted);
        let unread = || refusal("The documents it comes from cannot be read");
        let refactor = if let Some(import) = self.held.symbols().import(id) {
            let interface = if types {
                self.held.interface_with_types(id, open)
            } else {
                self.held.interface_of(id, open)
            };
            let interface = interface.ok_or_else(unread)?;
            if !types && interface.matches(import) {
                return Ok(Made::default());
            }
            Refactor::UpdateImport { id, interface }
        } else {
            let origin = self.held.symbols().origin(id);
            let origin = origin.ok_or_else(|| missing("import"))?;
            let source = open(origin.document).ok_or_else(unread)?;
            let loans = source.lend(&[origin.symbol]).map_err(refused)?;
            Refactor::Borrow(Box::new(loans))
        };
        self.settle(&refactor)?;
        Ok(Made::default())
    }
}
