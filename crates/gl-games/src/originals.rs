//! The game's own interface pieces, for "New pack".

macro_rules! piece {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!(
                "../../../frontend/public/games/lost-in-the-forest/ui/",
                $name,
                ".png"
            ))
            .as_slice(),
        )
    };
}

pub const ORIGINALS: [(&str, &[u8]); 18] = [
    piece!("pack"),
    piece!("side"),
    piece!("note"),
    piece!("wheel"),
    piece!("sign"),
    piece!("plank"),
    piece!("plank_on"),
    piece!("heart_full"),
    piece!("heart_empty"),
    piece!("notch_full"),
    piece!("notch_empty"),
    piece!("label"),
    piece!("pick"),
    piece!("key"),
    piece!("key_on"),
    piece!("slot"),
    piece!("slot_on"),
    piece!("stick"),
];
