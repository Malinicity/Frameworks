# Aura

A 3D action RPG made with [Frameworks](https://github.com/Malinicity/Frameworks): a remake, for Godot 4.8, of the Aura project from Stephen Ulibarri's Unreal Engine course. Two dungeons, spells and attributes, save slots, and English and Spanish text.

It is a study exercise, not affiliated with or endorsed by the course or its author. See the [credits](CREDITS.md).

Behavior is in graphs (`graphs/`) and in Rust modules (`rust_modules/`), with abilities on GAS_Core. It has no GDScript. Assets are embedded in the scenes.

## Run it

1. Install Frameworks 1.0.2 or later from the [releases](https://github.com/Malinicity/Frameworks/releases), and Godot 4.8.
2. Get this branch:

   ```shell
   git clone -b Aura --single-branch https://github.com/Malinicity/Frameworks.git Aura
   ```

3. In Frameworks, open `Aura.fwks` and press Run. The first build takes a while.

Move with WASD, cast with the mouse buttons and the keys 1 to 4, turn the camera by dragging with the middle button, and open the options with Esc.
