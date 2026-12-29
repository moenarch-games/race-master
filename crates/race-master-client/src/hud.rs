//! The HUD: the clock and the splits, the times to beat, the speed, what the finish came to, and
//! the menu with the tracks, the options and the keys. It is laid out anew every frame.

mod build;

pub use build::{Building, OwnRow, ROWS};

use crate::controls::{self, Controls};
use crate::models;
use crate::prepare::LEVEL_NAMES;
use crate::settings::{Setting, Settings};
use crate::telling::Why;
use crate::ui::{self, CAP_HEIGHT, Item, advance};
use race_master_sim::biome::Biome;
use race_master_sim::replay::clock;
use render_engine::glam::{Vec2, Vec3, Vec4};

/// What a click does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Nothing: the panel only keeps the click from what is behind it.
    Panel,
    Action(&'static str),
    /// A track of the series.
    Series(usize),
    /// The track of the day.
    Day,
    /// Any track of a level.
    Any(u8),
    /// Type a seed.
    Seed,
    Tab(Tab),
    /// Walk a setting down or up.
    Option(Setting, i64),
    /// Whether every tour is open from the start.
    Open,
    /// Send the best run here to somebody who is to beat it.
    Challenge,
    /// The car's paint, one further.
    Paint,
    /// Press a key for the action of this number.
    Bind(usize),
    DefaultKeys,
    /// To the car, the menu, and the link of the track that is being built.
    Drive,
    Menu,
    Share,
    /// A piece of the palette, and a thing that stands around a track.
    Tile(u8),
    Thing(u8),
    /// The palette with the road's pieces, or with what stands around it.
    Around(bool),
    /// How hard the generator's stretches are.
    Harder,
    /// Lays the track in another land.
    Land(Biome),
    New,
    /// Build on the track that is driven.
    Change,
    OpenFile,
    OpenText,
    /// Drive, build on, send, save, name, double and delete one of the player's tracks.
    Own(u64),
    Build(u64),
    Link(u64),
    File(u64),
    Name(u64),
    Double(u64),
    Delete(u64),
    /// Leaf through them.
    Page(i32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Tracks,
    Build,
    Options,
}

#[derive(Clone, Copy, Debug)]
struct Region {
    from: Vec2,
    to: Vec2,
    button: Button,
}

/// A track of the series in the list.
#[derive(Clone, Debug)]
pub struct Row<'a> {
    pub index: usize,
    pub name: &'a str,
    /// The player's time and the next one to beat.
    pub line: String,
    pub medal: usize,
    pub driven: bool,
}

/// A tour with its tracks.
#[derive(Clone, Debug)]
pub struct TourRow<'a> {
    pub name: &'a str,
    pub line: String,
    /// For all of its tracks together.
    pub medal: usize,
    pub open: bool,
    pub tracks: Vec<Row<'a>>,
}

/// The track of the day, and what is counted beside the tours.
#[derive(Clone, Debug)]
pub struct Today {
    pub name: String,
    pub line: String,
    pub medal: usize,
    pub driven: bool,
    /// On so many days there was a medal.
    pub days: usize,
    /// Challenges won, and driven.
    pub duels: (usize, usize),
}

pub fn level_name(level: u8) -> &'static str {
    LEVEL_NAMES[usize::from(level)]
}

/// How a checkpoint was passed: its number, the time, and the ticks against the ghost.
#[derive(Clone, Debug)]
pub struct Split {
    pub number: usize,
    pub ticks: u32,
    pub against: Option<i64>,
    /// Where the most of it came from since the checkpoint before.
    pub why: Option<Why>,
}

/// What a finished run came to.
#[derive(Clone, Debug)]
pub struct Result {
    pub ticks: u32,
    pub medal: usize,
    /// It is the player's best, by so many ticks if there was one before.
    pub best: Option<Option<u32>>,
    pub splits: Vec<Split>,
    /// Whom it is compared with, and the place of the whole track where the most time went.
    pub most: Option<(String, Why)>,
    /// What it means for the challenge, the tour or the day, and whether that is something won.
    pub news: Vec<(String, bool)>,
}

/// How far it is with the time over gold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// The pilot still learns the track.
    Learning,
    Time(u32),
    /// Nothing sure was found under gold.
    None,
}

pub struct Shown<'a> {
    pub name: &'a str,
    pub note: &'a str,
    /// Getting ready, this far.
    pub preparing: Option<f32>,
    pub ticks: u32,
    pub started: bool,
    pub split: Option<(Split, f32)>,
    pub checkpoints: (usize, usize),
    /// m/s.
    pub speed: f32,
    /// How far along the track, 0 to 1, and the ghosts.
    pub progress: f32,
    pub ghosts: &'a [(Vec3, f32)],
    /// The medal times from bronze to gold.
    pub medals: Option<[u32; 3]>,
    /// The time over gold, for whoever has gold.
    pub pilot: Option<Goal>,
    pub best: Option<u32>,
    pub rival: &'a str,
    pub result: Option<&'a Result>,
    pub notice: Option<(&'a str, f32)>,
    pub menu: Option<Tab>,
    pub tours: &'a [TourRow<'a>],
    pub today: Option<&'a Today>,
    pub typed: Option<&'a str>,
    pub paint: &'a str,
    pub binding: Option<usize>,
    pub pointer: Vec2,
    pub controls: &'a Controls,
    pub settings: &'a Settings,
    /// Somebody builds instead of driving.
    pub building: Option<Building<'a>>,
    /// The player's own tracks, and which page of them.
    pub own: &'a [OwnRow],
    pub page: usize,
    /// The one that gets another name, as far as it is typed.
    pub naming: Option<(u64, &'a str)>,
    /// The one that a second click deletes.
    pub doomed: Option<u64>,
    /// The track that is driven is one of them.
    pub on_own: bool,
}

#[derive(Default)]
pub struct Hud {
    split: bool,
    items: Vec<Item>,
    regions: Vec<Region>,
    scale: f32,
}

const INK: Vec4 = Vec4::new(0.94, 0.95, 0.94, 1.0);
const FADED: Vec4 = Vec4::new(0.42, 0.47, 0.48, 1.0);
const PANEL: Vec4 = Vec4::new(0.006, 0.013, 0.018, 0.72);
const RAISED: Vec4 = Vec4::new(0.030, 0.052, 0.062, 0.95);
const LIT: Vec4 = Vec4::new(0.075, 0.13, 0.15, 0.98);
const AHEAD: Vec4 = Vec4::new(0.05, 0.62, 0.42, 1.0);
const BEHIND: Vec4 = Vec4::new(0.85, 0.20, 0.06, 1.0);
/// How wide the finish's panel is.
const RESULT: f32 = 600.0;
/// Nothing, bronze, silver, gold, and the pilot's.
const MEDALS: [Vec4; 5] = [
    Vec4::new(0.08, 0.10, 0.11, 1.0),
    Vec4::new(0.46, 0.19, 0.06, 1.0),
    Vec4::new(0.52, 0.58, 0.62, 1.0),
    Vec4::new(0.92, 0.58, 0.07, 1.0),
    Vec4::new(0.03, 0.55, 0.62, 1.0),
];
pub const MEDAL_NAMES: [&str; 5] = ["No medal", "Bronze", "Silver", "Gold", "Pilot"];

fn accent() -> Vec4 {
    models::ORANGE.extend(1.0)
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Middle,
    Right,
}

fn faint(color: Vec4, share: f32) -> Vec4 {
    color * Vec4::new(1.0, 1.0, 1.0, share.clamp(0.0, 1.0))
}

/// Ticks ahead of or behind something, as text.
fn difference(ticks: i64) -> String {
    let sign = if ticks < 0 { "−" } else { "+" };
    let ticks = ticks.unsigned_abs();
    format!("{sign}{}.{:02}", ticks / 100, ticks % 100)
}

impl Hud {
    pub fn for_display() -> Self {
        #[cfg(target_arch = "wasm32")]
        let split = crate::web::query("seat").is_some();
        #[cfg(not(target_arch = "wasm32"))]
        let split = false;
        Self {
            split,
            ..Self::default()
        }
    }

    /// Whether it is one view of several.
    pub fn seated(&self) -> bool {
        self.split
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Every button and its middle, for the page's checks.
    pub fn buttons(&self) -> impl Iterator<Item = (Button, Vec2)> + '_ {
        let regions = self.regions.iter().filter(|r| r.button != Button::Panel);
        regions.map(|region| (region.button, (region.from + region.to) / 2.0))
    }

    /// The button under `at`, topmost first.
    pub fn button(&self, at: Vec2) -> Option<Button> {
        let hit = |r: &&Region| at.cmpge(r.from).all() && at.cmplt(r.to).all();
        self.regions.iter().rev().find(hit).map(|r| r.button)
    }

    fn rect(&mut self, at: Vec2, size: Vec2, radius: f32, color: Vec4) {
        self.items.push(Item::Rect {
            position: at,
            size,
            radius: radius * self.scale,
            color,
        });
    }

    fn wide(&self, text: &str, size: f32) -> f32 {
        advance(text, (size * self.scale).round())
    }

    /// `text` with its capitals centred on `at.y`.
    fn text(&mut self, text: &str, at: Vec2, size: f32, color: Vec4, side: Side) {
        let shift = match side {
            Side::Left => 0.0,
            Side::Middle => self.wide(text, size) / 2.0,
            Side::Right => self.wide(text, size),
        };
        let size = (size * self.scale).round();
        let pen = Vec2::new(at.x - shift, at.y + size * CAP_HEIGHT / 2.0).round();
        self.items.extend(ui::glyphs(text, pen, size, color));
    }

    /// A time or a number whose digits do not wander as they change.
    fn digits(&mut self, text: &str, middle: Vec2, size: f32, color: Vec4) {
        let cell = self.wide("0", size) + 0.06 * size * self.scale;
        let width = |c: char| {
            if c.is_ascii_digit() {
                cell
            } else {
                cell * 0.55
            }
        };
        let whole: f32 = text.chars().map(width).sum();
        let mut x = middle.x - whole / 2.0;
        for character in text.chars() {
            let wide = width(character);
            let at = Vec2::new(x + wide / 2.0, middle.y);
            self.text(&character.to_string(), at, size, color, Side::Middle);
            x += wide;
        }
    }

    fn click(&mut self, at: Vec2, size: Vec2, button: Button) {
        self.regions.push(Region {
            from: at,
            to: at + size,
            button,
        });
    }

    fn push(&mut self, label: &str, at: Vec2, size: Vec2, on: bool, pointer: Vec2, button: Button) {
        let over = pointer.cmpge(at).all() && pointer.cmplt(at + size).all();
        self.rect(at, size, 5.0, if over { LIT } else { RAISED });
        let color = if on { accent() } else { INK };
        self.text(label, at + size / 2.0, 15.0, color, Side::Middle);
        self.click(at, size, button);
    }

    fn medal(&mut self, middle: Vec2, radius: f32, medal: usize) {
        let r = radius * self.scale;
        self.rect(middle - r, Vec2::splat(2.0 * r), radius, MEDALS[medal]);
        if medal > 0 {
            let inner = r * 0.62;
            let color = MEDALS[medal] * Vec4::new(0.55, 0.55, 0.55, 1.0);
            self.rect(
                middle - inner,
                Vec2::splat(2.0 * inner),
                radius * 0.62,
                color,
            );
        }
    }

    /// Lays the HUD out in a frame of `size` pixels whose layout pixel is `density` of them.
    pub fn lay_out(&mut self, shown: &Shown, size: Vec2, density: f32) {
        self.items.clear();
        self.regions.clear();
        // The layout is made for 1280×720 and shrinks with the frame, down to what can be read.
        let room = (size.x / density / 1280.0).min(size.y / density / 720.0);
        self.scale = density * room.clamp(0.62, 1.6) * shown.settings.share(Setting::HudSize);
        if let Some(building) = &shown.building {
            self.building(shown, building, size);
        } else {
            self.driving(shown, size);
        }
        if let Some((notice, share)) = shown.notice {
            // The middle belongs to the piece in the hand while somebody builds.
            let high = if shown.building.is_some() { 0.17 } else { 0.30 };
            let at = Vec2::new(size.x / 2.0, size.y * high);
            let wide = self.wide(notice, 19.0) + 40.0 * self.scale;
            let panel = Vec2::new(wide, 40.0 * self.scale);
            self.rect(at - panel / 2.0, panel, 6.0, faint(PANEL, share * 0.9));
            self.text(notice, at, 19.0, faint(INK, share), Side::Middle);
        }
        if let Some(tab) = shown.menu {
            self.menu(shown, tab, size);
        }
    }

    fn driving(&mut self, shown: &Shown, size: Vec2) {
        self.track(shown, size);
        if !self.split {
            self.buttons_beside(shown, size);
        }
        if let Some(share) = shown.preparing {
            self.preparing(share, size);
        } else {
            self.times(shown, size);
            self.clock(shown, size);
            self.speed(shown, size);
            match shown.result {
                Some(result) if shown.menu.is_none() => self.result(shown, result, size),
                None if !shown.started && !self.split => self.hints(shown, size),
                _ => {}
            }
        }
    }

    fn track(&mut self, shown: &Shown, size: Vec2) {
        let s = self.scale;
        let at = Vec2::splat(18.0 * s);
        let mut wide = self.wide(shown.name, 25.0).max(self.wide(shown.note, 14.0)) + 36.0 * s;
        let mut note = shown.note;
        // The finish needs the middle, and a long note would end under it.
        if shown.result.is_some() && at.x + wide > (size.x - RESULT * s) / 2.0 {
            wide = self.wide(shown.name, 25.0) + 36.0 * s;
            note = "";
        }
        let panel = Vec2::new(wide, 60.0 * s);
        self.rect(at, panel, 6.0, PANEL);
        self.rect(at, Vec2::new(5.0 * s, panel.y), 2.0, accent());
        let left = at.x + 18.0 * s;
        let line = |y: f32| Vec2::new(left, at.y + y * s);
        self.text(shown.name, line(22.0), 25.0, INK, Side::Left);
        self.text(note, line(45.0), 14.0, FADED, Side::Left);
    }

    fn buttons_beside(&mut self, shown: &Shown, size: Vec2) {
        let s = self.scale;
        let button = Vec2::new(92.0 * s, 30.0 * s);
        let mut at = Vec2::new(size.x - button.x - 18.0 * s, 18.0 * s);
        for (label, action) in [
            ("Menu", controls::MENU),
            ("Next", controls::NEXT),
            ("Build", controls::BUILD),
        ] {
            self.push(
                label,
                at,
                button,
                false,
                shown.pointer,
                Button::Action(action),
            );
            at.x -= button.x + 6.0 * s;
        }
    }

    fn preparing(&mut self, share: f32, size: Vec2) {
        let s = self.scale;
        let middle = Vec2::new(size.x / 2.0, size.y * 0.84);
        let panel = Vec2::new(430.0 * s, 74.0 * s);
        self.rect(middle - panel / 2.0, panel, 6.0, PANEL);
        let above = middle - Vec2::new(0.0, 14.0 * s);
        let line = "The ghosts are driving the track first";
        self.text(line, above, 18.0, INK, Side::Middle);
        let bar = Vec2::new(380.0 * s, 8.0 * s);
        let at = middle + Vec2::new(-bar.x / 2.0, 12.0 * s);
        self.rect(at, bar, 4.0, RAISED);
        let done = Vec2::new(bar.x * share.clamp(0.02, 1.0), bar.y);
        self.rect(at, done, 4.0, accent());
    }

    /// The times to beat, on the left under the track's name.
    fn times(&mut self, shown: &Shown, size: Vec2) {
        let Some(medals) = shown.medals else {
            return;
        };
        let s = self.scale;
        let at = Vec2::new(18.0 * s, 88.0 * s);
        let row = 25.0 * s;
        let rows = if shown.pilot.is_some() { 6.0 } else { 5.0 };
        let panel = Vec2::new(196.0 * s, rows * row + 14.0 * s);
        self.rect(at, panel, 6.0, PANEL);
        let (left, right) = (at.x + 18.0 * s, at.x + panel.x - 16.0 * s);
        let mut y = at.y + 7.0 * s + row / 2.0;
        if let Some(goal) = shown.pilot {
            let (time, beaten) = match goal {
                Goal::Learning => ("learning".to_owned(), true),
                Goal::Time(time) => (clock(time), shown.best.is_some_and(|best| best <= time)),
                Goal::None => ("none here".to_owned(), true),
            };
            self.medal(Vec2::new(left, y), 6.0, 4);
            let color = if beaten { FADED } else { INK };
            let name = Vec2::new(left + 16.0 * s, y);
            self.text(MEDAL_NAMES[4], name, 15.0, color, Side::Left);
            self.text(&time, Vec2::new(right, y), 16.0, color, Side::Right);
            y += row;
        }
        for medal in (1..=3).rev() {
            let time = medals[medal - 1];
            let beaten = shown.best.is_some_and(|best| best <= time);
            self.medal(Vec2::new(left, y), 6.0, medal);
            let color = if beaten { FADED } else { INK };
            let name = Vec2::new(left + 16.0 * s, y);
            self.text(MEDAL_NAMES[medal], name, 15.0, color, Side::Left);
            self.text(&clock(time), Vec2::new(right, y), 16.0, color, Side::Right);
            y += row;
        }
        let best = shown.best.map_or("–:––.––".to_owned(), clock);
        self.text(
            "Your best",
            Vec2::new(left - 6.0 * s, y),
            15.0,
            accent(),
            Side::Left,
        );
        self.text(&best, Vec2::new(right, y), 16.0, INK, Side::Right);
        y += row;
        let ghost = Vec2::new(left - 6.0 * s, y);
        self.text("Ghost", ghost, 15.0, FADED, Side::Left);
        self.text(shown.rival, Vec2::new(right, y), 14.0, FADED, Side::Right);
        // How far along the track everybody is, at the lower edge.
        let bar = Vec2::new(size.x * 0.36, 4.0 * s);
        let from = Vec2::new((size.x - bar.x) / 2.0, size.y - 24.0 * s);
        self.rect(from, bar, 2.0, PANEL);
        let mut dot = |share: f32, radius: f32, color: Vec4| {
            let at = from + Vec2::new(bar.x * share.clamp(0.0, 1.0), bar.y / 2.0);
            let r = Vec2::splat(radius * s);
            self.rect(at - r, 2.0 * r, radius, color);
        };
        for &(color, share) in shown.ghosts {
            dot(share, 4.5, color.extend(0.9));
        }
        dot(shown.progress, 6.0, INK);
    }

    fn clock(&mut self, shown: &Shown, size: Vec2) {
        if shown.result.is_some() {
            return;
        }
        let s = self.scale;
        let middle = Vec2::new(size.x / 2.0, 46.0 * s);
        let panel = Vec2::new(196.0 * s, 56.0 * s);
        self.rect(middle - panel / 2.0, panel, 6.0, PANEL);
        self.digits(&clock(shown.ticks), middle, 38.0, INK);
        let (passed, all) = shown.checkpoints;
        if all > 0 {
            let gap = 16.0 * s;
            let from = middle.x - gap * (all - 1) as f32 / 2.0;
            for i in 0..all {
                let mark = Vec2::new(10.0 * s, 4.0 * s);
                let at = Vec2::new(from + gap * i as f32, middle.y + 36.0 * s) - mark / 2.0;
                let color = if i < passed { AHEAD } else { faint(INK, 0.5) };
                self.rect(at, mark, 2.0, color);
            }
        }
        if let Some((split, share)) = &shown.split {
            let share = *share;
            let at = Vec2::new(size.x / 2.0, 118.0 * s);
            let panel = Vec2::new(178.0 * s, 62.0 * s);
            self.rect(at - panel / 2.0, panel, 6.0, faint(PANEL, share));
            if let Some(why) = &split.why {
                let line = format!("{}  {}", difference(why.ticks), why.text);
                let below = at + Vec2::new(0.0, 48.0 * s);
                let panel = Vec2::new(self.wide(&line, 16.0) + 28.0 * s, 28.0 * s);
                self.rect(below - panel / 2.0, panel, 5.0, faint(PANEL, share));
                self.text(&line, below, 16.0, faint(INK, share), Side::Middle);
            }
            let up = Vec2::new(0.0, 13.0 * s);
            self.digits(&clock(split.ticks), at - up, 21.0, faint(INK, share));
            if let Some(against) = split.against {
                let color = if against <= 0 { AHEAD } else { BEHIND };
                self.digits(&difference(against), at + up, 23.0, faint(color, share));
            }
        }
    }

    fn speed(&mut self, shown: &Shown, size: Vec2) {
        let s = self.scale;
        let panel = Vec2::new(178.0 * s, 84.0 * s);
        let at = size - panel - 18.0 * s;
        self.rect(at, panel, 6.0, PANEL);
        let kmh = (shown.speed * 3.6).round();
        let middle = at + Vec2::new(72.0 * s, 34.0 * s);
        self.digits(&format!("{kmh:.0}"), middle, 48.0, INK);
        let unit = at + Vec2::new(panel.x - 14.0 * s, 42.0 * s);
        self.text("km/h", unit, 14.0, FADED, Side::Right);
        let bar = Vec2::new(panel.x - 28.0 * s, 6.0 * s);
        let from = at + Vec2::new(14.0 * s, panel.y - 18.0 * s);
        self.rect(from, bar, 3.0, RAISED);
        let share = (kmh / 330.0).clamp(0.0, 1.0);
        self.rect(from, Vec2::new(bar.x * share, bar.y), 3.0, accent());
    }

    /// The keys, as long as the car stands on the start line.
    fn hints(&mut self, shown: &Shown, size: Vec2) {
        let s = self.scale;
        let name = |action| shown.controls.name_of(action);
        let steer = format!("{} {}", name(controls::LEFT), name(controls::RIGHT));
        let row = [
            (name(controls::FASTER), "drive off: the clock starts"),
            (steer, "steer"),
            (name(controls::BRAKE), "brake"),
            (name(controls::RESTART), "start over"),
            (name(controls::BACK), "back to the checkpoint"),
            (name(controls::BUILD), "build"),
        ];
        let width = |hud: &Self, key: &str, what: &str| {
            hud.wide(key, 15.0) + 16.0 * s + 8.0 * s + hud.wide(what, 16.0) + 24.0 * s
        };
        let whole: f32 = row.iter().map(|(key, what)| width(self, key, what)).sum();
        let mut x = (size.x - whole) / 2.0;
        let y = size.y - 62.0 * s;
        let panel = Vec2::new(whole + 8.0 * s, 42.0 * s);
        self.rect(
            Vec2::new(x - 16.0 * s, y - panel.y / 2.0),
            panel,
            6.0,
            PANEL,
        );
        for (key, what) in &row {
            let cap = Vec2::new(self.wide(key, 15.0) + 16.0 * s, 25.0 * s);
            let at = Vec2::new(x, y - cap.y / 2.0);
            self.rect(at, cap, 4.0, INK);
            let dark = Vec4::new(0.01, 0.015, 0.02, 1.0);
            self.text(key, at + cap / 2.0, 15.0, dark, Side::Middle);
            let label = Vec2::new(x + cap.x + 8.0 * s, y);
            self.text(what, label, 16.0, INK, Side::Left);
            x += width(self, key, what);
        }
    }

    fn result(&mut self, shown: &Shown, result: &Result, size: Vec2) {
        let s = self.scale;
        let row = 26.0 * s;
        let most = usize::from(result.most.is_some());
        let news = (result.news.len() + most) as f32 * 24.0 * s;
        let rows = result.splits.len() as f32 * row;
        let panel = Vec2::new(RESULT * s, 254.0 * s + rows + news);
        let at = Vec2::new((size.x - panel.x) / 2.0, 40.0 * s).round();
        self.rect(at, panel, 8.0, Vec4::new(0.006, 0.013, 0.018, 0.95));
        self.click(at, panel, Button::Panel);
        let middle = at.x + panel.x / 2.0;
        self.text(
            "FINISH",
            Vec2::new(middle, at.y + 30.0 * s),
            20.0,
            accent(),
            Side::Middle,
        );
        self.digits(
            &clock(result.ticks),
            Vec2::new(middle, at.y + 76.0 * s),
            58.0,
            INK,
        );
        let y = at.y + 126.0 * s;
        let name = MEDAL_NAMES[result.medal];
        let wide = self.wide(name, 22.0) + 34.0 * s;
        self.medal(
            Vec2::new(middle - wide / 2.0 + 12.0 * s, y),
            12.0,
            result.medal,
        );
        let place = Vec2::new(middle - wide / 2.0 + 34.0 * s, y);
        self.text(name, place, 22.0, INK, Side::Left);
        let line = match result.best {
            Some(Some(by)) => format!("Your best, by {}.{:02} s", by / 100, by % 100),
            Some(None) => "Your first time here".to_owned(),
            None => shown.best.map_or(String::new(), |best| {
                format!("Your best is {}", clock(best))
            }),
        };
        let color = if result.best.is_some() { AHEAD } else { FADED };
        self.text(
            &line,
            Vec2::new(middle, y + 28.0 * s),
            16.0,
            color,
            Side::Middle,
        );
        let mut y = y + 28.0 * s;
        for (line, won) in &result.news {
            y += 24.0 * s;
            let color = if *won { accent() } else { INK };
            self.text(line, Vec2::new(middle, y), 16.0, color, Side::Middle);
        }
        if let Some((whom, why)) = &result.most {
            y += 24.0 * s;
            let (what, color) = if why.ticks < 0 {
                ("won", AHEAD)
            } else {
                ("lost", BEHIND)
            };
            let time = why.ticks.unsigned_abs();
            let (whole, rest) = (time / 100, time % 100);
            let line = format!("Most {what} to {whom}, {whole}.{rest:02} s. {}", why.text);
            let line = line.replace("won to", "won from");
            self.text(&line, Vec2::new(middle, y), 16.0, color, Side::Middle);
        }
        y += 32.0 * s;
        let (left, right) = (at.x + 34.0 * s, at.x + panel.x - 34.0 * s);
        for split in &result.splits {
            let label = if split.number == usize::MAX {
                "Finish".to_owned()
            } else {
                format!("Checkpoint {}", split.number + 1)
            };
            self.text(&label, Vec2::new(left, y), 16.0, FADED, Side::Left);
            if let Some(why) = &split.why {
                let line = format!("{}  {}", difference(why.ticks), why.text);
                let place = Vec2::new(left + 116.0 * s, y);
                self.text(&line, place, 14.0, FADED, Side::Left);
            }
            let time = Vec2::new(right - 82.0 * s, y);
            self.text(&clock(split.ticks), time, 16.0, INK, Side::Right);
            if let Some(against) = split.against {
                let color = if against <= 0 { AHEAD } else { BEHIND };
                let place = Vec2::new(right, y);
                self.text(&difference(against), place, 16.0, color, Side::Right);
            }
            y += row;
        }
        if self.split {
            return;
        }
        let button = Vec2::new(144.0 * s, 34.0 * s);
        let gap = 12.0 * s;
        let from = Vec2::new(middle - button.x * 1.5 - gap, at.y + panel.y - 50.0 * s);
        let label = |what: &str, action| format!("{what}  ({})", shown.controls.name_of(action));
        let again = label("Again", controls::RESTART);
        // From one's own track the way leads back to building it.
        let (what, on) = if shown.on_own {
            ("Build", controls::BUILD)
        } else {
            ("Next", controls::NEXT)
        };
        let next = label(what, on);
        let restart = Button::Action(controls::RESTART);
        self.push(&again, from, button, false, shown.pointer, restart);
        let beside = from + Vec2::new(button.x + gap, 0.0);
        let send = Button::Challenge;
        self.push("Challenge", beside, button, false, shown.pointer, send);
        let beside = beside + Vec2::new(button.x + gap, 0.0);
        let on = Button::Action(on);
        self.push(&next, beside, button, true, shown.pointer, on);
    }

    fn menu(&mut self, shown: &Shown, tab: Tab, size: Vec2) {
        let s = self.scale;
        self.rect(Vec2::ZERO, size, 0.0, Vec4::new(0.0, 0.004, 0.008, 0.5));
        self.click(Vec2::ZERO, size, Button::Action(controls::MENU));
        let panel = Vec2::new(780.0 * s, 560.0 * s);
        let at = ((size - panel) / 2.0).round();
        self.rect(at, panel, 10.0, Vec4::new(0.006, 0.013, 0.018, 0.95));
        self.click(at, panel, Button::Panel);
        let left = at.x + 28.0 * s;
        let right = at.x + panel.x - 28.0 * s;
        let title = crate::NAME.to_uppercase();
        self.text(
            &title,
            Vec2::new(left, at.y + 38.0 * s),
            30.0,
            INK,
            Side::Left,
        );
        let button = Vec2::new(112.0 * s, 32.0 * s);
        let mut x = right - button.x;
        for (label, on, what) in [
            ("Close", false, Button::Action(controls::MENU)),
            ("Options", tab == Tab::Options, Button::Tab(Tab::Options)),
            ("Build", tab == Tab::Build, Button::Tab(Tab::Build)),
            ("Tracks", tab == Tab::Tracks, Button::Tab(Tab::Tracks)),
        ] {
            let place = Vec2::new(x, at.y + 22.0 * s);
            self.push(label, place, button, on, shown.pointer, what);
            x -= button.x + 8.0 * s;
        }
        let top = at.y + 84.0 * s;
        match tab {
            Tab::Tracks => self.tracks(shown, (left, right), top),
            Tab::Build => self.own_tracks(shown, (left, right), top),
            Tab::Options => self.options(shown, (left, right), top),
        }
    }

    fn tracks(&mut self, shown: &Shown, (left, right): (f32, f32), top: f32) {
        let s = self.scale;
        let gap = 10.0 * s;
        let wide = (right - left - 2.0 * gap) / 3.0;
        for (column, tour) in shown.tours.iter().enumerate() {
            let x = left + column as f32 * (wide + gap);
            let color = if tour.open { INK } else { FADED };
            self.text(tour.name, Vec2::new(x, top), 19.0, color, Side::Left);
            if tour.medal > 0 {
                let place = Vec2::new(x + wide - 18.0 * s, top + 8.0 * s);
                self.medal(place, 11.0, tour.medal);
            }
            let line = Vec2::new(x, top + 21.0 * s);
            self.text(&tour.line, line, 13.0, FADED, Side::Left);
            for (i, row) in tour.tracks.iter().enumerate() {
                let at = Vec2::new(x, top + (38.0 + i as f32 * 52.0) * s);
                let size = Vec2::new(wide, 46.0 * s);
                let lines = (row.name, row.line.as_str(), row.medal);
                let look = (tour.open, row.driven);
                let button = Button::Series(row.index);
                self.track_row(at, size, lines, look, shown.pointer, button);
            }
        }
        if let Some(today) = shown.today {
            let at = Vec2::new(left, top + 262.0 * s);
            let size = Vec2::new(2.0 * wide + gap, 46.0 * s);
            let lines = (today.name.as_str(), today.line.as_str(), today.medal);
            let look = (true, today.driven);
            self.track_row(at, size, lines, look, shown.pointer, Button::Day);
            let x = at.x + size.x + gap;
            let s_of = if today.days == 1 { "" } else { "s" };
            let days = match today.days {
                0 => "Another one every day".to_owned(),
                days => format!("A medal on {days} day{s_of}"),
            };
            let place = Vec2::new(x, at.y + 14.0 * s);
            self.text(&days, place, 14.0, FADED, Side::Left);
            let (won, all) = today.duels;
            let duels = match all {
                0 => "Challenges begin at the finish".to_owned(),
                _ => format!("{won} of {all} challenges won"),
            };
            let place = Vec2::new(x, at.y + 34.0 * s);
            self.text(&duels, place, 14.0, FADED, Side::Left);
        }
        let y = top + 338.0 * s;
        self.text("ANY TRACK", Vec2::new(left, y), 17.0, INK, Side::Left);
        let hint = "made from a seed, and driven to the finish before you see it";
        let beside = left + self.wide("ANY TRACK", 17.0) + 14.0 * s;
        self.text(hint, Vec2::new(beside, y), 14.0, FADED, Side::Left);
        let button = Vec2::new(98.0 * s, 34.0 * s);
        let mut at = Vec2::new(left, y + 20.0 * s);
        for (level, name) in LEVEL_NAMES.iter().enumerate() {
            let what = Button::Any(level as u8);
            self.push(name, at, button, false, shown.pointer, what);
            at.x += button.x + 8.0 * s;
        }
        let seed = shown.typed.map(|typed| format!("Seed {typed}_"));
        let on = seed.is_some();
        let label = seed.unwrap_or_else(|| "Type a seed".to_owned());
        let size = Vec2::new(right - at.x, button.y);
        self.push(&label, at, size, on, shown.pointer, Button::Seed);
        let hint = match shown.notice {
            _ if on => "A number, then the level 1 to 5 after a dot (4711.3), then Enter",
            // The menu lies over the place of the notices.
            Some((notice, _)) => notice,
            None => "The page's address leads to the track you drive. Your own are under Build.",
        };
        let below = Vec2::new(left, at.y + 54.0 * s);
        self.text(hint, below, 14.0, FADED, Side::Left);
    }

    /// A track to click on: its name, a line under it, and its medal.
    fn track_row(
        &mut self,
        at: Vec2,
        size: Vec2,
        (name, line, medal): (&str, &str, usize),
        (open, driven): (bool, bool),
        pointer: Vec2,
        button: Button,
    ) {
        let s = self.scale;
        let over = pointer.cmpge(at).all() && pointer.cmplt(at + size).all();
        self.rect(at, size, 6.0, if over { LIT } else { RAISED });
        if driven {
            self.rect(at, Vec2::new(4.0 * s, size.y), 2.0, accent());
        }
        self.click(at, size, button);
        let x = at.x + 14.0 * s;
        let color = if open { INK } else { FADED };
        self.text(name, Vec2::new(x, at.y + 15.0 * s), 17.0, color, Side::Left);
        self.text(line, Vec2::new(x, at.y + 34.0 * s), 13.0, FADED, Side::Left);
        let place = Vec2::new(at.x + size.x - 20.0 * s, at.y + size.y / 2.0);
        self.medal(place, 8.0, medal);
    }

    fn options(&mut self, shown: &Shown, (left, right): (f32, f32), top: f32) {
        let s = self.scale;
        let pointer = shown.pointer;
        let mut y = top + 8.0 * s;
        for setting in Setting::ALL {
            self.text(setting.title(), Vec2::new(left, y), 16.0, INK, Side::Left);
            let knob = Vec2::splat(28.0 * s);
            let less = Vec2::new(left + 260.0 * s, y - knob.y / 2.0);
            let more = less + Vec2::new(110.0 * s, 0.0);
            self.push("−", less, knob, false, pointer, Button::Option(setting, -1));
            self.push("+", more, knob, false, pointer, Button::Option(setting, 1));
            let value = format!("{} %", shown.settings.percent(setting));
            let middle = Vec2::new(less.x + 69.0 * s, y);
            self.text(&value, middle, 16.0, INK, Side::Middle);
            y += 36.0 * s;
        }
        self.text("Paint", Vec2::new(left, y), 16.0, INK, Side::Left);
        let wide = Vec2::new(138.0 * s, 28.0 * s);
        let place = Vec2::new(left + 260.0 * s, y - wide.y / 2.0);
        self.push(shown.paint, place, wide, false, pointer, Button::Paint);
        let beside = Vec2::new(left + 436.0 * s, y);
        self.text("Tours", beside, 16.0, INK, Side::Left);
        let place = Vec2::new(beside.x + 58.0 * s, place.y);
        let wide = Vec2::new(right - place.x, wide.y);
        let label = if shown.settings.percent(Setting::Open) == 1 {
            "Everything is open"
        } else {
            "Medals open the next"
        };
        self.push(label, place, wide, false, pointer, Button::Open);
        y += 52.0 * s;
        let hint = if shown.binding.is_some() {
            "Press the key for it"
        } else {
            "Click a key to choose another"
        };
        self.text("KEYS", Vec2::new(left, y), 17.0, INK, Side::Left);
        self.text(hint, Vec2::new(left + 64.0 * s, y), 14.0, FADED, Side::Left);
        let button = Vec2::new(120.0 * s, 30.0 * s);
        let reset = Vec2::new(right - button.x, y - button.y / 2.0);
        self.push(
            "Default keys",
            reset,
            button,
            false,
            pointer,
            Button::DefaultKeys,
        );
        y += 38.0 * s;
        let row = 32.0 * s;
        let half = (right - left) / 2.0;
        for (i, (action, title, ..)) in controls::CATALOG.iter().enumerate() {
            let (column, line) = ((i % 2) as f32, y + (i / 2) as f32 * row);
            let x = left + column * (half + 12.0 * s);
            self.text(title, Vec2::new(x, line), 15.0, FADED, Side::Left);
            let cap = Vec2::new(96.0 * s, 26.0 * s);
            let place = Vec2::new(x + half - cap.x - 12.0 * s, line - cap.y / 2.0);
            let waits = shown.binding == Some(i);
            let name = if waits {
                "…".to_owned()
            } else {
                shown.controls.name_of(action)
            };
            self.push(&name, place, cap, waits, pointer, Button::Bind(i));
        }
        y += controls::CATALOG.len().div_ceil(2) as f32 * row + 8.0 * s;
        let line = "On a gamepad the stick steers and the triggers accelerate and brake.";
        self.text(line, Vec2::new(left, y), 14.0, FADED, Side::Left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use race_master_sim::series::TOURS;

    #[test]
    fn everything_can_be_clicked_at_every_size() {
        let (controls, settings) = (
            Controls::new(&controls::CATALOG, None),
            Settings::open(false),
        );
        let tours: Vec<TourRow> = TOURS
            .iter()
            .map(|tour| TourRow {
                name: tour.name,
                line: "0:43.21 in all, gold in 0:40.00".to_owned(),
                medal: 2,
                open: true,
                tracks: tour
                    .tracks
                    .clone()
                    .map(|index| Row {
                        index,
                        name: "Slack Water",
                        line: "0:43.21, gold in 0:40.00".to_owned(),
                        medal: 2,
                        driven: true,
                    })
                    .collect(),
            })
            .collect();
        let today = Today {
            name: "Track of 27 December".to_owned(),
            line: "Storm".to_owned(),
            medal: 1,
            driven: false,
            days: 3,
            duels: (1, 2),
        };
        let own: Vec<OwnRow> = (0..12)
            .map(|id| OwnRow {
                id,
                name: "A track with a rather long name".to_owned(),
                pieces: 200,
                best: Some((12_345, 3)),
                driven: false,
            })
            .collect();
        let result = Result {
            ticks: 5000,
            medal: 3,
            best: Some(Some(12)),
            splits: vec![Split {
                number: 0,
                ticks: 2000,
                against: Some(31),
                why: Some(Why {
                    text: "Icy left bank: braked on the ice".to_owned(),
                    ticks: 27,
                }),
            }],
            most: None,
            news: vec![("Breakwaters is open".to_owned(), true)],
        };
        for (size, density) in [
            (Vec2::new(1280.0, 720.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
            (Vec2::new(960.0, 540.0), 1.0),
        ] {
            for menu in [
                None,
                Some(Tab::Tracks),
                Some(Tab::Build),
                Some(Tab::Options),
            ] {
                let mut hud = Hud::default();
                hud.lay_out(
                    &Shown {
                        name: "Slack Water",
                        note: "Track 1 of 10",
                        preparing: None,
                        ticks: 5000,
                        started: true,
                        split: None,
                        checkpoints: (1, 3),
                        speed: 80.0,
                        progress: 0.4,
                        ghosts: &[(Vec3::ONE, 0.5)],
                        medals: Some([3, 2, 1]),
                        pilot: Some(Goal::Time(1)),
                        best: None,
                        rival: "Gold",
                        result: Some(&result),
                        notice: Some(("Again", 1.0)),
                        menu,
                        tours: &tours,
                        today: Some(&today),
                        typed: None,
                        paint: "Signal",
                        binding: None,
                        pointer: Vec2::ZERO,
                        controls: &controls,
                        settings: &settings,
                        building: None,
                        own: &own,
                        page: 0,
                        naming: None,
                        doomed: None,
                        on_own: false,
                    },
                    size,
                    density,
                );
                let wanted: Vec<Button> = match menu {
                    None => vec![
                        Button::Action(controls::RESTART),
                        Button::Challenge,
                        Button::Action(controls::NEXT),
                    ],
                    Some(Tab::Tracks) => (0..10)
                        .map(Button::Series)
                        .chain((0..5).map(Button::Any))
                        .chain([Button::Day, Button::Seed, Button::Tab(Tab::Options)])
                        .collect(),
                    Some(Tab::Build) => vec![
                        Button::New,
                        Button::OpenText,
                        Button::Own(7),
                        Button::Build(7),
                        Button::Delete(0),
                        Button::Page(1),
                    ],
                    Some(Tab::Options) => Setting::ALL
                        .iter()
                        .flat_map(|&s| [Button::Option(s, 1), Button::Option(s, -1)])
                        .chain((0..controls::CATALOG.len()).map(Button::Bind))
                        .chain([Button::Paint, Button::Open, Button::DefaultKeys])
                        .collect(),
                };
                for button in wanted {
                    let region = hud.regions.iter().rfind(|r| r.button == button).unwrap();
                    let middle = (region.from + region.to) / 2.0;
                    let inside = region.from.cmpge(Vec2::ZERO).all();
                    assert!(inside && region.to.cmple(size).all(), "{button:?} {size}");
                    assert_eq!(hud.button(middle), Some(button), "{size}");
                }
            }
        }
    }

    #[test]
    fn building_fits_at_every_size() {
        use crate::build::Builder;
        let (tools, settings) = (
            Controls::new(&controls::BUILDING, None),
            Settings::open(false),
        );
        let mut builder = Builder::new(1, "Ring".to_owned(), Builder::fresh());
        for (size, density) in [
            (Vec2::new(1280.0, 720.0), 1.0),
            (Vec2::new(960.0, 540.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            for (around, chosen) in [(false, vec![]), (false, vec![0]), (true, vec![])] {
                builder.chosen = chosen.clone();
                builder.play(0.01, &tools, size, false);
                let view = builder.crane.view();
                let mut hud = Hud::default();
                hud.lay_out(
                    &Shown {
                        name: "",
                        note: "",
                        preparing: None,
                        ticks: 0,
                        started: false,
                        split: None,
                        checkpoints: (0, 0),
                        speed: 0.0,
                        progress: 0.0,
                        ghosts: &[],
                        medals: None,
                        pilot: None,
                        best: None,
                        rival: "",
                        result: None,
                        notice: None,
                        menu: None,
                        tours: &[],
                        today: None,
                        typed: None,
                        paint: "",
                        binding: None,
                        pointer: Vec2::ZERO,
                        controls: &tools,
                        settings: &settings,
                        building: Some(Building {
                            builder: &builder,
                            view: &view,
                            own: None,
                            around,
                        }),
                        own: &[],
                        page: 0,
                        naming: None,
                        doomed: None,
                        on_own: false,
                    },
                    size,
                    density,
                );
                for region in &hud.regions {
                    let inside = region.from.cmpge(Vec2::ZERO).all();
                    let what = region.button;
                    assert!(inside && region.to.cmple(size).all(), "{what:?} {size}");
                }
                let tiles = hud.buttons().filter(|(b, _)| match b {
                    Button::Tile(_) => !around,
                    Button::Thing(_) => around,
                    _ => false,
                });
                let count: usize = crate::palette::GROUPS.iter().map(|g| g.pieces.len()).sum();
                let wanted = if around { 12 } else { count };
                assert_eq!(tiles.count(), wanted);
            }
        }
    }

    #[test]
    fn the_font_has_every_character_the_hud_uses() {
        for character in "−+%…–:.()".chars() {
            assert!(ui::FONT.lookup_glyph_index(character) != 0, "{character}");
        }
    }

    #[test]
    fn differences_have_their_sign() {
        assert_eq!(difference(-123), "−1.23");
        assert_eq!(difference(7), "+0.07");
    }
}
