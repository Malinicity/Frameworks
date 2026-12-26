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
