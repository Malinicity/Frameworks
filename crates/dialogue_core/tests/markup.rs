//! The template of a line and the parts of a translated one.

use dialogue_core::markup::{Piece, pieces, template};
use dialogue_core::{Segment, VarId};

#[test]
fn a_template_writes_each_mark_as_the_document_does() {
    let line = [
        Segment::Key("greet"),
        Segment::Plain("Hello "),
        Segment::Variable(VarId::Session(0)),
        Segment::Plain(", visit "),
        Segment::Variable(VarId::Persistent(3)),
        Segment::Pause(0.5),
        Segment::Speed(30.0),
        Segment::Effect(2),
        Segment::Glossary(5),
        Segment::Plain(" {b}."),
    ];
    assert_eq!(
        template(&line),
        "Hello {0}, visit {#3}{pause 0.5}{speed 30}{effect 2}{glossary 5} {b}."
    );
}

#[test]
fn a_translated_line_is_read_back_into_words_and_marks() {
    let found = pieces("{pause 0.50}Hola {{1} {#2}, {b} {effect 70000}{key x} fin {");
    assert_eq!(
        found,
        [
            Piece::Mark(Segment::Pause(0.5)),
            Piece::Text("Hola {"),
            Piece::Mark(Segment::Variable(VarId::Session(1))),
            Piece::Text(" "),
            Piece::Mark(Segment::Variable(VarId::Persistent(2))),
            Piece::Text(", {b} {effect 70000}{key x} fin {"),
        ]
    );
    assert_eq!(pieces("Plain."), [Piece::Text("Plain.")]);
    assert_eq!(pieces(""), []);
}
