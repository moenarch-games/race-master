//! What there is to build with, sorted by what the pieces themselves say of their roads. A piece
//! the kit gains is here without further ado, in the group its shape belongs to.

use race_master_sim::edit::mirrored;
use race_master_sim::piece::{Join, PIECES, Piece, Role};
use std::sync::LazyLock;

pub struct Group {
    pub name: &'static str,
    /// Numbers of pieces. Of two that mirror each other only the right one is here.
    pub pieces: Vec<u8>,
}

/// What a piece is called: its name in the kit, as people read it.
pub fn title(piece: &Piece) -> String {
    let (stem, side) = match (piece.id.strip_suffix("-l"), piece.id.strip_suffix("-r")) {
        (Some(stem), _) => (stem, ", left"),
        (_, Some(stem)) => (stem, ", right"),
        _ => (piece.id.as_str(), ""),
    };
    format!("{}{side}", short(stem))
}

/// The same without the side.
pub fn short(id: &str) -> String {
    let stem = id
        .strip_suffix("-l")
        .or(id.strip_suffix("-r"))
        .unwrap_or(id);
    let words = stem.replace('-', " ");
    let mut letters = words.chars();
    let first = letters.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

/// What is written on a piece's tile: its name, and by how many levels it leads up or down. Pictures of
/// a level bend and a climbing one are alike; what the number says is left out of the name.
pub fn label(piece: u8) -> (String, Option<String>) {
    let piece = &PIECES[usize::from(piece)];
    let levels = piece.exit[1];
    let name = short(&piece.id);
    if levels == 0 {
        return (name, None);
    }
    let name = name
        .split(' ')
        .filter(|word| !["up", "down"].contains(word));
    let sign = if levels > 0 { "+" } else { "−" };
    (
        name.collect::<Vec<&str>>().join(" "),
        Some(format!("{sign}{}", levels.abs())),
    )
}

fn group(piece: &Piece) -> &'static str {
    let lowest_up = piece.frames.iter().map(|f| f.up.1).fold(1.0, f32::min);
    let heights = piece.frames.iter().map(|f| f.at.1.abs());
    let whole = piece.deck.len() == 1;
    let level = piece.enters == Join::Flat && piece.leaves == Join::Flat;
    if piece.role != Role::Road {
        "Start, checkpoint, finish"
    } else if !whole {
        "Jumps"
    } else if lowest_up < 0.3 {
        "Walls and loops"
    } else if piece.turn != 0 || piece.exit[0] != 0 {
        "Bends"
    } else if !level || heights.fold(0.0, f32::max) > 1.0 {
        "Up and down"
    } else {
        "Straights"
    }
}

/// All of it, each group in the order of the pieces' numbers.
pub static GROUPS: LazyLock<Vec<Group>> = LazyLock::new(|| {
    let names = [
        "Straights",
        "Bends",
        "Start, checkpoint, finish",
        "Up and down",
        "Walls and loops",
        "Jumps",
    ];
    let shown = |number: &u8| {
        let left = PIECES[usize::from(*number)].id.ends_with("-l");
        !(left && mirrored(*number).is_some())
    };
    let groups = names.map(|name| Group {
        name,
        pieces: (0..PIECES.len() as u8)
            .filter(shown)
            .filter(|&number| group(&PIECES[usize::from(number)]) == name)
            .collect(),
    });
    groups.into_iter().collect()
});

/// The groups in two rows of about the same length.
pub fn rows() -> [&'static [Group]; 2] {
    let all: usize = GROUPS.iter().map(|group| group.pieces.len()).sum();
    let mut count = 0;
    let half = GROUPS.iter().take_while(|group| {
        count += group.pieces.len();
        count <= all.div_ceil(2) + 1
    });
    let (above, below) = GROUPS.split_at(half.count());
    [above, below]
}

/// The piece the palette shows for `piece`: itself, or the right one of the two.
pub fn shown(piece: u8) -> u8 {
    let left = PIECES[usize::from(piece)].id.ends_with("-l");
    mirrored(piece).filter(|_| left).unwrap_or(piece)
}

/// Another piece `right` places on and `down` rows on from `piece`.
pub fn beside(piece: u8, right: i32, down: i32) -> u8 {
    let rows = rows().map(|row| {
        let pieces = row.iter().flat_map(|group| &group.pieces);
        pieces.copied().collect::<Vec<u8>>()
    });
    let piece = shown(piece);
    if down != 0 {
        let row = usize::from(rows[1].contains(&piece));
        let at = rows[row].iter().position(|&p| p == piece).unwrap_or(0);
        let other = &rows[1 - row];
        return other[(at * other.len() / rows[row].len()).min(other.len() - 1)];
    }
    let all = rows.concat();
    let at = all.iter().position(|&p| p == piece).unwrap_or(0) as i32;
    all[(at + right).rem_euclid(all.len() as i32) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_can_be_taken() {
        let mut shown: Vec<u8> = GROUPS.iter().flat_map(|g| g.pieces.clone()).collect();
        let lefts: Vec<u8> = shown.iter().filter_map(|&p| mirrored(p)).collect();
        shown.extend(lefts);
        shown.sort_unstable();
        assert_eq!(shown, (0..PIECES.len() as u8).collect::<Vec<u8>>());
        assert!(GROUPS.iter().all(|group| !group.pieces.is_empty()));
        let of = |id: &str| {
            let number = Piece::number(id).unwrap();
            let group = GROUPS.iter().find(|g| g.pieces.contains(&number));
            group.unwrap().name
        };
        let wanted = [
            ("straight", "Straights"),
            ("chicane-r", "Straights"),
            ("bank-2-r", "Bends"),
            ("ess-r", "Bends"),
            ("loop-r", "Walls and loops"),
            ("wall-r", "Walls and loops"),
            ("climb-in", "Up and down"),
            ("hump", "Up and down"),
            ("jump-1", "Jumps"),
            ("drop", "Jumps"),
            ("gate", "Start, checkpoint, finish"),
        ];
        assert_eq!(wanted.map(|(id, _)| of(id)), wanted.map(|(_, group)| group));
    }

    #[test]
    fn arrows_reach_every_piece() {
        let first = GROUPS[0].pieces[0];
        let count: usize = GROUPS.iter().map(|g| g.pieces.len()).sum();
        let mut at = first;
        for _ in 0..count {
            at = beside(at, 1, 0);
        }
        assert_eq!(at, first);
        assert_ne!(beside(first, 0, 1), first);
        assert_eq!(title(&PIECES[usize::from(first)]), "Straight");
        assert_eq!(short("wall-bend-l"), "Wall bend");
    }

    #[test]
    fn no_two_tiles_say_the_same() {
        let labels = GROUPS.iter().flat_map(|group| &group.pieces);
        let labels: Vec<_> = labels.map(|&piece| label(piece)).collect();
        for (i, label) in labels.iter().enumerate() {
            assert!(!labels[..i].contains(label), "{label:?}");
        }
        let down = Piece::number("bend-down-2-r").unwrap();
        assert_eq!(label(down), ("Bend 2".to_owned(), Some("−1".to_owned())));
    }
}
