//! How a member is shown by Godot.

use super::Writer;
use crate::semantic::{Hint, Variable};

impl Writer {
    pub(super) fn export(&mut self, variable: &Variable) {
        let Some(export) = variable.export.as_deref() else {
            return;
        };
        self.word("export ").number(variable.id.number()).word(" ");
        self.text(&export.name).word(" ").hint(&export.hint);
        for (word, held) in [(" group ", &export.group), (" subgroup ", &export.subgroup)] {
            if let Some(text) = held {
                self.word(word).text(text);
            }
        }
        if !export.help.is_empty() {
            self.word(" help ").text(&export.help);
        }
        for (word, held) in [
            (" get=", export.accessors.get),
            (" set=", export.accessors.set),
        ] {
            if let Some(id) = held {
                self.word(word).number(id.number());
            }
        }
        self.line();
    }

    fn hint(&mut self, hint: &Hint) -> &mut Self {
        match hint {
            Hint::None => self.word("plain"),
            Hint::Range(range) => {
                self.word("range");
                for number in [range.min, range.max, range.step] {
                    self.word(" ").number(number.get());
                }
                self.word(" ").text(&range.suffix);
                for (open, word) in [(range.below, " below"), (range.above, " above")] {
                    if open {
                        self.word(word);
                    }
                }
                self
            }
            Hint::Multiline => self.word("multiline"),
            Hint::File(filter) => self.word("file ").text(filter),
            Hint::Folder => self.word("folder"),
            Hint::Layers(layers) => self.word(layers.word()),
            Hint::Flags(names) => {
                self.word("flags");
                for name in names {
                    self.word(" ").text(name);
                }
                self
            }
            Hint::Easing => self.word("easing"),
        }
    }
}
