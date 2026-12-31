//! An installation an earlier version made is taken over, not left beside the
//! new one.

use super::{Outcome, fresh, generation, offered};
use crate::install::{RESOURCE, extension_text, install};
use crate::manifest;
use std::fs;

#[test]
fn an_installation_of_the_previous_version_is_taken_over() -> Outcome {
    let root = fresh("previous")?;
    let game = root.join("game");
    let first = generation(&root.join("store"), 1, b"first library")?;
    let part = &first.manifest().library;
    let version = [manifest::hex(part.sum), "-1".into()].concat();
    let owned = game.join(crate::install::OWNED);
    fs::create_dir_all(owned.join("state"))?;
    fs::create_dir_all(owned.join(&version))?;
    fs::write(owned.join(&version).join(&part.name), b"first library")?;
    fs::write(owned.join("owner"), crate::install::OWNER)?;
    fs::write(
        owned.join(crate::install::EXT),
        extension_text(&version, &part.name),
    )?;
    fs::create_dir_all(game.join(".godot"))?;
    let list = [RESOURCE, "\n"].concat();
    fs::write(game.join(".godot/extension_list.cfg"), list)?;
    let body = [
        "frameworks-record 1\nversion ",
        &version,
        "\nnumber 1\nidentity 0123456789abcdef\nsize ",
        &part.size.to_string(),
        "\nsum ",
        &manifest::hex(part.sum),
        "\n",
    ]
    .concat();
    let mut check = compiler::Fnv::new();
    check.feed(body.as_bytes());
    let record = [&body, "end ", &manifest::hex(check.finish()), "\n"].concat();
    fs::write(owned.join("state/record"), record)?;

    let second = generation(&root.join("store"), 2, b"second library")?;
    install(&second, &game)?;
    let named = Some(manifest::library_name(2));
    assert_eq!(offered(&game), [named.clone(), None, named]);
    Ok(())
}
