//! What is written while somebody builds: the palette and the tools below, the track's name and
//! state above, how the drivers fared beside it, and words at places in the world. And the list of
//! the player's own tracks in the menu.

use super::{
    AHEAD, BEHIND, Button, FADED, Hud, INK, LIT, MEDAL_NAMES, PANEL, RAISED, Shown, Side, accent,
    faint,
};
use crate::build::{Builder, Hand, Kind};
use crate::camera::View;
use crate::controls;
use crate::palette::{self, Group};
use crate::pictures;
use crate::prepare::LEVEL_NAMES;
use race_master_sim::biome::BIOMES;
use race_master_sim::medals::{Medals, Reference};
use race_master_sim::piece::PIECES;
use race_master_sim::replay::clock;
use race_master_sim::surface::Surface;
use race_master_sim::track::{PROPS, Side as Lies};
use render_engine::glam::{Vec2, Vec4};

/// A track being built, for the HUD.
pub struct Building<'a> {
    pub builder: &'a Builder,
    pub view: &'a View,
    /// The builder's best time on the track as it is.
    pub own: Option<u32>,
    /// The palette shows what stands around a track.
    pub around: bool,
}

/// A track of the player's in the list.
#[derive(Clone, Debug)]
pub struct OwnRow {
    pub id: u64,
    pub name: String,
    pub pieces: usize,
    pub best: Option<(u32, usize)>,
    pub driven: bool,
}

/// So many of them are on one page.
pub const ROWS: usize = 8;

impl Hud {
    pub(super) fn building(&mut self, shown: &Shown, building: &Building, size: Vec2) {
        self.notes(building, size);
        self.state(shown, building);
        self.verdict(building, size);
        let top = self.palette(shown, building, size);
        self.tools(shown, building, size, top);
        self.beside(shown, size);
    }

    /// The words that stand in the world.
    fn notes(&mut self, building: &Building, size: Vec2) {
        let s = self.scale;
        let mut placed: Vec<(Vec2, Vec2)> = Vec::new();
        for note in building.builder.notes() {
            let Some(at) = building.view.project(note.at, size) else {
                continue;
            };
            let wide = self.wide(&note.text, 15.0) + 22.0 * s;
            let panel = Vec2::new(wide, 28.0 * s);
            let low = Vec2::splat(8.0 * s) + panel / 2.0;
            let high = (size - Vec2::new(8.0, 200.0) * s - panel / 2.0).max(low);
            if at.cmplt(-panel).any() || at.cmpgt(size + panel).any() {
                continue;
            }
            let mut at = at.clamp(low, high).round();
            // One that would hide another goes below it.
            for _ in 0..placed.len() {
                let hides = |&&(other, size): &&(Vec2, Vec2)| {
                    (at - other).abs().cmplt((panel + size) / 2.0).all()
                };
                let Some(&(other, _)) = placed.iter().find(hides) else {
                    break;
                };
                at.y = other.y + panel.y + 3.0 * s;
            }
            placed.push((at, panel));
            let color = match note.kind {
                Kind::Bad => BEHIND,
                Kind::Good => AHEAD,
                Kind::Plain => accent(),
            };
            self.rect(at - panel / 2.0, panel, 5.0, faint(PANEL, 1.2));
            let edge = Vec2::new(4.0 * s, panel.y);
            self.rect(at - panel / 2.0, edge, 2.0, color);
            self.text(
                &note.text,
                at + Vec2::new(2.0 * s, 0.0),
                15.0,
                INK,
                Side::Middle,
            );
        }
    }

    fn state(&mut self, shown: &Shown, building: &Building) {
        let s = self.scale;
        let builder = building.builder;
        let track = builder.track();
        let length: f32 = track.parts.iter().map(|part| part.piece().length).sum();
        let count = track.parts.len();
        let pieces = if count == 1 { "piece" } else { "pieces" };
        let note = format!("{count} {pieces}, {length:.0} m");
        let told = builder.told();
        let (state, color) = if builder.course.is_some() {
            ("Ready to drive".to_owned(), AHEAD)
        } else if let Some(&fault) = told.first() {
            let more = told.len() - 1;
            let text = builder.explain(fault);
            let text = if more > 0 {
                format!("{text} (and {more} more)")
            } else {
                text
            };
            (text, BEHIND)
        } else {
            ("Not finished yet: it needs a finish".to_owned(), accent())
        };
        let name = shown.naming.map(|(_, typed)| format!("{typed}_"));
        let naming = name.is_some();
        let name = name.unwrap_or_else(|| builder.name.clone());
        let at = Vec2::splat(18.0 * s);
        let wide = [(&name, 25.0), (&note, 14.0), (&state, 15.0)]
            .map(|(text, size)| self.wide(text, size))
            .into_iter()
            .fold(220.0 * s, f32::max)
            + 36.0 * s;
        let panel = Vec2::new(wide, 84.0 * s);
        self.rect(at, panel, 6.0, PANEL);
        self.rect(at, Vec2::new(5.0 * s, panel.y), 2.0, accent());
        self.click(at, panel, Button::Panel);
        let line = |y: f32| at + Vec2::new(18.0, y) * s;
        let ink = if naming { accent() } else { INK };
        self.text(&name, line(22.0), 25.0, ink, Side::Left);
        self.click(at, Vec2::new(wide, 38.0 * s), Button::Name(builder.id));
        self.text(&note, line(46.0), 14.0, FADED, Side::Left);
        self.text(&state, line(67.0), 15.0, color, Side::Left);
    }

    /// How the drivers fared, and what the medals come to.
    fn verdict(&mut self, building: &Building, size: Vec2) {
        let builder = building.builder;
        if builder.course.is_none() {
            return;
        }
        let s = self.scale;
        let row = 24.0 * s;
        let panel = Vec2::new(252.0 * s, 5.0 * row + 38.0 * s);
        let at = Vec2::new(size.x - panel.x - 18.0 * s, 58.0 * s);
        self.rect(at, panel, 6.0, PANEL);
        self.click(at, panel, Button::Panel);
        let (left, right) = (at.x + 18.0 * s, at.x + panel.x - 16.0 * s);
        let mut y = at.y + 8.0 * s + row / 2.0;
        let runs = builder
            .trial
            .as_ref()
            .map_or(&[][..], |trial| &trial.drivers);
        let busy = builder.trial.as_ref().map(|trial| trial.share());
        for skill in 0..3 {
            let medal = skill + 1;
            self.medal(Vec2::new(left, y), 6.0, medal);
            let name = format!("{} driver", MEDAL_NAMES[medal]);
            self.text(&name, Vec2::new(left + 16.0 * s, y), 15.0, INK, Side::Left);
            let (text, color) = match runs.get(skill) {
                Some(Ok(run)) => (clock(run.time), INK),
                Some(Err(_)) => ("falls".to_owned(), BEHIND),
                None if runs.len() == skill && busy.is_some() => ("drives…".to_owned(), FADED),
                None => ("–".to_owned(), FADED),
            };
            self.text(&text, Vec2::new(right, y), 16.0, color, Side::Right);
            y += row;
        }
        let own = building.own.map_or("–:––.––".to_owned(), clock);
        let edge = left - 6.0 * s;
        self.text("Your best", Vec2::new(edge, y), 15.0, accent(), Side::Left);
        self.text(&own, Vec2::new(right, y), 16.0, INK, Side::Right);
        y += row;
        let medals = builder.medals(building.own);
        let done = builder.trial.as_ref().is_some_and(|trial| trial.done());
        let (first, second) = said(medals, done);
        self.text(first, Vec2::new(edge, y), 14.0, FADED, Side::Left);
        self.text(
            second,
            Vec2::new(edge, y + 18.0 * s),
            14.0,
            FADED,
            Side::Left,
        );
    }

    /// The pieces; the upper edge of their panel.
    fn palette(&mut self, shown: &Shown, building: &Building, size: Vec2) -> f32 {
        let s = self.scale;
        let gap = 14.0 * s;
        let room = size.x - 24.0 * s;
        let rows = palette::rows();
        let count = |row: &[Group]| row.iter().map(|group| group.pieces.len()).sum::<usize>();
        let most = rows.iter().map(|row| count(row)).max().unwrap_or(1) as f32;
        let gaps = gap * 3.0;
        let tab = 74.0 * s;
        let wide = ((room - gaps - tab - 24.0 * s) / most).min(68.0 * s);
        let tile = Vec2::new(wide, wide * 0.66 + 15.0 * s);
        let line = tile.y + 17.0 * s;
        let panel = Vec2::new(room, 2.0 * line + 12.0 * s);
        let at = Vec2::new(12.0 * s, size.y - panel.y - 10.0 * s);
        self.rect(at, panel, 8.0, PANEL);
        self.click(at, panel, Button::Panel);
        for (i, (label, around)) in [("Road", false), ("Around", true)].into_iter().enumerate() {
            let place = at + Vec2::new(8.0 * s, 10.0 * s + i as f32 * 36.0 * s);
            let button = Vec2::new(tab - 10.0 * s, 32.0 * s);
            let on = building.around == around;
            self.push(
                label,
                place,
                button,
                on,
                shown.pointer,
                Button::Around(around),
            );
        }
        let from = at + Vec2::new(tab + 10.0 * s, 0.0);
        if building.around {
            let tile = tile * 1.12;
            self.text(
                "WHAT STANDS AROUND IT",
                from + Vec2::new(0.0, 11.0 * s),
                10.5,
                FADED,
                Side::Left,
            );
            for (i, prop) in PROPS.iter().enumerate() {
                let place = from + Vec2::new(i as f32 * tile.x, 20.0 * s);
                let on = building.builder.hand == Hand::Thing(i as u8);
                let picture = (PIECES.len() + i) as u32;
                let button = Button::Thing(i as u8);
                self.tile(shown, (place, tile), prop.name, picture, on, button);
            }
            let from = from + Vec2::new(PROPS.len() as f32 * tile.x + 2.0 * gap, 0.0);
            let label = from + Vec2::new(0.0, 11.0 * s);
            self.text("THE LAND IT LIES IN", label, 10.5, FADED, Side::Left);
            for (i, biome) in BIOMES.into_iter().enumerate() {
                let place = from + Vec2::new(0.0, (20.0 + i as f32 * 34.0) * s);
                let button = Vec2::new(150.0, 30.0) * s;
                let on = building.builder.track().lies() == biome;
                let press = Button::Land(biome);
                self.push(biome.name(), place, button, on, shown.pointer, press);
            }
            return at.y;
        }
        let (_, _, left) = building.builder.set();
        let held = match (&building.builder.chosen[..], &building.builder.hand) {
            (&[one], _) => Some(building.builder.track().parts[one].piece),
            ([], &Hand::Piece(piece)) => Some(piece),
            _ => None,
        };
        for (i, row) in rows.into_iter().enumerate() {
            let mut x = from.x;
            let y = at.y + 4.0 * s + i as f32 * line;
            for group in row {
                let label = Vec2::new(x + 2.0 * s, y + 7.0 * s);
                self.text(&group.name.to_uppercase(), label, 10.5, FADED, Side::Left);
                for &piece in &group.pieces {
                    let other = race_master_sim::edit::mirrored(piece).filter(|_| left);
                    let picture = other.unwrap_or(piece);
                    let on = held.is_some_and(|held| palette::shown(held) == piece);
                    let place = Vec2::new(x, y + 15.0 * s);
                    let (name, climb) = palette::label(piece);
                    let button = Button::Tile(piece);
                    self.tile(shown, (place, tile), &name, u32::from(picture), on, button);
                    if let Some(climb) = climb {
                        let at = place + Vec2::new(tile.x - 7.0 * s, 9.0 * s);
                        self.text(&climb, at, 10.5, accent(), Side::Right);
                    }
                    x += tile.x;
                }
                x += gap;
            }
        }
        at.y
    }

    fn tile(
        &mut self,
        shown: &Shown,
        (at, size): (Vec2, Vec2),
        name: &str,
        picture: u32,
        on: bool,
        button: Button,
    ) {
        let s = self.scale;
        let inner = size - 3.0 * s;
        let over = shown.pointer.cmpge(at).all() && shown.pointer.cmplt(at + inner).all();
        let back = if on || over { LIT } else { faint(RAISED, 0.75) };
        self.rect(at, inner, 5.0, back);
        if on {
            let edge = Vec2::new(inner.x, 3.0 * s);
            self.rect(at + Vec2::new(0.0, inner.y - edge.y), edge, 1.0, accent());
        }
        let wide = inner.x - 6.0 * s;
        let high = wide * pictures::HEIGHT as f32 / pictures::WIDTH as f32;
        self.items.push(crate::ui::Item::Picture {
            position: (at + Vec2::new(3.0, 2.0) * s).round(),
            size: Vec2::new(wide, high).round(),
            index: picture,
            alpha: 1.0,
        });
        let color = if on { accent() } else { INK };
        // A long name is written smaller.
        let mut letters = 11.0;
        while letters > 8.0 && self.wide(name, letters) > inner.x - 2.0 * s {
            letters -= 0.5;
        }
        let label = Vec2::new(at.x + inner.x / 2.0, at.y + inner.y - 9.0 * s);
        self.text(name, label, letters, color, Side::Middle);
        self.click(at, inner, button);
    }

    /// The tools, with their keys: those for the hand, or those for what is chosen.
    fn tools(&mut self, shown: &Shown, building: &Building, size: Vec2, top: f32) {
        let s = self.scale;
        let builder = building.builder;
        let (surface, rails, left) = builder.set();
        let some = !builder.chosen.is_empty() || builder.prop.is_some();
        let (undo, redo) = builder.draft.history();
        let level = format!("Level {}", builder.level);
        let stretch = if builder.stretch.is_some() {
            "Laying…".to_owned()
        } else {
            "By machine".to_owned()
        };
        let act = Button::Action;
        let loose = surface != Surface::Tarmac;
        let surface = match surface {
            Surface::Tarmac => "Tarmac",
            Surface::Dirt => "Dirt",
            Surface::Ice => "Ice",
        };
        let (side, left) = match builder.pad() {
            Some(Lies::Middle) => ("Pad middle", false),
            Some(Lies::Left) => ("Pad left", true),
            Some(Lies::Right) => ("Pad right", true),
            None if left => ("Left", true),
            None => ("Right", false),
        };
        let mut row: Vec<(String, bool, Button)> = vec![
            (surface.to_owned(), loose, act(controls::SURFACE)),
            ("Rails".to_owned(), rails, act(controls::RAILS)),
            (side.to_owned(), left, act(controls::MIRROR)),
        ];
        let plain = |label: &str, action| (label.to_owned(), false, act(action));
        if some {
            row.extend([
                plain("Turn", controls::TURN_RIGHT),
                plain("Up", controls::RAISE),
                plain("Down", controls::LOWER),
                plain("Move", controls::MOVE),
                plain("Copy", controls::COPY),
                plain("Take out", controls::REMOVE),
                plain("and close", controls::UNLAY),
                plain("Drive here", controls::HERE),
                plain("Let go", controls::MENU),
            ]);
        } else {
            row.extend([
                plain("Turn", controls::TURN_RIGHT),
                plain(&level, controls::RAISE),
                plain("Lower", controls::LOWER),
                (stretch, builder.stretch.is_some(), act(controls::STRETCH)),
            ]);
            let hard = LEVEL_NAMES[usize::from(builder.hardness)].to_owned();
            row.push((hard, false, Button::Harder));
            row.push(plain("Last off", controls::UNLAY));
        }
        row.extend([
            (format!("Undo {undo}"), false, act(controls::UNDO)),
            (format!("Redo {redo}"), false, act(controls::REDO)),
            plain("Above", controls::ABOVE),
            plain("Side", controls::SIDE),
            plain("To the end", controls::TO_END),
        ]);
        let key = |button: &Button| match button {
            Button::Action(action) => shown.controls.name_of(action),
            _ => String::new(),
        };
        let (letters, small, gap) = (13.5, 11.5, 5.0 * s);
        let width = |hud: &Self, label: &str, key: &str| {
            let key = if key.is_empty() {
                0.0
            } else {
                hud.wide(key, small) + 13.0 * s
            };
            hud.wide(label, letters) + key + 16.0 * s
        };
        let keyed: Vec<_> = row
            .into_iter()
            .map(|(label, on, button)| {
                let key = key(&button);
                let wide = width(self, &label, &key);
                (key, label, on, button, wide)
            })
            .collect();
        let whole: f32 = keyed.iter().map(|(.., wide)| wide + gap).sum();
        // Everything stays in the picture, on a narrow one a little smaller.
        let fit = ((size.x - 12.0 * s) / whole).min(1.0);
        let (s, gap) = (s * fit, gap * fit);
        let (letters, small, high) = (letters * fit, small * fit, 27.0 * s);
        let mut x = (size.x - whole * fit) / 2.0;
        let y = top - high - 8.0 * s;
        for (key, label, on, button, wide) in keyed {
            let button_size = Vec2::new(wide * fit, high);
            let at = Vec2::new(x, y);
            let over = shown.pointer.cmpge(at).all() && shown.pointer.cmplt(at + button_size).all();
            self.rect(
                at,
                button_size,
                5.0,
                if over { LIT } else { faint(PANEL, 1.15) },
            );
            let mut left = x + 8.0 * s;
            if !key.is_empty() {
                let cap = Vec2::new(self.wide(&key, small) + 8.0 * s, 18.0 * s);
                let place = Vec2::new(left, y + (high - cap.y) / 2.0);
                self.rect(place, cap, 3.0, faint(INK, 0.9));
                let dark = Vec4::new(0.01, 0.015, 0.02, 1.0);
                self.text(&key, place + cap / 2.0, small, dark, Side::Middle);
                left += cap.x + 5.0 * s;
            }
            let color = if on { accent() } else { INK };
            self.text(
                &label,
                Vec2::new(left, y + high / 2.0),
                letters,
                color,
                Side::Left,
            );
            self.click(at, button_size, button);
            x += button_size.x + gap;
        }
    }

    /// The buttons above on the right.
    fn beside(&mut self, shown: &Shown, size: Vec2) {
        let s = self.scale;
        let mut x = size.x - 18.0 * s;
        let drive = format!("Drive  ({})", shown.controls.name_of(controls::BUILD));
        for (label, wide, on, button) in [
            ("Menu", 80.0, false, Button::Menu),
            ("Share", 80.0, false, Button::Share),
            (&drive, 116.0, true, Button::Drive),
        ] {
            let button_size = Vec2::new(wide * s, 32.0 * s);
            x -= button_size.x;
            let at = Vec2::new(x, 18.0 * s);
            self.push(label, at, button_size, on, shown.pointer, button);
            x -= 6.0 * s;
        }
    }

    /// The list of the player's own tracks.
    pub(super) fn own_tracks(&mut self, shown: &Shown, (left, right): (f32, f32), top: f32) {
        let s = self.scale;
        let pointer = shown.pointer;
        let button = Vec2::new((right - left - 24.0 * s) / 4.0, 36.0 * s);
        for (i, (label, what)) in [
            ("New track", Button::New),
            ("Build on this one", Button::Change),
            ("Open a file", Button::OpenFile),
            ("Open a link or text", Button::OpenText),
        ]
        .into_iter()
        .enumerate()
        {
            let at = Vec2::new(left + i as f32 * (button.x + 8.0 * s), top);
            self.push(label, at, button, i == 0, pointer, what);
        }
        let mut y = top + 54.0 * s;
        if shown.own.is_empty() {
            let line = "Tracks you build are kept here.";
            self.text(line, Vec2::new(left, y + 16.0 * s), 16.0, FADED, Side::Left);
        }
        let high = 40.0 * s;
        for row in shown.own.iter().skip(shown.page * ROWS).take(ROWS) {
            let at = Vec2::new(left, y);
            let size = Vec2::new(right - left, high);
            let over = pointer.cmpge(at).all() && pointer.cmplt(at + size).all();
            self.rect(at, size, 6.0, if over { LIT } else { RAISED });
            if row.driven {
                self.rect(at, Vec2::new(4.0 * s, high), 2.0, accent());
            }
            self.click(at, size, Button::Own(row.id));
            let middle = y + high / 2.0;
            let naming = shown.naming.filter(|(id, _)| *id == row.id);
            let name = naming.map_or(row.name.clone(), |(_, typed)| format!("{typed}_"));
            let color = if naming.is_some() { accent() } else { INK };
            let mut letters = 17.0;
            while letters > 10.0 && self.wide(&name, letters) > 212.0 * s {
                letters -= 1.0;
            }
            let x = left + 16.0 * s;
            self.text(&name, Vec2::new(x, middle), letters, color, Side::Left);
            let pieces = format!("{} pcs", row.pieces);
            let x = left + 282.0 * s;
            self.text(&pieces, Vec2::new(x, middle), 13.0, FADED, Side::Right);
            let (time, medal) = row
                .best
                .map_or(("–".to_owned(), 0), |(time, medal)| (clock(time), medal));
            let x = left + 354.0 * s;
            self.text(&time, Vec2::new(x, middle), 15.0, INK, Side::Right);
            self.medal(Vec2::new(left + 370.0 * s, middle), 7.0, medal);
            let sure = shown.doomed == Some(row.id);
            let delete = if sure { "Sure?" } else { "Delete" };
            let mut x = right - 6.0 * s;
            for (label, wide, what) in [
                (delete, 54.0, Button::Delete(row.id)),
                ("Double", 54.0, Button::Double(row.id)),
                ("Name", 48.0, Button::Name(row.id)),
                ("File", 40.0, Button::File(row.id)),
                ("Link", 42.0, Button::Link(row.id)),
                ("Build", 50.0, Button::Build(row.id)),
            ] {
                let size = Vec2::new(wide * s, 28.0 * s);
                x -= size.x;
                let place = Vec2::new(x, middle - size.y / 2.0);
                let over = pointer.cmpge(place).all() && pointer.cmplt(place + size).all();
                self.rect(place, size, 4.0, if over { FADED } else { LIT });
                let color = if sure && label == delete { BEHIND } else { INK };
                self.text(label, place + size / 2.0, 13.0, color, Side::Middle);
                self.click(place, size, what);
                x -= 4.0 * s;
            }
            y += high + 5.0 * s;
        }
        let bottom = top + 54.0 * s + ROWS as f32 * 45.0 * s;
        let pages = shown.own.len().div_ceil(ROWS);
        if pages > 1 {
            let size = Vec2::new(80.0 * s, 28.0 * s);
            for (label, place, by) in [("Before", 0.0, -1), ("More", 170.0, 1)] {
                let at = Vec2::new(left + place * s, bottom);
                self.push(label, at, size, false, pointer, Button::Page(by));
            }
            let at = Vec2::new(left + 125.0 * s, bottom + size.y / 2.0);
            let text = format!("{} of {pages}", shown.page + 1);
            self.text(&text, at, 14.0, FADED, Side::Middle);
        }
        let hint = "A click drives a track. A link carries the whole track and your best run.";
        let at = Vec2::new(right, bottom + 14.0 * s);
        self.text(hint, at, 14.0, FADED, Side::Right);
    }
}

/// Where the medal times come from, in two lines.
fn said(medals: Option<Medals>, done: bool) -> (&'static str, &'static str) {
    match medals.map(|medals| medals.from) {
        Some(Reference::Drivers) => ("Their times are the medals.", "It is ready to be sent."),
        Some(Reference::Driver(_)) => (
            "The fastest who came through",
            "sets gold. Ready to be sent.",
        ),
        Some(Reference::Builder) => ("Your time sets gold:", "it is ready to be sent."),
        None if done => (
            "No driver comes through. Drive it",
            "yourself: your time sets gold.",
        ),
        None => ("The drivers try it,", "and set the medal times."),
    }
}
