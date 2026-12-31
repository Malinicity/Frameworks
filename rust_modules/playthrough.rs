//! The playthrough of a new player, played by `run_tests`: PLAY in the main
//! menu, a new game in slot 3, the first dungeon, a walk, a cast, and the slot
//! loaded again. Each playtest starts with an empty `user://` of its own, so
//! slot 3 is empty and the player's saves are left alone.

#[cfg(test)]
mod tests {
    use crate::playtest::Playtest;

    // Points of the 1920x1080 view, the middle of each button.
    const PLAY: (i32, i32) = (710, 943);
    const PLUS_3: (i32, i32) = (1260, 567);
    const NEW_3: (i32, i32) = (1261, 632);
    const SELECT_3: (i32, i32) = (1267, 637);
    const ENTER: (i32, i32) = (689, 972);
    const HUD_MENU: (i32, i32) = (1798, 1024);
    const EXIT: (i32, i32) = (1044, 258);
    const AHEAD: (i32, i32) = (960, 300);

    /// The wait before the click lets an expectation written just before it
    /// see the screen as it was.
    fn click(play: Playtest, at: (i32, i32)) -> Playtest {
        play.wait(200).click(at.0, at.1).wait(1000)
    }

    /// Chooses slot 3 on the loading page and enters it.
    fn load(play: Playtest) -> Playtest {
        let play = play.expect_control("Card3/Taken3/Select3");
        let play = click(play, SELECT_3);
        click(play, ENTER)
            .wait(500)
            .expect_hidden("MainMenu/LoadPage")
            .expect_control("Hud/SpellsButton")
    }

    #[test]
    fn new_game_walk_cast_and_load_again() {
        let play = Playtest::new()
            .wait(1500)
            .expect_control("MainPage/PlayButton");
        let play = click(play, PLAY).expect_control("Card3/Vacant3/Plus3");
        let play = click(play, PLUS_3).expect_control("Enter3/NewSlot3");
        let play = load(click(play, NEW_3).wait(500));

        // Forward and then right leads into the second encounter.
        let play = play
            .hold("move_forward", 5800)
            .wait(6000)
            .hold("move_right", 2700)
            .wait(3000)
            .hold("move_back", 200)
            .wait(300)
            .hold("move_left", 200)
            .wait(300)
            // LMB casts at the point under the cursor with the force key.
            .hold("force_attack", 1200)
            .wait(300);
        let play = click(play, AHEAD).wait(1000);

        let play = click(play, HUD_MENU).expect_control("ExitConfirm/ExitQuit");
        let play = click(play, EXIT).expect_hidden("Hud/SpellsButton");

        load(play)
            .expect_log("menu: slot 3 SLOT_EMPTY")
            .expect_log("save: slot 3 written at refuge_start")
            .expect_log("new game: slot 3 level 1")
            .expect_log("combat: entered refuge_start")
            .expect_log("menu: slot 3 SLOT_USED")
            .expect_log("restored: slot 3 level 1")
            .expect_log("reads back identical")
            .expect_log("encounters: R2 active")
            .expect_log("combat: cast FireBolt (Player")
            .expect_log("combat: FireBolt acts (Player")
            .play();
    }
}
