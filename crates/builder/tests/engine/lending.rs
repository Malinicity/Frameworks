//! Fields and elements read out of variables, in a running game: they give
//! what was there when they were read, and a turn asks the heap for nothing.

use crate::desk::Desk;
use crate::support::Outcome;
use crate::{costs::with_hand, expect, shelves};
use builder::Profile;

#[test]
fn what_is_lent_reads_as_the_copy_did_and_a_turn_asks_the_heap_for_nothing() -> Outcome {
    let mut desk = Desk::new(0x1e4d)?;
    shelves::keeper(&mut desk.fixture)?;
    let plain = desk.made()?;
    // Only a Release library can carry the counter of what it asks the heap
    // for: a Debug one has an allocator of its own.
    let counted = with_hand(desk.made()?)?;
    for (made, profile, more) in [
        (&plain, Profile::Debug, "MORE <null>"),
        (&counted, Profile::Release, "MORE 0"),
    ] {
        let printed = desk.run_of(made, "game-project-lending", "lending", &[], profile)?;
        expect(
            &printed,
            &[
                // 32 turns of each item: its name, its score and the entry.
                "TICK 864",
                "PEEK 5 0",
                more,
                "SOUGHT 2",
                // The new name, read twice over, and the old length that was
                // written down before the write.
                "SWAPPED 335",
                "AFTER 3",
                // The names the loop began with, while the variable holds the
                // bag its body put there.
                "EACH 8",
                "LEFT 3",
            ],
        );
        assert!(!printed.contains("ERROR"), "{printed}");
    }
    Ok(())
}
