//! The two parts of a trade that no other act has: what it hands over.

use super::{Act, Field, Part, RowRef, field, whole};

impl Act {
    /// The fields only a trade shows, after how many it takes.
    pub(super) fn handed_fields(&self) -> Vec<Field> {
        self.handed().map_or_else(Vec::new, |(give, units)| {
            vec![
                field(Part::GiveKey, "Gives item", give),
                field(Part::GiveUnits, "Gives how many", units),
            ]
        })
    }

    /// Change what a trade hands over; any other act refuses.
    pub(super) fn set_handed(&self, part: Part, text: &str) -> Result<Self, &'static str> {
        let Some((give, units)) = self.handed() else {
            return Err("Only a trade hands something over");
        };
        let (give, held) = (give.clone(), self.clone());
        match part {
            Part::GiveKey => Ok(held.handing(RowRef::Number(whole(text)?), units)),
            _ => {
                let units: u32 = whole(text)?;
                if units == 0 {
                    return Err("Hand over at least one");
                }
                Ok(held.handing(give, units))
            }
        }
    }
}
