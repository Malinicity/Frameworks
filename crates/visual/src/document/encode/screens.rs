//! The records of a widget. A property of a control is written only when it is
//! not the one it starts with. Those of a state machine are in `animation`.

use super::Writer;
use crate::semantic::{Edges, Extent, SizeFlags, ValueRange, Widget, WidgetNode, WidgetSide};

impl Writer {
    pub(super) fn widget(&mut self, held: &Widget) {
        self.line();
        for node in &held.nodes {
            self.control(node);
        }
        self.word("ids ").number(held.issued).line();
        self.word("end widget").line();
    }

    fn control(&mut self, node: &WidgetNode) {
        self.word("node ").number(node.id.0);
        match node.parent {
            None => self.word(" root "),
            Some(parent) => self.word(" under=").number(parent.0).word(" "),
        };
        self.word(node.class.engine_class()).word(" ");
        self.text(&node.name).line();
        self.edges("anchors", node.anchors);
        self.edges("offsets", node.offsets);
        self.flags("horizontal", node.horizontal);
        self.flags("vertical", node.vertical);
        if node.minimum != Extent::default() {
            self.word("minimum ").number(node.minimum.width.get());
            self.word(" ").number(node.minimum.height.get()).line();
        }
        if !node.text.is_empty() {
            self.word("text ").text(&node.text).line();
        }
        if !node.visible {
            self.word("hidden").line();
        }
        if node.toggle {
            self.word("toggle").line();
        }
        if let Some(texture) = &node.texture {
            self.word("texture ").text(&texture.uid).word(" ");
            self.text(&texture.path).line();
        }
        if node.values != ValueRange::default() {
            let values = node.values;
            self.word("range ").number(values.minimum.get());
            self.word(" ").number(values.maximum.get());
            self.word(" ").number(values.value.get()).line();
        }
        if let Some(theme) = &node.theme {
            self.word("theme ").text(&theme.uid).word(" ");
            self.text(&theme.path).line();
        }
        if !node.variation.is_empty() {
            self.word("variation ").text(&node.variation).line();
        }
        if node.clip {
            self.word("clip").line();
        }
        if !node.tooltip.is_empty() {
            self.word("tooltip ").text(&node.tooltip).line();
        }
        if let Some(mouse) = node.mouse {
            self.word("mouse ").word(mouse.word()).line();
        }
        if let Some(mode) = node.focus_mode {
            self.word("focus_mode ").word(mode.word()).line();
        }
        if let Some(widget) = node.widget {
            self.word("instance ").number(widget.number()).line();
        }
        for side in WidgetSide::ALL {
            if let Some(to) = node.focus.get(side) {
                self.word("focus ").word(side.word());
                self.word(" ").number(to.0).line();
            }
        }
        for (signal, function) in &node.handlers {
            self.word("on ").word(signal.word());
            self.word(" ").number(function.number()).line();
        }
    }

    fn edges(&mut self, word: &str, held: Edges) {
        if held == Edges::default() {
            return;
        }
        self.word(word);
        for side in [held.left, held.top, held.right, held.bottom] {
            self.word(" ").number(side.get());
        }
        self.line();
    }

    fn flags(&mut self, word: &str, held: SizeFlags) {
        if held == SizeFlags::default() {
            return;
        }
        self.word(word).word(" ").word(held.sizing.word());
        if held.expand {
            self.word(" expand");
        }
        self.line();
    }
}

mod animation;
