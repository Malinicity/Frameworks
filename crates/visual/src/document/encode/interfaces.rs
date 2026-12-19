//! What a document has taken of other documents and of the engine.

use super::Writer;
use crate::semantic::{
    Access, Holding, Import, Native, NativeMember, NativeSort, Origin, Passing, Purity, Receiver,
    Route, Shape, TakenPort,
};

const fn record(shape: &Shape) -> &'static str {
    match shape {
        Shape::Variable { .. } => "variable",
        Shape::Function { .. } => "function",
        Shape::Signal { .. } => "signal",
        Shape::Constant(_) => "constant",
    }
}

impl Writer {
    pub(super) fn origin(&mut self, origin: Origin) -> &mut Self {
        self.word(" document=").identity(origin.document.number());
        self.word(" symbol=").number(origin.symbol.number())
    }

    /// Ends the record of `import`, with what was taken of its class.
    pub(super) fn interface(&mut self, import: &Import) {
        if import.takes_nothing() {
            self.line();
            return;
        }
        self.word(" taken").line();
        for origin in &import.lineage {
            self.word("ancestor").origin(*origin).line();
        }
        for origin in &import.implements {
            self.word("implements").origin(*origin).line();
        }
        for name in &import.roots {
            self.word("engine ").text(name).line();
        }
        for name in &import.withheld {
            self.word("withheld ").text(name).line();
        }
        for member in &import.members {
            let word = record(&member.shape);
            self.word(word).word(" ").number(member.id.number());
            self.origin(member.origin);
            if let Shape::Variable { access, .. } = member.shape {
                self.access(access);
            }
            self.visibility(member.visibility);
            if let Shape::Function { purity, .. } = member.shape {
                self.purity(purity).receiver(member.receiver);
                if member.remote {
                    self.word(" remote");
                }
            }
            self.word(" ").text(&member.name);
            self.shape(word, &member.shape);
        }
        self.word("end import").line();
    }

    /// What follows the name of a member: its value, or its ports and the end
    /// of its record.
    fn shape(&mut self, word: &str, shape: &Shape) {
        match shape {
            Shape::Variable { default, .. } | Shape::Constant(default) => {
                self.typed(default).line();
                return;
            }
            Shape::Function {
                inputs, outputs, ..
            } => {
                self.line();
                self.taken_ports("input ", inputs);
                self.taken_ports("output ", outputs);
            }
            Shape::Signal { parameters } => {
                self.line();
                self.taken_ports("input ", parameters);
            }
        }
        self.word("end ").word(word).line();
    }

    fn taken_ports(&mut self, word: &str, ports: &[TakenPort]) {
        for taken in ports {
            self.word(word).number(taken.origin.number());
            self.word(" ").number(taken.port.id.number());
            self.word(" ").text(&taken.port.name);
            self.typed(&taken.port.default).passing(taken.passing);
            if taken.optional {
                self.word(" optional");
            }
            self.line();
        }
    }

    fn passing(&mut self, passing: Passing) -> &mut Self {
        match passing {
            Passing::Natural => self,
            other => self.word(" ").word(other.word()),
        }
    }

    pub(super) fn access(&mut self, access: Access) -> &mut Self {
        self.word(match access {
            Access::ReadWrite => " mutable",
            Access::ReadOnly => " readonly",
        })
    }

    pub(super) fn purity(&mut self, purity: Purity) -> &mut Self {
        match purity {
            Purity::Impure => self,
            Purity::Pure => self.word(" pure"),
            Purity::Waits => self.word(" waits"),
        }
    }

    pub(super) fn receiver(&mut self, receiver: Receiver) -> &mut Self {
        match receiver {
            Receiver::Instance => self,
            Receiver::Static => self.word(" static"),
        }
    }

    pub(super) fn native(&mut self, native: &Native) {
        self.word("native ").number(native.id.number());
        self.word(match native.sort {
            NativeSort::Class => " class",
            NativeSort::Singleton => " singleton",
            NativeSort::Builtin => " builtin",
            NativeSort::Utility => " utility",
            NativeSort::Script { .. } => " script",
        });
        if native.holding == Holding::Counted {
            self.word(" counted");
        }
        self.word(" ").text(&native.name);
        if let NativeSort::Script { uid, path, engine } = &native.sort {
            self.word(" ").text(uid).word(" ").text(path);
            self.word(" ").text(engine);
        }
        self.line();
        for name in &native.lineage {
            self.word("ancestor ").text(name).line();
        }
        for held in &native.required {
            self.word("requires ");
            if held.constant {
                self.word("readonly ");
            }
            self.text(&held.name).line();
        }
        for member in &native.members {
            self.native_member(member);
        }
        self.word("end native").line();
    }

    fn native_member(&mut self, member: &NativeMember) {
        let word = record(&member.shape);
        self.word(word).word(" ").number(member.id.number());
        self.word(" revision=").number(member.revision);
        if let Shape::Variable { access, .. } = member.shape {
            self.access(access);
        }
        if let Shape::Function { purity, .. } = member.shape {
            self.purity(purity);
        }
        match &member.route {
            Route::Name => {}
            Route::Stated => {
                self.word(" stated");
            }
            Route::Method {
                receiver,
                overridable,
                dynamic,
            } => {
                let said = [
                    (*receiver == Receiver::Static, " static"),
                    (*overridable, " virtual"),
                    (*dynamic, " dynamic"),
                ];
                for (_, word) in said.iter().filter(|(holds, _)| *holds) {
                    self.word(word);
                }
            }
            Route::Property { index, passing, .. } => {
                self.passing(*passing);
                if let Some(index) = index {
                    self.word(" index=").number(index.value);
                    self.passing(index.passing);
                }
            }
        }
        self.word(" ").text(&member.name);
        if let Route::Property { getter, setter, .. } = &member.route {
            self.word(" ").text(getter).word(" ").text(setter);
        }
        self.shape(word, &member.shape);
    }
}
