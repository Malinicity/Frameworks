Frameworks editor
=================

A desktop application for making Godot 4.8 games by drawing their logic.

Start editor.exe. Keep frameworks_development.dll beside it: the editor uses it
when it runs the engine. REQUIRES.txt says what else the machine needs.

What is in this folder
----------------------

MANIFEST.txt     version, revision, target, engine and how it was built
SHA256SUMS.txt   the SHA-256 of every other file; certutil -hashfile <file> SHA256
UPGRADE.txt      installing a newer version and going back
NOTICES.txt      the software the editor is built from, licences in licenses/
docs/llms.md     the machine interface, `editor api` and `editor mcp`
docs/SKILL.md    how an AI agent uses it

Exported games
--------------

What Frameworks builds into a game needs no Rust, no editor and no Visual C++
redistributable on the player's machine. Beside its program, an export writes
<program>.notices.txt: give it to players with the game.
