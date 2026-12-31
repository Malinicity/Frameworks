//! The records of the structures and enumerations.

use super::Writer;
use crate::semantic::Symbols;

impl Writer {
    pub(super) fn types(&mut self, symbols: &Symbols) {
        for structure in &symbols.structures {
            self.word("struct ").number(structure.id.number());
            self.word(" ").text(&structure.name);
            if structure.version > 1 {
                self.word(" version=").number(structure.version);
            }
            self.source(&structure.source).line();
            for (place, field) in structure.fields.iter().enumerate() {
                self.word("field ").port(field);
                self.part(&structure.source, place).line();
            }
            for link in &structure.row_links {
                self.word("rows ").number(link.field.number());
                self.word(" ").number(link.of.number()).line();
            }
            self.word("end struct").line();
        }
        for enumeration in &symbols.enumerations {
            self.word("enum ").number(enumeration.id.number());
            self.word(" ").text(&enumeration.name);
            self.word(" next=").number(enumeration.next);
            self.source(&enumeration.source).line();
            for (place, case) in enumeration.cases.iter().enumerate() {
                self.word("case ").number(case.id.number());
                self.word(" ").number(case.discriminant);
                self.word(" ").text(&case.name);
                self.part(&enumeration.source, place).line();
            }
            self.word("end enum").line();
        }
    }
}
