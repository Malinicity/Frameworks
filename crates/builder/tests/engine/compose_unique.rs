//! A resource of a file is made unique: the scene keeps a copy of it and of what it holds
//! inside its file, and goes on naming the files it uses.

use super::super::Game;
use super::{prepared, set};
use crate::support::{Made, Outcome};
use builder::{PropertyValue, Refusal, SceneEdit};
use std::fs;
use std::sync::atomic::AtomicBool;

const FILL: &str =
    "[gd_resource type=\"GradientTexture2D\" format=3]\n\n[resource]\nwidth = 16\nheight = 16\n";
const MOVES: &str = "[gd_resource type=\"AnimationLibrary\" format=3]\n\n[sub_resource type=\"Animation\" id=\"walk\"]\nlength = 2.0\n\n[sub_resource type=\"Animation\" id=\"rest\"]\nlength = 3.0\n\n[resource]\n_data = {\n&\"rest\": SubResource(\"rest\"),\n&\"walk\": SubResource(\"walk\")\n}\n";
const TILES: &str = "[gd_resource type=\"TileSet\" format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://fill.tres\" id=\"1\"]\n\n[sub_resource type=\"TileSetAtlasSource\" id=\"ground\"]\ntexture = ExtResource(\"1\")\n0:0/0 = 0\n0:0/0/physics_layer_0/polygon_0/points = PackedVector2Array(-8, -8, 8, -8, 8, 8)\n\n[resource]\nphysics_layer_0/collision_layer = 1\nsources/0 = SubResource(\"ground\")\n";
const ROUND: &str = "[gd_resource type=\"CircleShape2D\" format=3]\n\n[resource]\nradius = 8.0\n";
const LOOK: &str = "[gd_resource type=\"Theme\" format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://fill.tres\" id=\"1\"]\n\n[sub_resource type=\"StyleBoxFlat\" id=\"box\"]\ncorner_radius_top_left = 5\n\n[resource]\nButton/icons/arrow = ExtResource(\"1\")\nButton/styles/normal = SubResource(\"box\")\n";
const LEVEL: &str = "[gd_scene format=3]\n\n[ext_resource type=\"AnimationLibrary\" path=\"res://moves.tres\" id=\"1\"]\n[ext_resource type=\"TileSet\" path=\"res://tiles.tres\" id=\"2\"]\n[ext_resource type=\"Shape2D\" path=\"res://round.tres\" id=\"3\"]\n[ext_resource type=\"Theme\" path=\"res://look.tres\" id=\"4\"]\n\n[node name=\"Level\" type=\"Node2D\"]\n\n[node name=\"One\" type=\"AnimationPlayer\" parent=\".\"]\nlibraries/ = ExtResource(\"1\")\n\n[node name=\"Two\" type=\"AnimationPlayer\" parent=\".\"]\nlibraries/ = ExtResource(\"1\")\n\n[node name=\"Idle\" type=\"AnimationPlayer\" parent=\".\"]\n\n[node name=\"Ground\" type=\"TileMapLayer\" parent=\".\"]\ntile_set = ExtResource(\"2\")\n\n[node name=\"Left\" type=\"CollisionShape2D\" parent=\".\"]\nshape = ExtResource(\"3\")\n\n[node name=\"Right\" type=\"CollisionShape2D\" parent=\".\"]\nshape = ExtResource(\"3\")\n\n[node name=\"Empty\" type=\"CollisionShape2D\" parent=\".\"]\n\n[node name=\"Hud\" type=\"Control\" parent=\".\"]\ntheme = ExtResource(\"4\")\n";

fn level(name: &str) -> Made<Game> {
    let game = prepared(name)?;
    for (file, text) in [
        ("fill.tres", FILL),
        ("moves.tres", MOVES),
        ("tiles.tres", TILES),
        ("round.tres", ROUND),
        ("look.tres", LOOK),
        ("level.tscn", LEVEL),
    ] {
        fs::write(game.project.join(file), text)?;
    }
    Ok(game)
}

pub(super) fn unique(node: &str, property: &str) -> SceneEdit {
    SceneEdit::MakeUnique {
        node: node.into(),
        property: property.into(),
    }
}

#[test]
fn a_resource_of_a_file_is_made_unique_with_what_it_holds() -> Outcome {
    let game = level("compose-unique")?;
    let scene = "res://level.tscn";
    let edits = [
        unique("One", "libraries/"),
        unique("Two", "libraries/"),
        unique("Ground", "tile_set"),
        unique("Left", "shape"),
        unique("Right", "shape"),
        unique("Hud", "theme"),
    ];
    let proposal = game.compose(scene, &edits)?;
    // Applying writes what was seen, so the same request says the same bytes again.
    let again = game.compose(scene, &edits)?;
    let bytes = |held: &builder::Proposal| held.files.first().map(|file| file.after.clone());
    assert_eq!(bytes(&proposal), bytes(&again));
    let text = game.publish(&proposal)?;
    for gone in [
        "moves.tres",
        "tiles.tres",
        "round.tres",
        "look.tres",
        ".tres::",
    ] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }
    assert!(text.contains("path=\"res://fill.tres\""), "{text}");
    for (class, count) in [
        ("AnimationLibrary", 1),
        ("Animation", 2),
        ("TileSet", 1),
        ("TileSetAtlasSource", 1),
        ("CircleShape2D", 1),
        ("Theme", 1),
        ("StyleBoxFlat", 1),
    ] {
        let said = ["[sub_resource type=\"", class, "\""].concat();
        assert_eq!(text.matches(&said).count(), count, "{class}\n{text}");
    }
    for kept in [
        "length = 2.0",
        "length = 3.0",
        "physics_layer_0/collision_layer = 1",
        "0:0/0/physics_layer_0/polygon_0/points = PackedVector2Array(-8, -8, 8, -8, 8, 8)",
        "radius = 8.0",
        "corner_radius_top_left = 5",
    ] {
        assert!(text.contains(kept), "{kept}\n{text}");
    }
    for (file, held) in [
        ("moves.tres", MOVES),
        ("tiles.tres", TILES),
        ("round.tres", ROUND),
        ("look.tres", LOOK),
    ] {
        assert_eq!(
            fs::read(game.project.join(file))?,
            held.as_bytes(),
            "{file}"
        );
    }
    // The copy is the scene's own: what it holds is set here.
    let wider = set("Left", "shape:radius", PropertyValue::Float(9.0));
    let text = game.publish(&game.compose(scene, &[wider])?)?;
    assert!(text.contains("radius = 9.0"), "{text}");
    Ok(())
}

/// One white pixel.
const PIXEL: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\x0aIDATx\x9cc\0\x01\0\0\x05\0\x01\x0d\x0a\x2d\xb4\0\0\0\0IEND\xae\x42\x60\x82";
/// Eight samples of silence.
const WAVE: &[u8] = b"RIFF,\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x08\0\0\0\x80\x80\x80\x80\x80\x80\x80\x80";
const MEDIA: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://paint.png\" id=\"1\"]\n[ext_resource type=\"AudioStream\" path=\"res://step.wav\" id=\"2\"]\n[ext_resource type=\"AudioStream\" path=\"res://hum.ogg\" id=\"3\"]\n\n[node name=\"Media\" type=\"Node\"]\n\n[node name=\"Picture\" type=\"Sprite2D\" parent=\".\"]\ntexture = ExtResource(\"1\")\n\n[node name=\"Same\" type=\"Sprite2D\" parent=\".\"]\ntexture = ExtResource(\"1\")\n\n[node name=\"Later\" type=\"Sprite2D\" parent=\".\"]\n\n[node name=\"Step\" type=\"AudioStreamPlayer\" parent=\".\"]\nstream = ExtResource(\"2\")\n\n[node name=\"Hum\" type=\"AudioStreamPlayer\" parent=\".\"]\nstream = ExtResource(\"3\")\n";

/// The fields of a Vorbis header, each a value and its width, least significant bit first.
fn packed(fields: &[(u32, u32)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let bits = fields
        .iter()
        .flat_map(|(value, width)| (0..*width).map(move |bit| (value >> bit) & 1 == 1));
    for (filled, bit) in bits.enumerate() {
        if filled % 8 == 0 {
            bytes.push(0u8);
        }
        if let Some(last) = bytes.last_mut() {
            *last |= u8::from(bit) << (filled % 8);
        }
    }
    bytes
}

/// One Ogg page of packets that are each shorter than one segment.
fn page(kind: u8, granule: u64, sequence: u32, packets: &[&[u8]]) -> Vec<u8> {
    let lengths: Vec<u8> = packets
        .iter()
        .filter_map(|packet| u8::try_from(packet.len()).ok())
        .collect();
    let mut bytes = b"OggS\0".to_vec();
    bytes.push(kind);
    bytes.extend(granule.to_le_bytes());
    bytes.extend(1u32.to_le_bytes());
    bytes.extend(sequence.to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(u8::try_from(lengths.len()));
    bytes.extend(lengths);
    bytes.extend(packets.concat());
    let checksum = bytes.iter().fold(0u32, |held, byte| {
        (0..8).fold(held ^ (u32::from(*byte) << 24), |held, _| {
            let high = held & 0x8000_0000 != 0;
            (held << 1) ^ if high { 0x04c1_1db7 } else { 0 }
        })
    });
    bytes.splice(22..26, checksum.to_le_bytes());
    bytes
}

/// The smallest Ogg Vorbis stream: one codebook, a flat floor and three silent packets, with
/// the comments `tags`, each `NAME=value`, in the order they are given.
fn vorbis(tags: &[&str]) -> Vec<u8> {
    let name: &[u8] = b"\x01vorbis\0\0\0\0\x01\x40\x1f\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x66\x01";
    let length = |held: usize| {
        let held = u32::try_from(held).into_iter().sum::<u32>();
        held.to_le_bytes()
    };
    // An unnamed vendor, then the comments and the framing bit.
    let mut comment = b"\x03vorbis\0\0\0\0".to_vec();
    comment.extend(length(tags.len()));
    for tag in tags {
        comment.extend(length(tag.len()));
        comment.extend(tag.as_bytes());
    }
    comment.push(1);
    let book = [
        (0, 8),
        (0x0056_4342, 24),
        (1, 16),
        (2, 24),
        (0, 2),
        (0, 10),
        (0, 4),
    ];
    let time_and_floor = [(0, 6), (0, 16), (0, 6), (1, 16), (0, 5), (0, 2), (4, 4)];
    let residue = [
        (0, 6),
        (0, 16),
        (0, 24),
        (0, 24),
        (0, 24),
        (0, 6),
        (0, 8),
        (0, 4),
    ];
    let mapping = [(0, 6), (0, 16), (0, 4), (0, 24)];
    let mode = [(0, 6), (0, 1), (0, 16), (0, 16), (0, 8), (1, 1)];
    let fields = [
        &book[..],
        &time_and_floor[..],
        &residue[..],
        &mapping[..],
        &mode[..],
    ];
    let setup = [&b"\x05vorbis"[..], &packed(&fields.concat())].concat();
    let silent: &[u8] = &[0];
    [
        page(2, 0, 0, &[name]),
        page(0, 0, 1, &[&comment, &setup]),
        page(4, 64, 2, &[silent, silent, silent]),
    ]
    .concat()
}

#[test]
fn an_imported_file_is_embedded_by_one_edit() -> Outcome {
    let game = prepared("compose-unique-imported")?;
    let sources = [
        ("paint.png", PIXEL.to_vec()),
        ("step.wav", WAVE.to_vec()),
        ("hum.ogg", vorbis(&[])),
    ];
    for (file, held) in &sources {
        fs::write(game.project.join(file), held)?;
    }
    fs::write(game.project.join("media.tscn"), MEDIA)?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let scene = "res://media.tscn";
    let painted = PropertyValue::Resource("res://paint.png".into());
    let edits = [
        unique("Picture", "texture"),
        unique("Same", "texture"),
        set("Later", "texture", painted),
        unique("Later", "texture"),
        unique("Step", "stream"),
        unique("Hum", "stream"),
    ];
    let proposal = game.compose(scene, &edits)?;
    let again = game.compose(scene, &edits)?;
    let bytes = |held: &builder::Proposal| held.files.first().map(|file| file.after.clone());
    assert_eq!(bytes(&proposal), bytes(&again));
    let text = game.publish(&proposal)?;
    for gone in [
        "ext_resource",
        "res://.godot",
        "paint.png",
        "step.wav",
        "hum.ogg",
    ] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }
    // One copy of a file, however many properties hold it.
    for class in [
        "PortableCompressedTexture2D",
        "AudioStreamWAV",
        "AudioStreamOggVorbis",
        "OggPacketSequence",
    ] {
        let said = ["[sub_resource type=\"", class, "\""].concat();
        assert_eq!(text.matches(&said).count(), 1, "{class}\n{text}");
    }
    assert_eq!(text.matches("texture = SubResource(").count(), 3, "{text}");
    assert_eq!(text.matches("stream = SubResource(").count(), 2, "{text}");
    for (file, held) in &sources {
        assert_eq!(&fs::read(game.project.join(file))?, held, "{file}");
    }
    // The scene needs neither the sources nor what the engine imported from them.
    for (file, _) in &sources {
        fs::remove_file(game.project.join(file))?;
        fs::remove_file(game.project.join([file, ".import"].concat()))?;
    }
    fs::remove_dir_all(game.project.join(".godot").join("imported"))?;
    let quieter = set("Hum", "volume_db", PropertyValue::Float(-3.0));
    let after = game.publish(&game.compose(scene, &[quieter])?)?;
    assert!(after.contains("volume_db = -3.0"), "{after}");
    assert_eq!(after.matches("[sub_resource ").count(), 4, "{after}");
    Ok(())
}

const CUT: &str = "[gd_scene format=3]\n\n[ext_resource type=\"AudioStream\" path=\"res://cut.ogg\" id=\"1\"]\n\n[node name=\"Sounds\" type=\"Node\"]\n\n[node name=\"Cut\" type=\"AudioStreamPlayer\" parent=\".\"]\nstream = ExtResource(\"1\")\n";

/// A scene writes the keys of a dictionary in their order, so the tags of a file come back in
/// another one than the engine read them in.
#[test]
fn a_sound_whose_tags_are_not_in_order_is_embedded() -> Outcome {
    let game = prepared("compose-unique-tagged")?;
    let sound = vorbis(&["TRACKNUMBER=25", "TITLE=knifeSlice"]);
    fs::write(game.project.join("cut.ogg"), sound)?;
    fs::write(game.project.join("cut.tscn"), CUT)?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let scene = "res://cut.tscn";
    let text = game.publish(&game.compose(scene, &[unique("Cut", "stream")])?)?;
    for kept in ["\"title\": \"knifeSlice\"", "\"tracknumber\": \"25\""] {
        assert!(text.contains(kept), "{kept}\n{text}");
    }
    assert!(!text.contains("cut.ogg"), "{text}");
    // The scene is then changed again as any other.
    let quieter = set("Cut", "volume_db", PropertyValue::Float(-3.0));
    let text = game.publish(&game.compose(scene, &[quieter])?)?;
    assert!(text.contains("\"tracknumber\": \"25\""), "{text}");
    Ok(())
}

#[test]
fn what_holds_no_resource_is_not_made_unique() -> Outcome {
    let game = level("compose-unique-refused")?;
    for (node, property) in [
        ("Empty", "shape"),
        ("Idle", "libraries/"),
        ("Ground", "position"),
    ] {
        let refused = Refusal::NoResource {
            node: node.into(),
            property: property.into(),
        };
        game.refused("res://level.tscn", unique(node, property), &refused)?;
    }
    let refused = Refusal::NoProperty {
        node: "Ground".into(),
        property: "shape".into(),
    };
    game.refused("res://level.tscn", unique("Ground", "shape"), &refused)
}
