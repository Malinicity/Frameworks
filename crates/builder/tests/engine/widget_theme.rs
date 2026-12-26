//! The preview of a widget against the running game: the project theme, a theme given to one
//! control, and the stretch settings of the project at a window of another shape.

use super::{add, edges, named, ran, set, widget};
use crate::desk::Desk;
use crate::support::{Made, Outcome};
use crate::{TURN, launch, repository, store_of};
use builder::{Layout, PreviewControl, Profile, Rgba, ViewSize, install};
use compiler::{Generated, Input, SourceFile, compile};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::semantic::{FocusMode, MouseFilter, ThemeFile, WidgetClass, WidgetProperty};

const WINDOW: ViewSize = ViewSize {
    width: 1280,
    height: 1000,
};
const RED: Rgba = [1.0, 0.0, 0.0, 1.0];
const GREEN: Rgba = [0.0, 1.0, 0.0, 1.0];
const BLUE: Rgba = [0.0, 0.0, 1.0, 1.0];
const YELLOW: Rgba = [1.0, 1.0, 0.0, 1.0];

/// Saves the two themes when asked to, and otherwise says what the game shows of `Themed`.
const INSPECTOR: &str = r#"//! Saves the themes of the test, or says what the game shows of the themed widget.
use godot::classes::{
    Button, ClassDb, Control, FontFile, INode, Label, Os, ResourceSaver, ResourceUid,
    StyleBoxFlat, Theme,
};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ThemeInspector {
    base: Base<Node>,
    frame: i64,
    shown: Option<Gd<Control>>,
}

fn flat(color: Color) -> Gd<StyleBoxFlat> {
    let mut style = StyleBoxFlat::new_gd();
    style.set_bg_color(color);
    style.set_border_width_all(2);
    style.set_corner_radius_all(4);
    style.set_content_margin_all(6.0);
    style
}

fn save(theme: &Gd<Theme>, path: &str) {
    ResourceSaver::singleton().save_ex(theme).path(path).done();
}

/// One line of output, its parts apart by a space.
fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

fn walk(holder: &Gd<Control>, node: &Gd<Node>) {
    if let Ok(control) = node.clone().try_cast::<Control>() {
        let held = control.get_global_rect();
        let side = |value: f32| value.round().to_string();
        let path = holder.get_path_to(&control).to_string();
        say(&[
            "RECT",
            &path,
            &side(held.position.x),
            &side(held.position.y),
            &side(held.size.x),
            &side(held.size.y),
        ]);
        say(&[
            "INPUT",
            &path,
            &control.is_clipping_contents().to_string(),
            &control.get_tooltip_text().to_string(),
            &control.get_mouse_filter().ord().to_string(),
            &control.get_focus_mode().ord().to_string(),
        ]);
        if let Ok(button) = control.clone().try_cast::<Button>() {
            let color = button.get_theme_color("font_color");
            say(&["TEXT", &path, &color.r.to_string(), &color.g.to_string()]);
        }
        if let Ok(label) = control.try_cast::<Label>() {
            say(&["SIZE", &path, &label.get_theme_font_size("font_size").to_string()]);
        }
    }
    for child in node.get_children().iter_shared() {
        walk(holder, &child);
    }
}

#[godot_api]
impl INode for ThemeInspector {
    fn ready(&mut self) {
        let asked = Os::singleton().get_cmdline_user_args();
        if asked.is_empty() {
            return;
        }
        if asked.get(0).is_some_and(|word| word == "identity") {
            // A file saved by a game has no identity until it is given one.
            let mut ids = ResourceUid::singleton();
            let id = ids.create_id();
            let given = ResourceSaver::singleton().set_uid("res://project_theme.res", id);
            if given == godot::global::Error::OK {
                say(&["UID", &ids.id_to_text(id).to_string()]);
            }
            self.base().get_tree().quit();
            return;
        }
        // A font in a file of its own, which the binary theme names.
        let mut face = FontFile::new_gd();
        face.load_dynamic_font("res://face.ttf");
        ResourceSaver::singleton()
            .save_ex(&face)
            .path("res://face_font.res")
            .done();
        face.take_over_path("res://face_font.res");
        let mut project = Theme::new_gd();
        project.set_font("font", "Label", &face);
        project.set_stylebox("normal", "Button", &flat(Color::from_rgb(1.0, 0.0, 0.0)));
        project.set_color("font_color", "Label", Color::from_rgb(0.0, 1.0, 0.0));
        project.set_font_size("font_size", "Label", 24);
        project.set_constant("outline_size", "Label", 4);
        project.set_color("font_outline_color", "Label", Color::from_rgb(0.0, 0.0, 1.0));
        project.set_color("font_shadow_color", "Label", Color::from_rgb(1.0, 0.0, 0.0));
        project.set_constant("shadow_offset_x", "Label", 2);
        project.set_constant("shadow_offset_y", "Label", 3);
        save(&project, "res://project_theme.res");
        let mut own = Theme::new_gd();
        let mut boxed = flat(Color::from_rgb(0.0, 0.0, 1.0));
        boxed.set_shadow_size(6);
        boxed.set_shadow_offset(Vector2::new(3.0, 4.0));
        boxed.set_shadow_color(Color::from_rgb(1.0, 1.0, 0.0));
        own.set_stylebox("panel", "Panel", &boxed);
        own.set_color("font_color", "Button", Color::from_rgb(1.0, 1.0, 0.0));
        save(&own, "res://node_theme.res");
        self.base().get_tree().quit();
    }

    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 && Os::singleton().get_cmdline_user_args().is_empty() {
            let held = ClassDb::singleton().instantiate("Themed");
            let Ok(shown) = held.try_to::<Gd<Control>>() else {
                say(&["MISSING the class"]);
                return;
            };
            self.base().get_tree().get_root().set_size(Vector2i::new(1280, 1000));
            self.base_mut().add_child(&shown);
            self.shown = Some(shown);
        }
        let Some(shown) = self.shown.clone() else {
            return;
        };
        if self.frame == 6 {
            let root = self.base().get_tree().get_root();
            let canvas = root.get_visible_rect().size;
            say(&["CANVAS", &canvas.x.to_string(), &canvas.y.to_string()]);
            walk(&shown, &shown.clone().upcast());
            self.base().get_tree().quit();
        }
    }
}
"#;

fn themed() -> Made<Generated> {
    let mut desk = Desk::new(0x7e3)?;
    let fixture = &mut desk.fixture;
    let (id, root) = widget(fixture)?;
    fixture.commit(&Refactor::Rename {
        id,
        name: "Themed".into(),
    })?;
    let full = WidgetProperty::Anchors(edges([0.0, 0.0, 1.0, 1.0])?);
    set(fixture, id, root, full)?;
    let mut placed = |parent, class, name: &str, offsets| {
        let node = add(fixture, id, parent, class)?;
        named(fixture, id, node, name)?;
        set(fixture, id, node, WidgetProperty::Offsets(edges(offsets)?))?;
        Made::Ok(node)
    };
    let panel = placed(root, WidgetClass::Panel, "Box", [20.0, 30.0, 320.0, 230.0])?;
    let play = placed(
        panel,
        WidgetClass::Button,
        "Play",
        [10.0, 10.0, 110.0, 50.0],
    )?;
    let title = placed(
        root,
        WidgetClass::Label,
        "Title",
        [400.0, 20.0, 600.0, 60.0],
    )?;
    let bar = placed(
        root,
        WidgetClass::ProgressBar,
        "Bar",
        [400.0, 80.0, 600.0, 110.0],
    )?;
    let corner = placed(
        root,
        WidgetClass::Button,
        "Corner",
        [-120.0, -50.0, -10.0, -10.0],
    )?;
    let theme = ThemeFile {
        uid: "".into(),
        path: "res://node_theme.res".into(),
    };
    for (node, property) in [
        (panel, WidgetProperty::Theme(Some(theme))),
        (play, WidgetProperty::Text("Play".into())),
        (panel, WidgetProperty::Clip(true)),
        (play, WidgetProperty::Tooltip("Begin".into())),
        (play, WidgetProperty::Mouse(Some(MouseFilter::Pass))),
        (play, WidgetProperty::FocusMode(Some(FocusMode::Click))),
        (title, WidgetProperty::Text("Hello".into())),
        (corner, WidgetProperty::Text("Go".into())),
        (
            corner,
            WidgetProperty::Anchors(edges([1.0, 1.0, 1.0, 1.0])?),
        ),
        (
            bar,
            WidgetProperty::Values(visual::semantic::ValueRange {
                value: visual::graph::Float::new(50.0).ok_or("not finite")?,
                ..Default::default()
            }),
        ),
    ] {
        set(&mut desk.fixture, id, node, property)?;
    }
    let input = Input::capture(&desk.fixture.authoring, |_| None)?;
    let mut generated = compile(&input)?;
    generated.files.push(SourceFile {
        path: String::from("src/theme_inspector.rs"),
        text: String::from(INSPECTOR),
    });
    let lib = generated.files.iter_mut();
    let lib = { lib }.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib
        .text
        .replace("mod functions;\n", "mod functions;\nmod theme_inspector;\n");
    Ok(generated)
}

fn settings(mode: &str, aspect: &str) -> String {
    [
        "config_version=5\n\n[application]\nconfig/name=\"themed\"\nrun/main_scene=\"res://main.tscn\"\n",
        "\n[display]\nwindow/size/viewport_width=640\nwindow/size/viewport_height=360\n",
        "window/stretch/mode=\"",
        mode,
        "\"\nwindow/stretch/aspect=\"",
        aspect,
        "\"\n\n[gui]\ntheme/custom=\"res://project_theme.res\"\n",
        "\n[rendering]\nenvironment/defaults/default_clear_color=Color(0.5, 0.25, 0, 1)\n",
    ]
    .concat()
}

/// The game, with its two themes saved.
/// A font most desktops carry, found the way the desktop finds it.
fn serif_file() -> Made<PathBuf> {
    let found = std::process::Command::new("fc-match")
        .args(["--format=%{file}", "DejaVu Serif:book"])
        .output()?;
    Ok(PathBuf::from(String::from_utf8(found.stdout)?))
}

fn game(made: &Generated) -> Made<PathBuf> {
    let project = repository().join("target/game-project-widget-theme");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(made, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    std::fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n",
    )?;
    std::fs::write(
        project.join("main.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Main\" type=\"ThemeInspector\"]\n",
    )?;
    std::fs::copy(serif_file()?, project.join("face.ttf"))?;
    ran(&project, &["--", "make"])?;
    Ok(project)
}

/// What the preview tells of the game at `project`, in a project of its own.
fn previewed(made: &Generated, project: &Path, view: ViewSize) -> Made<Layout> {
    let apart = repository().join("target/preview-of-widget-theme");
    builder::discard(&apart)?;
    builder::sandbox(
        &apart,
        &[
            (
                "project.godot",
                "config_version=5\n\n[application]\nrun/main_scene=\"res://preview.tscn\"\n",
            ),
            (
                "preview.tscn",
                "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n",
            ),
        ],
    )?;
    builder::add_development(&apart, &[])?;
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(made, Profile::Debug, &AtomicBool::new(false))?;
        builder::install_for_run(&built.generation, &apart, None, &made.contract)?;
    }
    let cancel = AtomicBool::new(false);
    let mut files = builder::preview_settings(Some(project), &apart, &cancel)?;
    files.push(builder::PreviewFile {
        uid: String::new(),
        path: String::from("res://node_theme.res"),
    });
    let engine = launch::godot()?;
    let withheld = builder::preview_assets(&engine, Some(project), &apart, &files, &cancel)?;
    assert_eq!(withheld, []);
    // Nothing named it but the binary theme.
    assert!(apart.join("face_font.res").is_file());
    Ok(builder::preview_layout(
        &engine, &apart, "Themed", view, &cancel,
    )?)
}

fn at<'a>(laid: &'a Layout, path: &str) -> Made<&'a PreviewControl> {
    let found = laid.controls.iter().find(|held| held.path == path);
    Ok(found.ok_or_else(|| ["no control at ", path].concat())?)
}

fn fill(laid: &Layout, path: &str) -> Made<Option<Rgba>> {
    Ok(at(laid, path)?
        .paint
        .boxes
        .first()
        .and_then(|held| held.fill))
}

/// The rectangles and theme values of the preview, written as the game writes them.
fn as_said(laid: &Layout) -> Vec<String> {
    let mut said = Vec::new();
    for control in &laid.controls {
        let rect = control.rect;
        let sides = [rect.x, rect.y, rect.width, rect.height];
        let sides = sides.map(|side| side.round().to_string()).join(" ");
        said.push(["RECT ", &control.path, " ", &sides].concat());
        let Some(label) = &control.paint.label else {
            continue;
        };
        if control.class == "Button" {
            let [red, green, ..] = label.color.map(|part| part.to_string());
            said.push(["TEXT ", &control.path, " ", &red, " ", &green].concat());
        }
        if control.class == "Label" {
            said.push(["SIZE ", &control.path, " ", &label.size.to_string()].concat());
        }
    }
    said
}

/// The pixel Godot drew at a point of the canvas, red first.
fn pixel(laid: &Layout, [x, y]: [f64; 2]) -> Made<[u8; 4]> {
    let pixels = laid.pixels.as_ref().ok_or("no picture")?;
    let [width, height] = laid.screen.canvas;
    let at = |point: f64, of: f64, side: u32| (point / of * f64::from(side)) as usize;
    let row = at(y, height, pixels.height) * pixels.width as usize;
    let first = (row + at(x, width, pixels.width)) * 4;
    let held = pixels
        .data
        .get(first..first + 4)
        .ok_or("outside the picture")?;
    Ok(held.try_into()?)
}

fn sides(laid: &Layout) -> Option<(u32, u32)> {
    laid.pixels.as_ref().map(|held| (held.width, held.height))
}

/// The preview at these settings shows what the game run with them says.
fn matches_game(made: &Generated, project: &Path, mode: &str, aspect: &str) -> Made<Layout> {
    std::fs::write(project.join("project.godot"), settings(mode, aspect))?;
    let said = ran(project, &[])?;
    assert!(!said.contains("Frameworks: the project has no"), "{said}");
    let laid = previewed(made, project, WINDOW)?;
    let canvas = laid.screen.canvas.map(|side| side.to_string()).join(" ");
    let canvas = ["CANVAS ", &canvas].concat();
    assert!(said.contains(&canvas), "{canvas} not in:\n{said}");
    for line in as_said(&laid) {
        assert!(
            said.lines().any(|held| held == line),
            "{line} not in:\n{said}"
        );
    }
    Ok(laid)
}

#[test]
fn a_preview_shows_the_themes_and_the_stretch_the_game_shows() -> Outcome {
    let made = themed()?;
    let project = game(&made)?;

    // Twice the base size, and bars above and below.
    let kept = matches_game(&made, &project, "canvas_items", "keep")?;
    assert_eq!(kept.screen.window, WINDOW);
    assert_eq!(kept.screen.canvas, [640.0, 360.0]);
    assert_eq!(kept.screen.scale, [2.0, 2.0]);
    assert_eq!(kept.screen.offset, [0.0, 140.0]);
    assert_eq!(kept.screen.clear, [0.5, 0.25, 0.0, 1.0]);
    let base = ViewSize {
        width: 640,
        height: 360,
    };
    assert_eq!(kept.screen.project_window, base);
    // The control's own theme for the panel, the project's for the button's box, and the
    // text of the button from the theme of what holds it.
    assert_eq!(fill(&kept, "Box")?, Some(BLUE));
    assert_eq!(fill(&kept, "Box/Play")?, Some(RED));
    let play = at(&kept, "Box/Play")?;
    let text = play.paint.label.as_ref().ok_or("no text")?;
    assert_eq!(text.color, YELLOW);
    let drawn = play.paint.boxes.first().ok_or("no box")?;
    assert_eq!(drawn.border, [2.0; 4]);
    assert_eq!(drawn.radius, [4.0; 4]);
    let title = at(&kept, "Title")?.paint.label.as_ref().ok_or("no text")?;
    assert_eq!((title.color, title.size), (GREEN, 24.0));
    // The project theme's font for labels, as its file; a button keeps the engine's own.
    let [face] = kept.fonts.as_slice() else {
        return Err(["fonts: ", &kept.fonts.len().to_string()].concat().into());
    };
    assert_eq!(face.name, "DejaVu Serif");
    assert_eq!(*face.data, *std::fs::read(serif_file()?)?);
    assert_eq!((title.font, text.font), (Some(0), None));
    assert!(at(&kept, "Title")?.paint.missing.is_empty());
    // The outline and the shadow of the theme, of the letters and of a box.
    let title = at(&kept, "Title")?.paint.label.as_ref().ok_or("no text")?;
    let outline = title.outline.ok_or("no outline")?;
    assert_eq!((outline.size, outline.color), (4.0, BLUE));
    let shadow = title.shadow.ok_or("no text shadow")?;
    assert_eq!((shadow.offset, shadow.color), ([2.0, 3.0], RED));
    let panel = at(&kept, "Box")?.paint.boxes.first().ok_or("no panel")?;
    let shadow = panel.shadow.ok_or("no box shadow")?;
    assert_eq!(
        (shadow.size, shadow.offset, shadow.color),
        (6.0, [3.0, 4.0], YELLOW)
    );
    assert!(at(&kept, "Box")?.paint.missing.is_empty());
    // What holds the button cuts it, and the game takes the pointer and focus as told.
    let cut = at(&kept, "Box")?.rect;
    assert_eq!(at(&kept, "Box")?.paint.clip, Some(cut));
    assert_eq!(at(&kept, "Box/Play")?.paint.clip, Some(cut));
    assert_eq!(at(&kept, "Title")?.paint.clip, None);
    let told = ran(&project, &[])?;
    assert!(
        told.lines()
            .any(|held| held == "INPUT Box/Play false Begin 1 1"),
        "{told}"
    );
    // The background of a bar, and half of it filled.
    let bar = &at(&kept, "Bar")?.paint.boxes;
    let widths: Vec<f64> = bar.iter().map(|held| held.rect.width).collect();
    assert_eq!(bar.len(), 2, "{widths:?}");
    assert!(widths.last() < widths.first(), "{widths:?}");
    assert!(at(&kept, "Corner")?.paint.missing.is_empty());

    // Godot's own picture of the canvas, without the bars round it: the clear color where
    // there is nothing, the panel, and the letters of the title with the outline of its theme.
    assert_eq!(sides(&kept), Some((1280, 720)));
    let empty = pixel(&kept, [600.0, 10.0])?;
    assert!(empty[0].abs_diff(128) < 3 && empty[1].abs_diff(64) < 3 && empty[2] < 3);
    assert_eq!(pixel(&kept, [300.0, 200.0])?, [0, 0, 255, 255]);
    for color in [[0, 255, 0, 255], [0, 0, 255, 255]] {
        let mut across = (800..1200).map(|x| f64::from(x) / 2.0);
        let found = across.any(|x| {
            let mut down = (40..120).map(|y| f64::from(y) / 2.0);
            // The edges of the letters are smoothed, so no pixel need have the color whole.
            let near = |held: [u8; 4]| held.iter().zip(color).all(|(a, b)| a.abs_diff(b) < 32);
            down.any(|y| pixel(&kept, [x, y]).is_ok_and(near))
        });
        assert!(found, "no {color:?} in the title");
    }
    // A window larger than the screen is drawn whole; one too large to hand over is laid out
    // without a picture.
    let large = ViewSize {
        width: 3840,
        height: 2400,
    };
    let laid = previewed(&made, &project, large)?;
    assert_eq!(laid.screen.window, large);
    assert_eq!(sides(&laid), Some((3840, 2160)));
    let vast = ViewSize {
        width: 4200,
        height: 4200,
    };
    let laid = previewed(&made, &project, vast)?;
    assert_eq!((laid.screen.window, sides(&laid)), (vast, None));

    // The canvas grows downwards, and what is anchored to the bottom goes with it.
    let grown = matches_game(&made, &project, "canvas_items", "expand")?;
    assert_eq!(grown.screen.canvas, [640.0, 500.0]);
    assert_eq!(grown.screen.offset, [0.0, 0.0]);
    assert_eq!(at(&grown, "Corner")?.rect.y, 450.0);

    // Drawn at the base size and scaled up whole: the same mapping.
    let whole = matches_game(&made, &project, "viewport", "keep")?;
    assert_eq!(whole.screen.canvas, [640.0, 360.0]);
    assert_eq!(whole.screen.scale, [2.0, 2.0]);
    assert_eq!(whole.screen.offset, [0.0, 140.0]);
    assert_eq!(sides(&whole), Some((640, 360)));
    assert_eq!(pixel(&whole, [300.0, 200.0])?, [0, 0, 255, 255]);

    // The project theme named by its identity alone, as the editor of the engine writes it.
    let said = ran(&project, &["--", "identity"])?;
    let uid = said.lines().find_map(|line| line.strip_prefix("UID "));
    let uid = uid.ok_or_else(|| ["no identity in:\n", &said].concat())?;
    let named = settings("viewport", "keep").replace("res://project_theme.res", uid);
    std::fs::write(project.join("project.godot"), &named)?;
    ran(&project, &["--import"])?;
    let laid = previewed(&made, &project, WINDOW)?;
    assert_eq!(fill(&laid, "Box/Play")?, Some(RED));
    assert_eq!(laid.fonts.len(), 1);
    Ok(())
}
