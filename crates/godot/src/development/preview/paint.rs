//! What a control of a layout draws, with the values the engine resolved for it: each item of
//! a theme is asked of the control itself, so overrides, the themes above it, the project's and
//! the engine's own are the ones a game would use. What the picture cannot draw is named.

use super::fonts::{Face, Fonts};
use godot::builtin::{Corner, Side};
use godot::classes::base_button::DrawMode;
use godot::classes::progress_bar::FillMode;
use godot::classes::text_server::AutowrapMode;
use godot::classes::{
    Button, ColorRect, Control, Font, Label, Panel, ProgressBar, StyleBox, StyleBoxEmpty,
    StyleBoxFlat, TextureRect,
};
use godot::global::{HorizontalAlignment, VerticalAlignment};
use godot::prelude::*;

const SIDES: [Side; 4] = [Side::LEFT, Side::TOP, Side::RIGHT, Side::BOTTOM];
const CORNERS: [Corner; 4] = [
    Corner::TOP_LEFT,
    Corner::TOP_RIGHT,
    Corner::BOTTOM_RIGHT,
    Corner::BOTTOM_LEFT,
];

/// The tint a control passes to what it holds, and the one it is drawn with itself.
pub(super) fn tints(control: &Gd<Control>, above: Color) -> (Color, Color) {
    let passed = times(above, control.get_modulate());
    (passed, times(passed, control.get_self_modulate()))
}

fn times(a: Color, b: Color) -> Color {
    Color::from_rgba(a.r * b.r, a.g * b.g, a.b * b.b, a.a * b.a)
}

fn list(values: &[f32]) -> Variant {
    let mut held = VarArray::new();
    for value in values {
        held.push(&value.to_variant());
    }
    held.to_variant()
}

fn rect(held: Rect2) -> Variant {
    let (at, size) = (held.position, held.size);
    list(&[at.x, at.y, size.x, size.y])
}

pub(super) fn color(held: Color) -> Variant {
    list(&[held.r, held.g, held.b, held.a])
}

/// A shadow or an outline: how large it is, how far it is moved and its color.
fn cast(size: f32, offset: Vector2, held: Color) -> Variant {
    list(&[size, offset.x, offset.y, held.r, held.g, held.b, held.a])
}

/// What goes round the letters of a text, and what it casts under them; sizes and offsets
/// are those of the control by itself.
#[derive(Clone, Copy, Default)]
struct Edged {
    outline: Option<(i32, Color)>,
    shadow: Option<(i32, Vector2, Color)>,
}

fn outlined(size: i32, held: Color) -> Option<(i32, Color)> {
    (size > 0 && held.a > 0.0).then_some((size, held))
}

struct Painter<'a> {
    control: &'a Gd<Control>,
    /// Where it is in the canvas, and how much larger than it is by itself.
    bounds: Rect2,
    scale: Vector2,
    tint: Color,
    boxes: VarArray,
    label: Option<VarDictionary>,
    missing: Vec<String>,
    /// The files of the fonts of the whole layout.
    fonts: &'a mut Fonts,
}

/// A text before its room is known: what it says and where in that room.
struct Words {
    text: String,
    color: Color,
    size: i32,
    /// The number of the file of its font, when it is not the engine's own.
    font: Option<usize>,
    edged: Edged,
    horizontal: &'static str,
    vertical: &'static str,
    wrap: bool,
}

fn across(held: HorizontalAlignment) -> &'static str {
    match held {
        HorizontalAlignment::CENTER => "center",
        HorizontalAlignment::RIGHT => "end",
        _ => "start",
    }
}

fn down(held: VerticalAlignment) -> &'static str {
    match held {
        VerticalAlignment::CENTER => "center",
        VerticalAlignment::BOTTOM => "end",
        _ => "start",
    }
}

impl Painter<'_> {
    fn lacks(&mut self, what: &str) {
        if !self.missing.iter().any(|held| held == what) {
            self.missing.push(what.to_owned());
        }
    }

    fn filled(&mut self, at: Rect2, fill: Option<Color>, style: Option<&Gd<StyleBoxFlat>>) {
        let mut row = VarDictionary::new();
        let mut border = [0.0_f32; 4];
        let mut radius = [0.0_f32; 4];
        let mut border_color = Color::TRANSPARENT_BLACK;
        if let Some(style) = style {
            border = SIDES.map(|side| style.get_border_width(side) as f32 * self.scale.x);
            radius = CORNERS.map(|corner| style.get_corner_radius(corner) as f32 * self.scale.x);
            border_color = times(style.get_border_color(), self.tint);
            let size = style.get_shadow_size();
            if size > 0 {
                let offset = style.get_shadow_offset() * self.scale;
                let held = times(style.get_shadow_color(), self.tint);
                row.set("shadow", &cast(size as f32 * self.scale.x, offset, held));
            }
        }
        row.set("rect", &rect(at));
        if let Some(fill) = fill {
            row.set("fill", &color(times(fill, self.tint)));
        }
        row.set("border", &list(&border));
        row.set("border_color", &color(border_color));
        row.set("radius", &list(&radius));
        self.boxes.push(&row.to_variant());
    }

    /// The box of the style `item` over `at`, which is in the canvas.
    fn styled(&mut self, item: &str, style: Option<Gd<StyleBox>>, at: Rect2) {
        let Some(style) = style else {
            return;
        };
        if style.clone().try_cast::<StyleBoxEmpty>().is_ok() {
            return;
        }
        let style = match style.try_cast::<StyleBoxFlat>() {
            Ok(style) => style,
            Err(other) => {
                let class = other.get_class().to_string();
                self.lacks(&[item, " style · a ", &class, " is not drawn"].concat());
                return;
            }
        };
        if style.get_skew() != Vector2::ZERO {
            self.lacks(&[item, " style · its skew is not drawn"].concat());
        }
        if style.get_border_blend() {
            self.lacks(&[item, " style · its border is not blended"].concat());
        }
        let [left, top, right, bottom] = SIDES.map(|side| style.get_expand_margin(side));
        let at = Rect2::new(
            at.position - Vector2::new(left, top) * self.scale,
            at.size + Vector2::new(left + right, top + bottom) * self.scale,
        );
        let fill = style.is_draw_center_enabled().then(|| style.get_bg_color());
        self.filled(at, fill, Some(&style));
    }

    fn style(&self, item: &str) -> Option<Gd<StyleBox>> {
        self.control.get_theme_stylebox(item)
    }

    /// The room `style` leaves inside the control.
    fn inside(&self, style: Option<&Gd<StyleBox>>) -> Rect2 {
        let [left, top, right, bottom] = SIDES.map(|side| match style {
            Some(style) => style.get_margin(side),
            None => 0.0,
        });
        let size = self.bounds.size - Vector2::new(left + right, top + bottom) * self.scale;
        Rect2::new(
            self.bounds.position + Vector2::new(left, top) * self.scale,
            Vector2::new(size.x.max(0.0), size.y.max(0.0)),
        )
    }

    fn says(&mut self, words: Words, area: Rect2) {
        if words.text.is_empty() {
            return;
        }
        let mut row = VarDictionary::new();
        row.set("text", &words.text.to_variant());
        row.set("color", &color(times(words.color, self.tint)));
        row.set("size", &(words.size as f32 * self.scale.y).to_variant());
        row.set("area", &rect(area));
        row.set("horizontal", &words.horizontal.to_variant());
        row.set("vertical", &words.vertical.to_variant());
        row.set("wrap", &words.wrap.to_variant());
        if let Some(font) = words.font {
            row.set("font", &(font as i64).to_variant());
        }
        if let Some((size, held)) = words.edged.outline {
            let held = times(held, self.tint);
            row.set(
                "outline",
                &cast(size as f32 * self.scale.y, Vector2::ZERO, held),
            );
        }
        if let Some((size, offset, held)) = words.edged.shadow {
            let held = times(held, self.tint);
            let size = size as f32 * self.scale.y;
            row.set("shadow", &cast(size, offset * self.scale, held));
        }
        self.label = Some(row);
    }

    /// The number of the file of `font`, naming what of it the picture cannot show.
    fn face(&mut self, font: Option<Gd<Font>>) -> Option<usize> {
        let font = font?;
        let face = self.fonts.face(&font);
        let name = font.get_font_name().to_string();
        match face {
            Face::Own => None,
            Face::File { number, varied } => {
                if varied {
                    self.lacks(&["font ", &name, " · its variation is not drawn"].concat());
                }
                Some(number)
            }
            Face::Fileless => {
                self.lacks(&["font ", &name, " · the editor's own font stands in"].concat());
                None
            }
        }
    }

    /// The font the theme gives the control.
    fn lettering(&mut self) -> Option<usize> {
        self.face(self.control.get_theme_font("font"))
    }

    /// The outline the theme puts round the letters of the control.
    fn rim(&self) -> Edged {
        let size = self.control.get_theme_constant("outline_size");
        let held = self.control.get_theme_color("font_outline_color");
        Edged {
            outline: outlined(size, held),
            shadow: None,
        }
    }

    fn label(&mut self, label: &Gd<Label>) {
        let style = self.style("normal");
        self.styled("normal", style.clone(), self.bounds);
        let mut size = self.control.get_theme_font_size("font_size");
        let mut color = self.control.get_theme_color("font_color");
        let mut shadow = self.control.get_theme_color("font_shadow_color");
        let mut around = self.control.get_theme_constant("shadow_outline_size");
        let across_by = self.control.get_theme_constant("shadow_offset_x");
        let down_by = self.control.get_theme_constant("shadow_offset_y");
        let mut offset = Vector2::new(across_by as f32, down_by as f32);
        let mut edged = self.rim();
        let font = if let Some(settings) = label.get_label_settings() {
            size = settings.get_font_size();
            color = settings.get_font_color();
            shadow = settings.get_shadow_color();
            around = settings.get_shadow_size();
            offset = settings.get_shadow_offset();
            edged.outline = outlined(settings.get_outline_size(), settings.get_outline_color());
            self.lacks("label settings · their spacing and stacked effects are not drawn");
            let own = settings.get_font();
            self.face(own.or_else(|| self.control.get_theme_font("font")))
        } else {
            self.lettering()
        };
        edged.shadow = (shadow.a > 0.0).then_some((around, offset, shadow));
        let mut text = label.get_text().to_string();
        if label.is_uppercase() {
            text = text.to_uppercase();
        }
        let words = Words {
            text,
            color,
            size,
            font,
            edged,
            horizontal: across(label.get_horizontal_alignment()),
            vertical: down(label.get_vertical_alignment()),
            wrap: label.get_autowrap_mode() != AutowrapMode::OFF,
        };
        let area = self.inside(style.as_ref());
        self.says(words, area);
    }

    fn button(&mut self, button: &Gd<Button>) {
        let (item, tone) = match button.get_draw_mode() {
            DrawMode::DISABLED => ("disabled", "font_disabled_color"),
            DrawMode::PRESSED => ("pressed", "font_pressed_color"),
            _ => ("normal", "font_color"),
        };
        let style = self.style(item);
        if !button.is_flat() {
            self.styled(item, style.clone(), self.bounds);
        }
        if button.get_button_icon().is_some() {
            self.lacks("the icon is not drawn");
        }
        let font = self.lettering();
        let words = Words {
            text: button.get_text().to_string(),
            color: self.control.get_theme_color(tone),
            size: self.control.get_theme_font_size("font_size"),
            font,
            edged: self.rim(),
            horizontal: across(button.get_text_alignment()),
            vertical: "center",
            wrap: button.get_autowrap_mode() != AutowrapMode::OFF,
        };
        let area = self.inside(style.as_ref());
        self.says(words, area);
    }

    /// The bar behind, and over it as much of the fill as the value is of the range.
    fn bar(&mut self, bar: &Gd<ProgressBar>) {
        self.styled("background", self.style("background"), self.bounds);
        let fill = self.style("fill");
        let ratio = bar.get_as_ratio() as f32;
        let mode = bar.get_fill_mode();
        let upright = mode == FillMode::TOP_TO_BOTTOM || mode == FillMode::BOTTOM_TO_TOP;
        let sides = if upright {
            [Side::TOP, Side::BOTTOM]
        } else {
            [Side::LEFT, Side::RIGHT]
        };
        // The engine never draws the fill shorter than its own margins.
        let least: f32 = match &fill {
            Some(fill) => sides.map(|side| fill.get_margin(side)).iter().sum(),
            None => 0.0,
        };
        let size = bar.get_size();
        let room = if upright { size.y } else { size.x };
        let filled = (ratio * (room - least)).round();
        if filled > 0.0 {
            let mut at = self.bounds;
            let length = (filled + least) * if upright { self.scale.y } else { self.scale.x };
            if upright {
                if mode == FillMode::BOTTOM_TO_TOP {
                    at.position.y += at.size.y - length;
                }
                at.size.y = length;
            } else {
                if mode == FillMode::END_TO_BEGIN {
                    at.position.x += at.size.x - length;
                }
                at.size.x = length;
            }
            self.styled("fill", fill, at);
        }
        if bar.is_percentage_shown() {
            let font = self.lettering();
            let percent = (bar.get_as_ratio() * 100.0).round();
            let words = Words {
                text: [&percent.to_string(), "%"].concat(),
                color: self.control.get_theme_color("font_color"),
                size: self.control.get_theme_font_size("font_size"),
                font,
                edged: self.rim(),
                horizontal: "center",
                vertical: "center",
                wrap: false,
            };
            self.says(words, self.bounds);
        }
    }

    fn of_class(&mut self) {
        let held = self.control.clone();
        if let Ok(button) = held.clone().try_cast::<Button>() {
            self.button(&button);
        } else if let Ok(label) = held.clone().try_cast::<Label>() {
            self.label(&label);
        } else if let Ok(bar) = held.clone().try_cast::<ProgressBar>() {
            self.bar(&bar);
        } else if held.clone().try_cast::<Panel>().is_ok() {
            self.styled("panel", self.style("panel"), self.bounds);
        } else if let Ok(plain) = held.clone().try_cast::<ColorRect>() {
            self.filled(self.bounds, Some(plain.get_color()), None);
        } else if let Ok(shown) = held.try_cast::<TextureRect>()
            && shown.get_texture().is_some()
        {
            self.lacks("the texture is not drawn");
        }
    }
}

/// What `control` draws, tinted with `tint` and cut at `clip`, with the fonts of the layout
/// so far.
pub(super) fn of(
    control: &Gd<Control>,
    (tint, clip): (Color, Option<Rect2>),
    fonts: &mut Fonts,
) -> VarDictionary {
    let transform = control.get_global_transform();
    let mut painter = Painter {
        control,
        bounds: control.get_global_rect(),
        scale: transform.scale(),
        tint,
        boxes: VarArray::new(),
        label: None,
        missing: Vec::new(),
        fonts,
    };
    painter.of_class();
    if transform.rotation() != 0.0 {
        painter.lacks("the rotation is not drawn");
    }
    let mut row = VarDictionary::new();
    if let Some(clip) = clip {
        row.set("clip", &rect(clip));
    }
    row.set("boxes", &painter.boxes.to_variant());
    if let Some(label) = painter.label {
        row.set("label", &label.to_variant());
    }
    let mut missing = VarArray::new();
    for line in &painter.missing {
        missing.push(&line.to_variant());
    }
    row.set("missing", &missing.to_variant());
    row
}
