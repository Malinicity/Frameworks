//! What a change of the tables of one document asks of the others: its new row and
//! column names, said there in one plan. Names that trade places stay apart.

use super::uses::{Names, Renamed};
use super::{Renaming, across};
use crate::authoring::{Authoring, Plan, StructureError, bound_names};
use crate::graph::GraphError;
use crate::semantic::relations::{Calculations, Subject};

impl Renamed {
    /// Whether one of `others` means its own by the old name of this row or cell,
    /// so that none of them follows.
    pub fn meant_elsewhere<'a>(&self, others: impl IntoIterator<Item = &'a Authoring>) -> bool {
        match self {
            Self::Row { table, old, .. } => {
                across::meant_elsewhere(others, Subject::Row(table), old)
            }
            Self::Cell { part, old, .. } => {
                across::meant_elsewhere(others, Subject::Cell(part.borrowed()), old)
            }
            Self::Declaration { .. } => false,
        }
    }
}

impl Authoring {
    /// The rows and columns that committing `plan` gives another name.
    pub fn renamed_rows(&self, plan: &Plan) -> Vec<Renamed> {
        let now = Names::of_tables(self.id, plan.symbols_then());
        Names::of_tables(self.id, &self.symbols).renamed(&now)
    }

    /// One plan that says here every new row and column name of `renames`, at once;
    /// none when nothing here says an old one. Declarations follow one by one.
    pub fn plan_carried(
        &self,
        renames: &[Renamed],
        calculations: &Calculations,
    ) -> Result<Option<Plan>, StructureError> {
        let mut draft = self.draft();
        let mut cells = Vec::new();
        for held in renames {
            match held {
                Renamed::Row { table, old, new } => {
                    let renaming = Renaming {
                        subject: Subject::Row(table),
                        old,
                        new,
                        calculations,
                    };
                    self.say_renamed(&mut draft, &renaming)?;
                }
                Renamed::Cell { part, old, new } => cells.push((part.borrowed(), &**old, &**new)),
                Renamed::Declaration { .. } => {}
            }
        }
        bound_names::rename_all(&mut draft.symbols, &cells)?;
        if self.says_the_same(&draft) {
            return Ok(None);
        }
        match self.consequences(draft) {
            Ok(plan) => Ok(Some(plan)),
            Err(StructureError::Graph(GraphError::NoChange)) => Ok(None),
            Err(error) => Err(error),
        }
    }
}
