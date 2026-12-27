use super::{Colors, Contrast};
use iced::Color;

fn ratio(a: Color, b: Color) -> f32 {
    let (a, b) = (a.relative_luminance(), b.relative_luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn high() -> &'static Colors {
    Contrast::High.colors()
}

#[test]
fn a_primary_button_looks_disabled_when_it_is() {
    use iced::widget::button::Status;
    let theme = super::theme();
    let active = super::primary(&theme, Status::Active);
    let disabled = super::primary(&theme, Status::Disabled);
    assert_ne!(active.background, disabled.background);
    assert!(disabled.text_color.a < 1.0);
}

#[test]
fn text_reads_on_every_surface() {
    let c = high();
    for surface in [c.shell, c.panel, c.raised, c.dock, c.node, c.tab, c.title] {
        assert!(ratio(c.text, surface) >= 7.0);
        assert!(ratio(c.muted, surface) >= 7.0);
    }
    assert!(ratio(c.accent, c.selected) >= 4.5);
}

#[test]
fn borders_and_pin_colors_stand_out_from_their_background() {
    let c = high();
    assert!(ratio(c.border, c.panel) >= 3.0);
    assert!(ratio(c.node_border, c.canvas) >= 3.0);
    assert!(ratio(c.selected_border, c.selected) >= 3.0);
    for wire in [c.data, c.red, c.accent] {
        assert!(ratio(wire, c.canvas) >= 3.0);
    }
}

#[test]
fn the_variant_raises_the_contrast_of_the_approved_palette() {
    let (standard, c) = (Contrast::Standard.colors(), high());
    assert!(ratio(c.text, c.panel) > ratio(standard.text, standard.panel));
    assert!(ratio(c.muted, c.panel) > ratio(standard.muted, standard.panel));
    assert!(ratio(c.border, c.panel) > ratio(standard.border, standard.panel));
}

#[test]
fn the_row_of_a_menu_under_the_pointer_stands_out_from_the_menu() {
    use iced::widget::button::Status;
    let theme = super::theme();
    let menu = super::popup(&theme).background;
    assert_ne!(super::menu_row(&theme, Status::Hovered).background, menu);
    for c in [Contrast::Standard.colors(), high()] {
        assert!(ratio(c.hover, c.raised) >= 1.3);
        assert!(ratio(c.text, c.hover) >= 4.5);
        assert!(ratio(c.muted, c.hover) >= 4.5);
    }
}

/// The interface is graphite, and what is chosen is the light of that graphite:
/// no hue of its own. Amber stays for warnings alone, and text pins have theirs.
#[test]
fn what_is_chosen_is_neutral_and_only_a_warning_is_amber() {
    for c in [Contrast::Standard.colors(), high()] {
        for chosen in [c.accent, c.selected, c.selected_border] {
            let channels = [chosen.r, chosen.g, chosen.b];
            let spread =
                channels.into_iter().fold(0.0, f32::max) - channels.into_iter().fold(1.0, f32::min);
            assert!(spread <= 8.0 / 255.0);
        }
        assert!(c.warning.r > c.warning.b);
        assert_ne!(c.string, c.accent);
        assert_ne!(c.string, c.warning);
        assert!(ratio(c.accent, c.selected) >= 4.5);
        assert!(ratio(c.selected_border, c.selected) >= 3.0);
        for color in [c.accent, c.warning, c.string] {
            assert!(ratio(color, c.canvas) >= 3.0);
            assert!(ratio(color, c.panel) >= 4.5);
        }
    }
}

/// iced derives the highlight of selected text in a field from the accent,
/// which is as light as the text itself.
#[test]
fn selected_text_in_a_field_stays_readable() {
    let theme = super::theme();
    let selection = theme.extended_palette().primary.weak.color;
    assert!(ratio(Contrast::Standard.colors().text, selection) >= 4.5);
}

/// A node body is barely translucent: the brightest wire behind it only hints
/// at itself and never competes with what the node says.
#[test]
fn a_wire_behind_a_node_only_hints_at_itself() {
    let c = Contrast::Standard.colors();
    let wire = Color::from_rgb8(224, 222, 216);
    let body = c.node_body;
    let through = |under: Color| {
        let mix = |over: f32, under: f32| over * body.a + under * (1.0 - body.a);
        Color::from_rgb(
            mix(body.r, under.r),
            mix(body.g, under.g),
            mix(body.b, under.b),
        )
    };
    assert!(body.a < 1.0);
    assert!(ratio(through(wire), through(c.canvas)) <= 1.4);
    assert!(ratio(c.text, through(wire)) >= 4.5);
    assert_eq!(high().node_body.a, 1.0);
}

/// The white of the text is softened, short of the glare of pure white.
#[test]
fn text_is_a_soft_white_that_still_reads() {
    let c = Contrast::Standard.colors();
    assert!(ratio(c.text, c.canvas) <= 13.0);
    for surface in [c.panel, c.raised, c.selected, c.hover] {
        assert!(ratio(c.text, surface) >= 4.5);
    }
}
