//! The sides a cell of an item grid can have, and what is said of them. The game and the
//! tools both read this one file: the tools compile it by path, so it names no crate.

macro_rules! cells {
    ($start:literal, $smallest:literal, $largest:literal) => {
        /// The side of a cell an item grid starts with, in pixels.
        pub const CELL: u16 = $start;
        /// The smallest and the largest side of a cell, in pixels.
        pub const CELLS: std::ops::RangeInclusive<u16> = $smallest..=$largest;
        /// What a running game says of another side.
        #[allow(
            dead_code,
            reason = "each crate that reads this file uses a part of it"
        )]
        pub const CELL_REFUSED: &str = concat!(
            "RPG: the cell of an item grid is from ",
            $smallest,
            " to ",
            $largest,
            " pixels."
        );
        /// What the tools say of another side.
        #[allow(
            dead_code,
            reason = "each crate that reads this file uses a part of it"
        )]
        pub const CELL_SIZE_REFUSED: &str = concat!(
            "Only an ItemGrid has a cell size, from ",
            $smallest,
            " to ",
            $largest,
            "."
        );
        /// What the field of the editor shows while it is empty.
        #[allow(
            dead_code,
            reason = "each crate that reads this file uses a part of it"
        )]
        pub const CELL_HINT: &str = concat!("Pixels, empty for ", $start);
    };
}

cells!(48, 8, 512);
