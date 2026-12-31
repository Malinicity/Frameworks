//! Timelines whose tracks key controls, as the players of their widget.

use super::{Menu, class_of, compiled, connect, holds, menu, refused, taken, text};
use crate::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::graph::{Float, Kind, SymbolId};
use visual::semantic::{Held, Lanes, Timeline, TrackSort, WidgetEdit, WidgetSignal};

fn real(value: f64) -> Made<Float> {
    Ok(Float::new(value).ok_or("not a number")?)
}

/// A menu whose class hears one button, and its timeline with `tracks`.
fn keyed(seed: u8, tracks: &[(TrackSort, &str)]) -> Made<(Fixture, Menu)> {
    let mut fixture = Fixture::new(seed.into())?;
    let menu = menu(&mut fixture)?;
    for (node, name) in [(menu.play, "Play"), (menu.quit, "Quit")] {
        let edit = WidgetEdit::Rename {
            node,
            name: name.into(),
        };
        fixture.commit(&Refactor::EditWidget {
            id: menu.widget,
            edit,
        })?;
    }
    let control = taken(&mut fixture, "Control")?;
    let hud = class_of(&mut fixture, "Hud", control)?;
    let play = fixture.method(hud, "on_play", Vec::new(), Vec::new())?;
    connect(
        &mut fixture,
        &menu,
        menu.play,
        (WidgetSignal::Pressed, play.id),
    )?;
    animation(&mut fixture, hud, "Appear", tracks)?;
    Ok((fixture, menu))
}

fn animation(
    fixture: &mut Fixture,
    class: SymbolId,
    name: &str,
    tracks: &[(TrackSort, &str)],
) -> Outcome {
    let id = fixture.declare(&Refactor::CreateTimeline(class))?;
    let name = name.into();
    fixture.commit(&Refactor::Rename { id, name })?;
    let mut held = Timeline::new(class);
    (held.length, held.repeats, held.starts) = (Float::ONE, true, true);
    for (sort, name) in tracks {
        let track = held.add_track(*sort, name).map_err(|e| e.message())?;
        for time in [0.0, 1.0] {
            let mut value = Lanes::default();
            for lane in value.iter_mut().take(sort.lanes()) {
                *lane = real(time)?;
            }
            let added = held.add_key(track, real(time)?, value);
            added.map_err(|e| e.message())?;
        }
    }
    let what = Box::new(Held::Timeline(held));
    fixture.commit(&Refactor::SetContent { id, what })?;
    Ok(())
}

#[test]
fn a_timeline_that_keys_controls_is_an_animation_player_of_the_widget() -> Outcome {
    let tracks = [
        (TrackSort::Plane, "Play__position"),
        (TrackSort::Plane, "Quit__scale"),
        (TrackSort::Color, "Root__modulate"),
        (TrackSort::Float, "Play__visible"),
    ];
    let (fixture, _) = keyed(0xa1, &tracks)?;
    let generated = compiled(&fixture)?;
    let classes = text(&generated, "src/classes.rs")?;
    holds(
        classes,
        &[
            "godot::classes::AnimationPlayer::new_alloc()",
            "set_name(\"Appear\")",
            "add_animation(\"Appear\"",
            "/Play:position:x\"",
            "/Quit:scale:y\"",
            "\".:modulate:a\"",
            "/Play:visible\"",
            "bezier_track_insert_key",
            "LoopMode::LINEAR",
            "set_autoplay(\"Appear\")",
        ],
    );
    let timelines = generated.files.iter().any(|file| {
        file.text
            .contains("crate::timelines::Shape = crate::timelines::Shape")
    });
    assert!(!timelines, "a keyed timeline is also stepped");
    Ok(())
}

#[test]
fn a_widget_that_hears_no_signal_owns_its_timelines() -> Outcome {
    let mut fixture = Fixture::new(0xa6)?;
    let menu = menu(&mut fixture)?;
    let tracks = [(TrackSort::Color, "Root__modulate")];
    animation(&mut fixture, menu.widget, "Appear", &tracks)?;
    let generated = compiled(&fixture)?;
    holds(
        text(&generated, "src/classes.rs")?,
        &["add_animation(\"Appear\"", "\".:modulate:a\""],
    );
    // The timelines of a widget are copied with it and go with it.
    let timelines = |fixture: &Fixture| {
        let contents = fixture.authoring.symbols().contents.iter();
        contents.filter(|held| held.timeline().is_some()).count()
    };
    let id = menu.widget;
    fixture.commit(&Refactor::Duplicate(id))?;
    assert_eq!(timelines(&fixture), 2);
    fixture.commit(&Refactor::Delete(id))?;
    assert_eq!(timelines(&fixture), 1);
    Ok(())
}

#[test]
fn a_graph_node_cannot_take_a_keyed_timeline_as_well() -> Outcome {
    let (mut fixture, _) = keyed(0xa5, &[(TrackSort::Color, "Play__modulate")])?;
    let mut contents = fixture.authoring.symbols().contents.iter();
    let held = contents.find_map(|held| Some((held.id, held.timeline()?.owner)));
    let (timeline, hud) = held.ok_or("no timeline")?;
    let body = fixture.method(hud, "shows", Vec::new(), Vec::new())?;
    fixture.place_in(body.graph, Kind::Timeline(timeline))?;
    let told = refused(&fixture)?.to_string();
    assert!(told.contains("no graph node"), "{told}");
    Ok(())
}

#[test]
fn a_track_of_no_control_or_of_another_value_is_refused() -> Outcome {
    for (seed, track, why) in [
        (0xa2, (TrackSort::Plane, "Nope__position"), "no control"),
        (0xa3, (TrackSort::Float, "Play__position"), "keeps"),
        (0xa4, (TrackSort::Float, "Play__rotation"), "Control__"),
    ] {
        let tracks = [(TrackSort::Color, "Play__modulate"), track];
        let (fixture, _) = keyed(seed, &tracks)?;
        let told = refused(&fixture)?.to_string();
        assert!(told.contains(why), "{told}");
    }
    Ok(())
}
