//! What brings a media file into a project takes, and what it leaves when the
//! engine cannot import it.

use super::*;
use crate::project::{LARGEST_MEDIA, arrival, bring};

/// A stand-in for the engine: a script that does `body` in the project, which
/// is its third argument.
fn engine(root: &Path, name: &str, body: &str) -> std::io::Result<PathBuf> {
    let engine = root.join(name);
    fs::write(&engine, ["@echo off\r\n", body].concat())?;
    Ok(engine)
}

/// Imports `audio/hit.ogg`.
const IMPORTS: &str = "mkdir \"%~3\\.godot\\imported\" 2>nul\r\n\
    >\"%~3\\audio\\hit.ogg.import\" echo [remap]\r\n\
    >>\"%~3\\audio\\hit.ogg.import\" echo importer=\"oggvorbisstr\"\r\n\
    >>\"%~3\\audio\\hit.ogg.import\" echo [params]\r\n\
    >>\"%~3\\audio\\hit.ogg.import\" echo loop=false\r\n\
    exit /b 0\r\n";

const FAILS: &str = "echo ERROR: Failed to import res://hit.ogg 1>&2\r\nexit /b 0\r\n";

/// What `hit.ogg` holds: what an Ogg file starts with, and no more.
const SOUND: &[u8] = b"OggS sound";

/// A project and a folder outside it that holds `hit.ogg`.
fn arranged(name: &str) -> std::io::Result<(PathBuf, PathBuf)> {
    let root = folder(name)?;
    fs::write(root.join("project.godot"), "config_version=5\n")?;
    let away = folder(&[name, "-away"].concat())?;
    fs::write(away.join("hit.ogg"), SOUND)?;
    Ok((root, away))
}

#[test]
fn only_media_of_one_file_comes_into_the_folders_of_the_project() -> Outcome {
    let (root, away) = arranged("arrival")?;
    let sound = away.join("hit.ogg");
    let coming = arrival(&root, &sound, "res://audio/hit.ogg")?;
    assert_eq!(coming.bytes(), SOUND);
    assert!(coming.held().is_none());
    assert!(!root.join("audio").exists(), "looking writes nothing");

    let refused = |source: &Path, asked: &str| {
        let refused = arrival(&root, source, asked).err();
        refused.map(|error| error.kind())
    };
    let invalid = Some(ErrorKind::InvalidInput);
    // What would name files left outside, another kind of file, and places that
    // are not of the project.
    fs::write(away.join("hero.gltf"), b"{}")?;
    assert_eq!(refused(&away.join("hero.gltf"), "res://hero.gltf"), invalid);
    for asked in [
        "res://hit.wav",
        "audio/hit.ogg",
        "res://../hit.ogg",
        "res://addons/kit/hit.ogg",
        "res://frameworks/hit.ogg",
        "res://.godot/hit.ogg",
        "res://frameworks_generated/hit.ogg",
    ] {
        assert_eq!(refused(&sound, asked), invalid, "{asked}");
    }
    assert_eq!(refused(Path::new("hit.ogg"), "res://hit.ogg"), invalid);
    // A file that is not what its name says: the engine would take a sound of
    // it all the same, an empty one.
    for name in ["hit.wav", "hit.png", "hit.glb", "hit.ttf"] {
        fs::write(away.join(name), "not that")?;
        let asked = ["res://", name].concat();
        assert_eq!(refused(&away.join(name), &asked), invalid, "{name}");
    }
    let missing = refused(&away.join("none.ogg"), "res://none.ogg");
    assert_eq!(missing, Some(ErrorKind::NotFound));

    fs::write(root.join("held.ogg"), b"old")?;
    assert_eq!(refused(&root.join("held.ogg"), "res://held.ogg"), invalid);
    let replacing = arrival(&root, &sound, "res://held.ogg")?;
    assert_eq!(replacing.held(), Some(&b"old"[..]));

    let large = away.join("large.tga");
    fs::File::create(&large)?.set_len(LARGEST_MEDIA + 1)?;
    assert_eq!(refused(&large, "res://large.tga"), invalid);
    Ok(())
}

/// What an Ogg Theora video starts with: its first page and the Theora header in it.
const VIDEO: &[u8] = b"OggS page \x80theora header";

#[test]
fn a_video_comes_in_as_it_is_with_no_import() -> Outcome {
    let (root, away) = arranged("video")?;
    let video = away.join("clip.ogv");
    fs::write(&video, VIDEO)?;
    // An engine that fails whatever it is asked: a video asks nothing of it.
    let fails = engine(&root, "fails.cmd", FAILS)?;
    let going = AtomicBool::new(false);

    let coming = arrival(&root, &video, "res://video/clip.ogv")?;
    let stopped = bring(&fails, &coming, &AtomicBool::new(true));
    assert!(matches!(&stopped, Err(error) if error.kind() == ErrorKind::Interrupted));
    assert!(!root.join("video").exists(), "a stopped one writes nothing");

    bring(&fails, &coming, &going)?;
    assert_eq!(fs::read(root.join("video/clip.ogv"))?, VIDEO);
    assert!(!root.join("video/clip.ogv.import").exists());
    assert_eq!(fs::read(&video)?, VIDEO, "the source stays");

    // A sound renamed would be a video with no picture.
    fs::write(away.join("hum.ogv"), SOUND)?;
    let refused = arrival(&root, &away.join("hum.ogv"), "res://hum.ogv").err();
    assert_eq!(
        refused.map(|error| error.kind()),
        Some(ErrorKind::InvalidInput)
    );
    Ok(())
}

#[test]
fn what_the_engine_cannot_import_leaves_the_project_as_it_was() -> Outcome {
    let (root, away) = arranged("bring")?;
    let sound = away.join("hit.ogg");
    let imports = engine(&root, "imports.cmd", IMPORTS)?;
    let fails = engine(&root, "fails.cmd", FAILS)?;
    let going = AtomicBool::new(false);

    let coming = arrival(&root, &sound, "res://audio/hit.ogg")?;
    let stopped = bring(&imports, &coming, &AtomicBool::new(true));
    assert!(matches!(&stopped, Err(error) if error.kind() == ErrorKind::Interrupted));
    assert!(!root.join("audio").exists(), "a stopped one writes nothing");

    let record = bring(&imports, &coming, &going)?;
    let importer = record.map(|held| held.importer);
    assert_eq!(importer.as_deref(), Some("oggvorbisstr"));
    assert_eq!(fs::read(root.join("audio/hit.ogg"))?, SOUND);
    assert_eq!(fs::read(&sound)?, SOUND, "the source stays");

    // A replacement the engine refuses: the file and its record as before.
    let recorded = fs::read(root.join("audio/hit.ogg.import"))?;
    fs::write(&sound, b"OggS broken")?;
    let coming = arrival(&root, &sound, "res://audio/hit.ogg")?;
    assert!(bring(&fails, &coming, &going).is_err());
    assert_eq!(fs::read(root.join("audio/hit.ogg"))?, SOUND);
    assert_eq!(fs::read(root.join("audio/hit.ogg.import"))?, recorded);

    // A new file it refuses is not there, nor the folders made for it.
    let coming = arrival(&root, &sound, "res://new/deep/hit.ogg")?;
    assert!(bring(&fails, &coming, &going).is_err());
    assert!(!root.join("new").exists());
    Ok(())
}
