Frameworks editor
=================

A desktop application for making Godot 4.8 games by drawing their logic.

Start ./editor from this folder. Keep libframeworks_development.so beside it:
the editor uses it when it runs the engine. REQUIRES.txt says what else the
machine needs.

To show it among the applications of the desktop, run these from this folder:

    ln -s "$PWD/editor" ~/.local/bin/frameworks-editor
    install -D -m 644 frameworks.desktop ~/.local/share/applications/frameworks.desktop
    install -D -m 644 frameworks.svg ~/.local/share/icons/hicolor/scalable/apps/frameworks.svg

The first one needs ~/.local/bin among the folders of PATH.

What is in this folder
----------------------

MANIFEST.txt     version, revision, target, engine and how it was built
SHA256SUMS.txt   the SHA-256 of every other file; sha256sum --check SHA256SUMS.txt
UPGRADE.txt      installing a newer version and going back
NOTICES.txt      the software the editor is built from, licences in licenses/
frameworks.desktop, frameworks.svg   the entry and icon for the desktop
docs/llms.md     the machine interface, `editor api` and `editor mcp`
docs/SKILL.md    how an AI agent uses it
docs/manual/     the manual, opened by Help > Documentation (F1)

Exported games
--------------

What Frameworks builds into a game needs no Rust and no editor on the player's
machine. Beside its program, an export writes <program>.notices.txt: give it to
players with the game.
