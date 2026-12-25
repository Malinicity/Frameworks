//! The picture of a widget through the messages of its panel.

use super::{Msg, Shown, Side, node_at};
use crate::storage::tests::Scratch;
use crate::studio::build::Next;
use crate::studio::contents::{Msg as Content, WidgetMsg, WidgetTyped};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::trust::SAFE_MODE;
use crate::studio::{Message, Studio};
use builder::{Paint, PreviewControl, Screen, ViewRect, ViewSize};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::graph::GraphError;
use visual::semantic::{PartId, Widget, WidgetClass, WidgetEdit, WidgetGesture};

type Outcome = Result<(), &'static str>;

fn say(studio: &mut Studio, message: Msg) {
    drop(studio.update(Message::Designer(message)));
}

fn widget(studio: &mut Studio, message: WidgetMsg) {
    drop(studio.update(Message::Content(Content::Widget(message))));
}

fn made() -> Result<Studio, &'static str> {
    let mut studio = Studio::new().map_err(GraphError::message)?;
    studio.workspace.create().map_err(GraphError::message)?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Widget))));
    widget(&mut studio, WidgetMsg::Add(WidgetClass::Button));
    let part = WidgetTyped::Text;
    widget(&mut studio, WidgetMsg::Type(part, String::from("Play")));
    widget(&mut studio, WidgetMsg::Commit(part));
    Ok(studio)
}

fn control(path: &str, text: &str) -> PreviewControl {
    PreviewControl {
        path: String::from(path),
        class: String::from("Button"),
        rect: ViewRect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        },
        visible: true,
        text: String::from(text),
        paint: Paint::default(),
    }
}

/// An answer of one root control saying `text`.
fn laid(text: &str) -> Shown {
    Shown {
        screen: Screen::plain(ViewSize {
            width: 800,
            height: 600,
        }),
        controls: vec![control(".", text)],
        fonts: Vec::new(),
        pixels: None,
        withheld: Vec::new(),
    }
}

#[test]
fn a_path_of_the_preview_is_the_control_of_the_tree_with_those_names() -> Outcome {
    let mut held = Widget::default();
    let mut add = |parent, class| {
        let edit = WidgetEdit::Add {
            parent,
            at: None,
            class,
        };
        held.apply(&edit).ok().flatten().ok_or("not added")
    };
    let rows = add(PartId(1), WidgetClass::VBox)?;
    let title = add(rows, WidgetClass::Label)?;
    let path = |id| held.node(id).map(|node| String::from(&*node.name));
    let (first, second) = path(rows).zip(path(title)).ok_or("no names")?;
    assert_eq!(node_at(&held, "."), Some(PartId(1)));
    assert_eq!(node_at(&held, &first), Some(rows));
    let below = [first.as_str(), "/", &second].concat();
    assert_eq!(node_at(&held, &below), Some(title));
    assert_eq!(node_at(&held, &second), None);
    assert_eq!(node_at(&held, "Gone"), None);
    Ok(())
}

#[test]
fn a_size_is_chosen_or_typed_and_without_a_build_nothing_is_run() -> Outcome {
    let mut studio = made()?;
    let size = ViewSize {
        width: 800,
        height: 600,
    };
    say(&mut studio, Msg::Sizes);
    assert!(studio.designer.sizes_open);
    say(&mut studio, Msg::Size(size));
    assert_eq!(studio.designer.view, size);
    assert!(!studio.designer.sizes_open && !studio.designer.running());

    say(&mut studio, Msg::Type(Side::Width, String::from("390")));
    say(&mut studio, Msg::Type(Side::Height, String::from("844")));
    say(&mut studio, Msg::Apply);
    let typed = ViewSize {
        width: 390,
        height: 844,
    };
    assert_eq!(studio.designer.view, typed);

    // What is no side of a view stays typed, and the size stays.
    say(&mut studio, Msg::Type(Side::Width, String::from("0")));
    say(&mut studio, Msg::Apply);
    assert_eq!(studio.designer.view, typed);
    assert_eq!(studio.designer.shown(Side::Width), "0");

    let why = studio.layout_ground().err();
    assert_eq!(why, Some(super::UNBUILT));
    say(&mut studio, Msg::Show);
    assert!(!studio.designer.running());
    Ok(())
}

#[test]
fn a_project_that_is_not_trusted_is_not_previewed() -> Outcome {
    let scratch = Scratch::named("designer-stranger").map_err(|_| "no folder")?;
    std::fs::write(scratch.file("project.godot"), "config_version=5\n").map_err(|_| "no game")?;
    let mut studio = made()?;
    studio.choose_project(Some(scratch.path().to_path_buf()));
    assert_eq!(studio.layout_ground().err(), Some(SAFE_MODE));
    say(&mut studio, Msg::Show);
    assert!(!studio.designer.running());
    assert_eq!(studio.status, SAFE_MODE);
    Ok(())
}

/// Build what is in front as the Build button does, up to the library.
fn build(studio: &mut Studio) -> Outcome {
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    let finished = work.run();
    let Next::Commit(committal) = studio.conclude(token, finished) else {
        return Err("not built");
    };
    // The preview installs the generation itself; which one is active is nothing to it.
    drop(committal);
    drop(studio.committed(token, Ok(())));
    Ok(())
}

#[test]
fn the_engine_lays_out_the_built_widget_and_an_edit_makes_the_picture_old() -> Outcome {
    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-layout");
    let state = std::path::absolute(state).map_err(|_| "no state folder")?;
    let mut studio = made()?;
    studio.build.store = Some(state.join("build"));
    build(&mut studio)?;
    let (_, class) = studio.layout_ground()?;
    assert_eq!(class, "Widget");

    say(
        &mut studio,
        Msg::Size(ViewSize {
            width: 800,
            height: 600,
        }),
    );
    // The message started a run of its own; this one stands for its worker.
    let job = studio.admit_layout().ok_or("nothing to run")?;
    let (token, folder) = (job.token, job.folder().to_path_buf());
    let answer = job.run();
    assert!(!folder.exists(), "the preview left its folder");
    say(&mut studio, Msg::Laid(token, answer));
    let picture = studio.designer.picture().ok_or("no picture")?;
    assert_eq!(picture.laid.as_ref().err(), None);
    let shown = picture.laid.as_ref().map_err(|_| "the engine refused")?;
    let controls = &shown.controls;
    assert!(shown.withheld.is_empty(), "{:?}", shown.withheld);
    let paths: Vec<&str> = controls.iter().map(|held| held.path.as_str()).collect();
    assert_eq!(paths, [".", "Button"], "{controls:?}");
    let button = controls.get(1).ok_or("no button")?;
    assert_eq!(button.text, "Play");
    assert!(button.rect.width > 0.0 && button.rect.height > 0.0);
    assert!(!studio.picture_stale());

    widget(&mut studio, WidgetMsg::Add(WidgetClass::Label));
    assert!(studio.picture_stale());
    Ok(())
}

const FACE: &str = concat!(
    "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"48\" height=\"32\">",
    "<rect width=\"48\" height=\"32\" fill=\"red\"/></svg>"
);

/// A `TextureRect` under the root called `name`, showing the file at `path`.
fn textured(studio: &mut Studio, name: &str, path: &str) {
    widget(studio, WidgetMsg::Open(PartId(1)));
    widget(studio, WidgetMsg::Add(WidgetClass::TextureRect));
    for (part, typed) in [(WidgetTyped::Texture, path), (WidgetTyped::Name, name)] {
        widget(studio, WidgetMsg::Type(part, String::from(typed)));
        widget(studio, WidgetMsg::Commit(part));
    }
}

#[test]
fn a_texture_of_the_project_gives_its_control_the_size_it_has_in_the_game() -> Outcome {
    let project = Scratch::named("designer-texture").map_err(|_| "no folder")?;
    std::fs::write(project.file("project.godot"), "config_version=5\n").map_err(|_| "no game")?;
    std::fs::write(project.file("face.svg"), FACE).map_err(|_| "no picture")?;
    let engine = crate::studio::run::project::engine(None)?;
    builder::import(&engine, project.path(), &AtomicBool::new(false))
        .map_err(|_| "not imported")?;

    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-texture");
    let state = std::path::absolute(state).map_err(|_| "no state folder")?;
    let mut studio = made()?;
    studio.build.store = Some(state.join("build"));
    let kept = Scratch::named("designer-texture-state").map_err(|_| "no folder")?;
    studio.preferences = Some(kept.file("preferences.txt"));
    // Typed with the project at hand, a texture is named by its identity too.
    let root = std::fs::canonicalize(project.path()).map_err(|_| "no root")?;
    studio.choose_project(Some(root.clone()));
    textured(&mut studio, "Face", "res://face.svg");
    textured(&mut studio, "Ghost", "res://gone.png");
    // Moved after it was chosen: the game finds it by that identity.
    std::fs::create_dir(project.file("art")).map_err(|_| "no subfolder")?;
    for name in ["face.svg", "face.svg.import"] {
        let to = project.file("art").join(name);
        std::fs::rename(project.file(name), to).map_err(|_| "not moved")?;
    }
    builder::import(&engine, project.path(), &AtomicBool::new(false))
        .map_err(|_| "not imported again")?;
    studio.choose_project(None);
    build(&mut studio)?;
    studio.choose_project(Some(root.clone()));
    studio.remember_trust(&root).map_err(|_| "not trusted")?;

    let job = studio.admit_layout().ok_or("nothing to run")?;
    let (token, folder) = (job.token, job.folder().to_path_buf());
    let answer = job.run();
    assert!(!folder.exists(), "the preview left its folder");
    say(&mut studio, Msg::Laid(token, answer));
    let picture = studio.designer.picture().ok_or("no picture")?;
    assert_eq!(picture.laid.as_ref().err(), None);
    let shown = picture.laid.as_ref().map_err(|_| "the engine refused")?;
    let face = shown.controls.iter().find(|held| held.path == "Face");
    let size = face.map(|held| (held.rect.width, held.rect.height));
    assert_eq!(size, Some((48.0, 32.0)), "{shown:?}");
    let missing = "Not in the preview: res://gone.png · the project has no such file";
    assert_eq!(shown.withheld, [missing]);
    Ok(())
}

fn held(studio: &Studio) -> Result<Widget, &'static str> {
    let content = studio.content().and_then(|held| held.widget());
    content.cloned().ok_or("no widget")
}

/// A run of `source` answered now, as `admit_layout` and its worker take one.
fn run_of(studio: &mut Studio, source: &crate::studio::build::Source) -> Outcome {
    let of = studio.widget_shown().ok_or("no widget is shown")?;
    let now = held(studio)?;
    let unchanged = studio.workspace.unchanged(source);
    let (token, _) = studio.designer.begin(of, source.clone());
    studio.designer.keep(now, unchanged);
    say(studio, Msg::Laid(token, Ok(laid(""))));
    Ok(())
}

fn built(studio: &Studio) -> Result<Option<&Widget>, &'static str> {
    Ok(studio
        .designer
        .picture()
        .ok_or("no picture")?
        .built
        .as_ref())
}

#[test]
fn a_first_picture_after_unbuilt_edits_moves_nothing() -> Outcome {
    let mut studio = made()?;
    let source = studio.workspace.source(None).ok_or("no source")?;
    widget(&mut studio, WidgetMsg::Add(WidgetClass::Label));
    run_of(&mut studio, &source)?;
    assert_eq!(built(&studio)?, None);
    let before = held(&studio)?;
    let nudge = WidgetGesture::Nudge {
        node: PartId(2),
        by: [4.0, 0.0],
    };
    widget(&mut studio, WidgetMsg::Arrange(nudge));
    assert_eq!(held(&studio)?, before);
    assert!(
        studio.status.contains("older than the widget"),
        "{}",
        studio.status
    );
    Ok(())
}

#[test]
fn what_a_build_pictured_is_remembered_past_the_picture_of_another_size() -> Outcome {
    let mut studio = made()?;
    let source = studio.workspace.source(None).ok_or("no source")?;
    let then = held(&studio)?;
    run_of(&mut studio, &source)?;
    widget(&mut studio, WidgetMsg::Add(WidgetClass::Label));
    run_of(&mut studio, &source)?;
    assert_eq!(built(&studio)?, Some(&then));
    // Another build tells nothing of what the one before pictured.
    let next = studio.workspace.source(None).ok_or("no source")?;
    widget(&mut studio, WidgetMsg::Add(WidgetClass::Label));
    run_of(&mut studio, &next)?;
    assert_eq!(built(&studio)?, None);
    Ok(())
}

#[test]
fn an_answer_that_was_canceled_or_replaced_is_not_taken() -> Outcome {
    let mut studio = made()?;
    let of = studio.widget_shown().ok_or("no widget is shown")?;
    let source = studio.workspace.source(None).ok_or("no source")?;
    let first = studio.designer.begin(of, source.clone());
    say(&mut studio, Msg::Cancel);
    assert!(first.1.load(std::sync::atomic::Ordering::Acquire));
    say(&mut studio, Msg::Laid(first.0, Ok(laid("old"))));
    assert!(studio.designer.picture().is_none());

    let second = studio.designer.begin(of, source.clone());
    let third = studio.designer.begin(of, source);
    assert!(second.1.load(std::sync::atomic::Ordering::Acquire));
    say(&mut studio, Msg::Laid(second.0, Ok(laid(""))));
    assert!(studio.designer.running() && studio.designer.picture().is_none());
    say(&mut studio, Msg::Laid(third.0, Err(String::from("no"))));
    assert!(!studio.designer.running());
    let picture = studio.designer.picture().ok_or("no picture")?;
    assert_eq!(picture.laid.as_ref().err().map(String::as_str), Some("no"));
    Ok(())
}
