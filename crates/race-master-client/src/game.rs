//! The game as it is played: input to ticks, ticks to a picture. The simulation runs at its own
//! rate; what is shown lies between its last two states. Ghosts are runs like the player's, driven
//! by the controls of a stored run.

mod own;

pub use own::Press;

use crate::audio::{Hum, Sounds};
use crate::build::{self, Builder};
use crate::camera::{Camera, Mount, Subject, View};
use crate::controls::{self, Controls};
use crate::effects::{self, Effects};
use crate::gpu::Gpu;
use crate::hud::{
    self, Building, Button, Goal, Hud, MEDAL_NAMES, Row, Shown as Told, Split, Tab, Today, TourRow,
};
use crate::kit::SKINS;
use crate::land::{Light, Way};
use crate::marks::Marks;
use crate::models::{self, vec3};
use crate::prepare::{Nothing, Preparing, Ready, Wanted};
use crate::records::Records;
use crate::settings::{Setting, Settings};
use crate::shelf::{self, Shelf};
use crate::stage::{Coast, Coat, SUN, Shown, Stage};
use crate::store::{self, Kept};
use crate::telling::{Watch, Why};
use crate::tours::{self, Log, Standing};
use race_master_sim::account::Trail;
use race_master_sim::biome::Biome;
use race_master_sim::car::{Controls as Pedals, Landing, Pad};
use race_master_sim::driver::{Driver, SKILLS};
use race_master_sim::generate::{LEVELS, TrackId};
use race_master_sim::medals::{Medals, Reference};
use race_master_sim::piece::Role;
use race_master_sim::replay::{Recording, Refusal, clock};
use race_master_sim::run::{DROWNED, Event, Run};
use race_master_sim::series::{SERIES, TOURS, Tour};
use race_master_sim::surface::Surface;
use race_master_sim::track::{Placed, Spot, Track};
use race_master_sim::{TICK, TICKS};
use render_engine::glam::{Vec2, Vec3};
use render_engine::grading::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use render_engine::scene::{
    Ambient, Camera as Lens, Fog, FogFalloff, Scene, ShadowFilter, ShadowMapSizes, Sun, SunShadows,
    Tonemapping,
};
use render_engine::world::World;
use web_time::{Duration, Instant};
use winit::keyboard::KeyCode;

/// How much of a frame getting a track ready may take.
const WORK: Duration = Duration::from_millis(14);
/// Seconds a notice and a split stay.
const NOTICE: f32 = 4.0;
const SPLIT: f32 = 2.6;

/// The exposure value (ISO 100) of the camera.
pub const EV100: f32 = 12.6;

/// How the program was asked to start.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Which track; the first of the series without a medal otherwise.
    pub wanted: Option<Wanted>,
    /// The machine driver of this skill holds the wheel; one more than there are is the pilot.
    pub driven_by: Option<usize>,
    pub mount: Option<Mount>,
    /// The longest a frame may last for the game (seconds): a check whose frames take a second
    /// still drives in time.
    pub catch_up: Option<f32>,
    /// Shows the whole track instead of the car.
    pub overview: bool,
    /// Builds on the track instead of driving it; a new one if none is named.
    pub build: bool,
}

impl Options {
    /// Reads them from named values: the page's address, or the command line.
    pub fn read(value: impl Fn(&str) -> Option<String>) -> Self {
        let number = |name: &str| value(name)?.parse::<u32>().ok();
        let level = number("level").map(|level| level.clamp(1, u32::from(LEVELS)) as u8 - 1);
        let text = value("sent").map(Wanted::Sent);
        let own = value("own").and_then(|id| id.parse().ok().map(Wanted::Own));
        let day = value("day").and_then(|day| tours::read_day(&day));
        let day = day.map(Wanted::Day);
        let seed = number("seed").or_else(|| level.map(|_| crate::any_seed()));
        let seed = seed.map(|seed| {
            let level = level.unwrap_or(2);
            Wanted::Seed(TrackId { seed, level })
        });
        let series = number("track").and_then(|track| (track as usize).checked_sub(1));
        let series = series.filter(|&track| track < SERIES.len());
        let skill = value("drive").and_then(|name| {
            let named = |skill: &&str| skill.eq_ignore_ascii_case(&name);
            let names = SKILLS.iter().map(|skill| skill.name);
            names.chain([MEDAL_NAMES[4]]).position(|s| named(&s))
        });
        Self {
            wanted: text.or(own).or(day).or(seed).or(series.map(Wanted::Series)),
            driven_by: skill,
            mount: value("view").and_then(|name| Mount::named(&name)),
            catch_up: value("catchup").and_then(|most| most.parse().ok()),
            overview: value("view").is_some_and(|name| name == "over"),
            build: value("build").is_some(),
        }
    }
}

/// Whose ghosts drive along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Choice {
    /// The next medal's, and the player's best.
    #[default]
    Next,
    Medal(usize),
    Best,
    Nobody,
}

impl Choice {
    const ALL: [Self; 7] = [
        Self::Next,
        Self::Medal(4),
        Self::Medal(3),
        Self::Medal(2),
        Self::Medal(1),
        Self::Best,
        Self::Nobody,
    ];

    fn next(self) -> Self {
        let at = Self::ALL.iter().position(|&choice| choice == self);
        Self::ALL[(at.unwrap_or(0) + 1) % Self::ALL.len()]
    }
}

/// A run and what of it is drawn.
struct Driven {
    run: Run,
    last: Shown,
    now: Shown,
}

impl Driven {
    fn new(run: Run) -> Self {
        let now = Shown::of(&run.car, &run.motion());
        Self {
            run,
            last: now,
            now,
        }
    }

    fn tick(&mut self, pedals: Pedals) -> Vec<Event> {
        self.last = self.now;
        let events = self.run.tick(pedals);
        self.now = Shown::of(&self.run.car, &self.run.motion());
        // A short trip back can reset many turns of the wheels within a metre.
        if events.contains(&Event::PutBack) {
            self.last = self.now;
        }
        events
    }

    fn at(&self, share: f32) -> Shown {
        self.last.toward(&self.now, share)
    }
}

struct Ghost {
    name: String,
    recording: Recording,
    driven: Driven,
    paint: Vec3,
}

/// What is being typed.
enum Typing {
    Seed(String),
    /// Another name for a track of the player's.
    Name(u64, String),
}

pub struct Game {
    controls: Controls,
    /// The keys and buttons while building.
    tools: Controls,
    settings: Settings,
    records: Records,
    /// The days and the challenges.
    feats: Log,
    /// Nothing is kept, so no tour can be opened: all are.
    free: bool,
    sounds: Option<Sounds>,
    hud: Hud,
    stage: Stage,
    effects: Effects,
    marks: Marks,
    camera: Camera,
    preparing: Option<Preparing>,
    ready: Option<Ready>,
    /// Where the stage lies, none being the plain sea the game always has; the way to another land,
    /// and those that cannot be reached.
    lies: Option<Biome>,
    way: Option<Way>,
    missing: Vec<Biome>,
    /// A track that is ready, but its land is not.
    waiting: Option<Ready>,
    /// The track that stands on the stage: its fingerprint, or which of the player's and in which
    /// state.
    built: Option<(u64, u64)>,
    /// Middle and reach of what is on the stage.
    bounds: (Vec3, f32),
    player: Option<Driven>,
    log: Vec<Pedals>,
    ghosts: Vec<Ghost>,
    /// What the player's car did, and what the first ghost's does all the way.
    trail: Trail,
    watch: Option<Watch>,
    choice: Choice,
    driver: Option<Driver>,
    options: Options,
    splits: Vec<Split>,
    split: Option<(Split, f32)>,
    result: Option<hud::Result>,
    /// Best time and medal here.
    best: Option<(u32, usize)>,
    /// The fingerprints of the series.
    series: Vec<u64>,
    menu: Option<Tab>,
    typing: Option<Typing>,
    shelf: Shelf,
    /// The track of the player's that is built or driven, or was last.
    builder: Option<Builder>,
    building: bool,
    /// It is to be driven with the next frame.
    start_own: bool,
    /// The state of it that was written down.
    kept_at: u32,
    /// The palette shows what stands around a track.
    around: bool,
    /// The link is wanted as soon as it can be made, and the last one that was.
    sending: bool,
    link: Option<String>,
    page: usize,
    /// The track that a second click deletes.
    doomed: Option<u64>,
    shift: bool,
    /// The picture's size.
    size: Vec2,
    /// Milliseconds the last edit and the last switch to driving took, until all of it was there.
    spent: (f32, f32),
    binding: Option<usize>,
    notice: Option<(String, f32)>,
    pointer: Vec2,
    density: f32,
    /// Seconds that were not played yet, and all that were.
    owed: f32,
    time: f32,
    /// Seconds of the last frame.
    frame: f32,
    respawn: bool,
}

fn bounds(parts: &[Placed]) -> (Vec3, f32) {
    let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for part in parts {
        for frame in &part.piece().frames {
            let at = vec3(part.frame(*frame).at);
            (low, high) = (low.min(at), high.max(at));
        }
    }
    if parts.is_empty() {
        return (Vec3::ZERO, 100.0);
    }
    ((low + high) / 2.0, (high - low).with_y(0.0).length() / 2.0)
}

impl Game {
    /// `kept` says whether the player's records and settings are read and written; `kit` is the
    /// archive of the models.
    ///
    /// # Errors
    ///
    /// If `kit` is something else.
    pub fn new(
        gpu: &mut Gpu,
        options: Options,
        sounds: Option<Sounds>,
        kept: bool,
        kit: &[u8],
    ) -> Result<Self, String> {
        gpu.set_grading(grading());
        let profile = kept.then(|| store::read(Kept::Keys)).flatten();
        let profile = profile.and_then(|text| serde_json::from_str(&text).ok());
        let mut camera = Camera::new();
        camera.mount = options.mount.unwrap_or_default();
        let mut game = Self {
            controls: Controls::new(&controls::CATALOG, profile),
            tools: Controls::new(&controls::BUILDING, None),
            settings: Settings::open(kept),
            records: Records::open(kept),
            feats: Log::open(kept),
            free: !kept,
            sounds,
            hud: Hud::for_display(),
            stage: Stage::new(&mut gpu.world, kit)?,
            effects: Effects::new(&mut gpu.world),
            marks: Marks::new(&mut gpu.world),
            camera,
            preparing: None,
            ready: None,
            lies: None,
            way: None,
            missing: Vec::new(),
            waiting: None,
            built: None,
            bounds: (Vec3::new(0.0, 20.0, 0.0), 200.0),
            player: None,
            log: Vec::new(),
            ghosts: Vec::new(),
            trail: Trail::default(),
            watch: None,
            choice: Choice::default(),
            driver: None,
            splits: Vec::new(),
            split: None,
            result: None,
            best: None,
            series: Vec::new(),
            menu: None,
            typing: None,
            shelf: Shelf::open(kept),
            builder: None,
            building: false,
            start_own: false,
            kept_at: 0,
            around: false,
            sending: false,
            link: None,
            page: 0,
            doomed: None,
            shift: false,
            size: Vec2::new(gpu.size().0 as f32, gpu.size().1 as f32),
            spent: (0.0, 0.0),
            binding: None,
            notice: None,
            pointer: own::NOWHERE,
            density: 1.0,
            owed: 0.0,
            time: 0.0,
            frame: 0.0,
            respawn: false,
            options,
        };
        game.series = SERIES.iter().map(|e| e.track().fingerprint()).collect();
        gpu.set_pictures(game.stage.pictures());
        match (game.options.wanted.clone(), game.options.build) {
            (Some(Wanted::Own(id)), true) if game.open(id) => {
                game.want(Wanted::Own(id));
                game.building = true;
            }
            (None | Some(Wanted::Own(_)), true) => game.new_track(),
            (Some(Wanted::Sent(text)), true) => match crate::share::read(&text) {
                Ok(parcel) => game.go_on_with(&parcel.name, parcel.track),
                Err(_) => game.want(Wanted::Sent(text)),
            },
            (first, _) => {
                let left = tours::first_left(&game.series_times());
                game.want(first.unwrap_or(Wanted::Series(left)));
            }
        }
        Ok(game)
    }

    /// A key went down or up; `written` is the letter on it.
    pub fn key(&mut self, code: KeyCode, written: Option<char>, down: bool, repeat: bool) {
        if matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight) {
            self.shift = down;
        }
        if self.building {
            self.tools.key(Self::letter(code, written), down, repeat);
        } else {
            self.controls.key(code, down, repeat);
        }
    }

    /// Lets every key go, when the window loses the keyboard.
    pub fn release_all(&mut self) {
        self.shift = false;
        self.controls.release_all();
        self.tools.release_all();
        self.release();
    }

    /// The mouse lets go of the world.
    pub fn release(&mut self) {
        if let Some(builder) = &mut self.builder {
            builder.drag(None);
        }
    }

    /// The wheel turned by so many steps.
    pub fn wheel(&mut self, steps: f32) {
        if let Some(builder) = self.builder.as_mut().filter(|_| self.building) {
            builder.crane.zoom(steps);
        }
    }

    pub fn set_density(&mut self, density: f32) {
        self.density = density;
    }

    pub fn point(&mut self, at: Vec2) {
        self.pointer = at;
        if let Some(builder) = &mut self.builder {
            builder.point(at, self.size.y);
        }
    }

    pub fn unlock_sound(&mut self) {
        if let Some(sounds) = &mut self.sounds {
            sounds.unlock();
        }
    }

    /// The longest a frame may last for the game.
    pub fn catch_up(&self) -> f32 {
        self.options.catch_up.unwrap_or(0.1)
    }

    pub fn is_ready(&self) -> bool {
        self.preparing.is_none()
    }

    fn say(&mut self, what: impl Into<String>) {
        self.notice = Some((what.into(), NOTICE));
    }

    /// Goes to another track.
    fn want(&mut self, wanted: Wanted) {
        self.waiting = None;
        self.menu = None;
        self.typing = None;
        if let Wanted::Own(id) = wanted
            && self.open(id)
        {
            // It has to come onto the stage first, which only `play` can do.
            self.building = false;
            self.preparing = None;
            self.start_own = true;
            return;
        }
        match Preparing::new(wanted) {
            Ok(preparing) => {
                self.keep();
                self.building = false;
                self.preparing = Some(preparing);
            }
            Err(Nothing::Unfinished(parcel)) => self.go_on_with(&parcel.name, parcel.track),
            Err(Nothing::Said(why)) => {
                self.say(why);
                if self.ready.is_none() && self.preparing.is_none() && !SERIES.is_empty() {
                    self.preparing = Preparing::new(Wanted::Series(0)).ok();
                }
            }
        }
    }

    /// The player's best times on the series.
    fn series_times(&self) -> Vec<Option<u32>> {
        let times = self.series.iter();
        times.map(|&track| self.records.time(track)).collect()
    }

    /// How far the player is on every tour.
    fn standings(&self) -> [Standing; TOURS.len()] {
        tours::standings(&self.series_times())
    }

    /// Whether a tour can be driven from the menu. A link opens any track.
    fn open_tour(&self, tour: usize) -> bool {
        self.free || self.settings.percent(Setting::Open) == 1 || self.standings()[tour].open
    }

    /// Goes to a track of the series if its tour is open, and says what opens it if not.
    fn want_series(&mut self, index: usize) {
        let tour = Tour::of(index).unwrap_or(0);
        if self.open_tour(tour) {
            return self.want(Wanted::Series(index));
        }
        let (this, before) = (TOURS[tour].name, TOURS[tour - 1].name);
        self.say(format!(
            "A medal on every track of {before} opens {this}. Options can open everything"
        ));
    }

    fn next_track(&mut self) {
        let now = self.ready.as_ref().map(|ready| ready.wanted.clone());
        let left = tours::first_left(&self.series_times());
        let wanted = match now {
            Some(Wanted::Series(index)) => {
                let next = (index + 1) % SERIES.len();
                let tour = Tour::of(next).unwrap_or(0);
                if !self.open_tour(tour) {
                    self.want_series(next);
                    // What is left of this tour comes first.
                    if left == index {
                        return;
                    }
                    let said = self.notice.take();
                    self.want(Wanted::Series(left));
                    self.notice = said;
                    return;
                }
                Wanted::Series(next)
            }
            Some(Wanted::Seed(id)) => Wanted::Seed(TrackId {
                seed: id.seed.wrapping_add(1),
                ..id
            }),
            _ => Wanted::Series(left),
        };
        self.want(wanted);
    }

    fn arrive(&mut self, gpu: &mut Gpu, ready: Ready) {
        let fingerprint = ready.track.fingerprint();
        self.set_up(gpu, &ready.wanted, &ready.track);
        #[cfg(target_arch = "wasm32")]
        {
            let sent = match &ready.wanted {
                Wanted::Sent(_) => {
                    let shown = ready.trial.as_ref().and_then(|trial| trial.shown.as_ref());
                    let run = shown.and_then(|run| run.as_ref().ok());
                    let link =
                        crate::share::link("", &ready.name, &ready.track, run, ready.challenge);
                    // A link that led here stays as it is, with the run it carries.
                    Some(crate::web::sent().unwrap_or(link.address))
                }
                _ => None,
            };
            crate::web::remember(&ready.wanted.parameters(), sent.as_deref());
        }
        let own = matches!(ready.wanted, Wanted::Own(_));
        if !own && let Err(Refusal::OtherVersion) = self.records.run(fingerprint) {
            self.say("Your best here is from an older version of the game and does not count now");
        }
        self.driver = self.options.driven_by.map(|skill| {
            let known = match ready.wanted {
                Wanted::Series(index) if skill == SKILLS.len() => Some(&SERIES[index]),
                _ => None,
            };
            if let Some(entry) = known {
                return entry.plan(&ready.course).driver(&ready.course);
            }
            // What the pilot knows of other tracks is only found while they are driven.
            Driver::new(&ready.course, SKILLS[skill.min(SKILLS.len() - 1)])
        });
        self.ready = Some(ready);
        self.preparing = None;
        self.start_over();
    }

    /// The best run of the player's on the track that is driven.
    fn best_run(&self) -> Option<Recording> {
        let ready = self.ready.as_ref()?;
        if self.on_own() {
            return self.own_run();
        }
        self.records.run(ready.track.fingerprint()).ok().flatten()
    }

    /// Goes on toward a land for a step; whether the stage lies there. What cannot be reached is the
    /// plain sea instead.
    fn travel(&mut self, gpu: &mut Gpu, to: Biome) -> bool {
        let to = Some(to).filter(|to| !self.missing.contains(to));
        if self.lies == to {
            if let Some(way) = self.way.take() {
                way.leave(&mut gpu.world);
            }
            return true;
        }
        let mut land = None;
        if let Some(to) = to {
            if self.way.as_ref().is_none_or(|way| way.to != to)
                && let Some(other) = self.way.replace(Way::new(to))
            {
                other.leave(&mut gpu.world);
            }
            let Some(way) = &mut self.way else {
                return false;
            };
            // Half a frame's time: where frames are slow, one piece a frame would take minutes.
            let time = Duration::from_secs_f32((self.frame * 0.5).clamp(0.004, 0.5));
            land = match way.step(&mut gpu.world, self.stage.shape(), time) {
                Ok(None) => return false,
                Ok(land) => land,
                Err(why) => {
                    crate::log(&format!("{}: {why}", to.name()));
                    self.say(format!("{} did not arrive: here is plain water", to.name()));
                    self.missing.push(to);
                    return self.travel(gpu, to);
                }
            };
        }
        self.way = None;
        self.stage.lie(&mut gpu.world, land);
        self.lies = to;
        self.built = None;
        gpu.warm_up();
        true
    }

    /// Sees to it that the track stands on the stage.
    fn set_up(&mut self, gpu: &mut Gpu, wanted: &Wanted, track: &Track) {
        self.effects.clear();
        self.marks.clear();
        self.player = None;
        self.ghosts.clear();
        if matches!(wanted, Wanted::Own(_)) {
            return self.restage(gpu);
        }
        let print = track.fingerprint();
        let built = Some((print, u64::MAX));
        if self.built == built {
            return;
        }
        let coast = match wanted {
            Wanted::Sent(_) => Coast::Open,
            _ => Coast::About(print as u32 ^ (print >> 32) as u32),
        };
        self.stage.build(&mut gpu.world, track, coast);
        self.bounds = bounds(&track.parts);
        self.built = built;
    }

    /// Back to the start line, at once.
    fn start_over(&mut self) {
        self.best = self.best_run().map(|run| (run.time, self.medal(run.time)));
        let Some(ready) = &self.ready else { return };
        let player = Driven::new(ready.fresh.clone());
        // Ghosts drive the whole track only.
        let whole = ready.fresh.whole();
        let own = self.best_run().filter(|_| whole);
        let own = own.map(|run| ("Your best".to_owned(), run, Vec3::splat(0.8)));
        let shown = self.trial().and_then(|trial| trial.shown.clone());
        let shown = shown.and_then(Result::ok).filter(|_| whole);
        let theirs = if ready.challenge {
            "The challenger"
        } else {
            "The builder"
        };
        let theirs = shown.map(|run| (theirs.to_owned(), run, Vec3::new(0.1, 0.55, 0.6)));
        // Who is to be beaten drives along whatever the player's best is.
        let (rival, own) = if ready.challenge {
            (theirs, own)
        } else {
            (None, own.or(theirs))
        };
        let of = |medal: usize| {
            let paint = [
                Vec3::new(0.60, 0.25, 0.08),
                Vec3::new(0.55, 0.62, 0.68),
                Vec3::new(0.95, 0.62, 0.05),
                Vec3::new(0.02, 0.60, 0.70),
            ][medal - 1];
            let run = self.medal_run(medal).filter(|_| whole)?;
            Some((MEDAL_NAMES[medal].to_owned(), run, paint))
        };
        let chosen: Vec<_> = match self.choice {
            Choice::Next if rival.is_some() => rival.into_iter().chain(own).collect(),
            Choice::Next => {
                let next = self.best.map_or(1, |(_, medal)| medal + 1);
                let next = (next <= 4).then(|| of(next)).flatten();
                next.into_iter().chain(own).collect()
            }
            Choice::Medal(medal) => of(medal).into_iter().collect(),
            Choice::Best => own.into_iter().collect(),
            Choice::Nobody => Vec::new(),
        };
        self.ghosts = chosen
            .into_iter()
            .map(|(name, recording, paint)| Ghost {
                name,
                recording,
                driven: Driven::new(ready.fresh.clone()),
                paint,
            })
            .collect();
        let shown = player.now;
        self.player = Some(player);
        // What the first ghost does is known ahead; the same one's needs no second look.
        let first = self.ghosts.first().map(|ghost| &ghost.recording);
        self.watch = match (self.watch.take(), first) {
            (Some(watch), Some(first)) if watch.is(first) => Some(watch),
            (_, Some(first)) => Some(Watch::new(first.clone(), ready.fresh.clone())),
            (_, None) => None,
        };
        self.trail.clear();
        self.log.clear();
        self.splits.clear();
        self.split = None;
        self.result = None;
        self.owed = 0.0;
        self.respawn = false;
        self.effects.clear();
        self.marks.lift();
        self.camera.snap(&subject(&shown, true, 0.0));
    }

    /// The run whose time is that of the medal, if there is one.
    fn medal_run(&self, medal: usize) -> Option<Recording> {
        if medal == 4 {
            return self.ready.as_ref()?.piloted().cloned();
        }
        let time = self.medals()?.times[medal - 1];
        let trial = self.trial()?;
        let drivers = trial.drivers.iter().filter_map(|run| run.as_ref().ok());
        let shown = trial.shown.iter().filter_map(|run| run.as_ref().ok());
        drivers.chain(shown).find(|run| run.time == time).cloned()
    }

    /// The medal for a time here: 0 for none, 3 for gold, 4 for the pilot's.
    fn medal(&self, ticks: u32) -> usize {
        let pilot = self.ready.as_ref().and_then(Ready::piloted);
        if pilot.is_some_and(|run| ticks <= run.time) {
            return 4;
        }
        self.medals().map_or(0, |medals| medals.medal(ticks))
    }

    /// The time over gold, for whoever has gold.
    fn over_gold(&self) -> Option<Goal> {
        self.best.filter(|&(_, medal)| medal >= 3)?;
        let search = self.ready.as_ref()?.pilot.as_ref()?;
        Some(match search.pilot() {
            Some((_, run)) => Goal::Time(run.time),
            None if search.done() => Goal::None,
            None => Goal::Learning,
        })
    }

    /// The mouse was pressed at `at`.
    pub fn press(&mut self, gpu: &mut Gpu, at: Vec2, press: Press) {
        let Some(button) = self.hud.button(at) else {
            if self.building {
                self.typing = None;
                self.click_world(gpu, press);
            }
            return;
        };
        if press != Press::Left {
            return;
        }
        self.binding = None;
        match button {
            Button::Panel => {}
            Button::Action(action) if self.building => self.act_building(gpu, action),
            Button::Action(action) => self.act(action),
            Button::Series(index) => self.want_series(index),
            Button::Day => self.want(Wanted::Day(tours::today())),
            Button::Any(level) => self.want(Wanted::Seed(TrackId {
                seed: crate::any_seed(),
                level,
            })),
            Button::Seed => self.typing = Some(Typing::Seed(String::new())),
            Button::Tab(tab) => {
                self.menu = Some(tab);
                self.typing = None;
            }
            Button::Option(setting, steps) => self.settings.step(setting, steps),
            Button::Paint => {
                let last = self.settings.percent(Setting::Paint) + 1 == SKINS.len() as i64;
                let steps = if last { -(SKINS.len() as i64) } else { 1 };
                self.settings.step(Setting::Paint, steps);
            }
            Button::Open => {
                let open = self.settings.percent(Setting::Open) == 1;
                self.settings.step(Setting::Open, if open { -1 } else { 1 });
            }
            Button::Bind(action) => self.binding = Some(action),
            Button::DefaultKeys => {
                self.controls.reset();
                store::clear(Kept::Keys);
            }
            own => self.press_own(gpu, own),
        }
    }

    /// A key that is typed rather than pressed; whether it was taken.
    pub fn type_key(&mut self, code: KeyCode, text: Option<&str>) -> bool {
        if let Some(index) = self.binding.take() {
            if code != KeyCode::Escape {
                let profile = self.controls.bind(controls::CATALOG[index].0, code);
                match serde_json::to_string(&profile) {
                    Ok(text) => {
                        if let Err(error) = store::write(Kept::Keys, &text) {
                            crate::log(&format!("keys: {error}"));
                        }
                    }
                    Err(error) => crate::log(&format!("keys: {error}")),
                }
            }
            return true;
        }
        let typed = match &mut self.typing {
            Some(Typing::Seed(typed)) => typed,
            Some(Typing::Name(id, name)) => {
                match code {
                    KeyCode::Escape => self.typing = None,
                    KeyCode::Enter | KeyCode::NumpadEnter => {
                        let (id, name) = (*id, name.clone());
                        self.typing = None;
                        self.rename(id, &name);
                    }
                    KeyCode::Backspace => {
                        name.pop();
                    }
                    _ => {
                        let new = text.unwrap_or_default().chars();
                        let new =
                            new.filter(|c| *c == ' ' || !shelf::tidy(&c.to_string()).is_empty());
                        name.extend(new);
                        *name = name.chars().take(shelf::LONGEST).collect();
                    }
                }
                return true;
            }
            None => return false,
        };
        let name = format!("{code:?}");
        let digit = name.strip_prefix("Digit").or(name.strip_prefix("Numpad"));
        match code {
            KeyCode::Escape => self.typing = None,
            KeyCode::Backspace => {
                typed.pop();
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(id) = read_seed(typed) {
                    self.want(Wanted::Seed(id));
                }
            }
            KeyCode::Period | KeyCode::Comma | KeyCode::NumpadDecimal => {
                if !typed.contains('.') {
                    typed.push('.');
                }
            }
            _ => {
                if let Some(digit) = digit.filter(|d| d.len() == 1)
                    && typed.len() < 12
                {
                    typed.push_str(digit);
                }
            }
        }
        true
    }

    fn act(&mut self, action: &str) {
        match action {
            controls::MENU => {
                self.menu = match self.menu {
                    Some(_) => None,
                    None => Some(Tab::default()),
                };
                self.typing = None;
                self.binding = None;
                self.doomed = None;
            }
            controls::BUILD => self.build_this(),
            controls::NEXT => self.next_track(),
            controls::CAMERA => {
                self.camera.mount = self.camera.mount.next();
                if let Some(player) = &self.player {
                    self.camera.snap(&subject(&player.now, true, 0.0));
                }
            }
            controls::RESTART if self.preparing.is_none() => {
                self.menu = None;
                self.start_over();
            }
            controls::BACK if self.preparing.is_none() && self.menu.is_none() => {
                // Before the first checkpoint, and after the finish, there is only the start.
                let none = self.player.as_ref().is_none_or(|player| {
                    player.run.splits.is_empty() || player.run.finished.is_some()
                });
                if none {
                    self.start_over();
                } else {
                    self.respawn = true;
                }
            }
            controls::GHOST => {
                self.choice = self.choice.next();
                let what = match self.choice {
                    Choice::Next => "the next medal and your best".to_owned(),
                    Choice::Medal(medal) => MEDAL_NAMES[medal].to_owned(),
                    Choice::Best => "your best".to_owned(),
                    Choice::Nobody => "nobody".to_owned(),
                };
                let standing = self.player.as_ref().is_some_and(|p| !p.run.started());
                if standing {
                    self.start_over();
                }
                let when = if standing {
                    ""
                } else {
                    ", from the next start on"
                };
                self.say(format!("Ghost: {what}{when}"));
            }
            _ => {}
        }
    }

    /// Plays `seconds`.
    pub fn play(&mut self, gpu: &mut Gpu, seconds: f32) {
        self.time += seconds;
        self.frame = seconds;
        self.receive();
        if std::mem::take(&mut self.start_own) {
            self.drive_own(gpu, false);
        }
        if self.building {
            self.tools.poll();
            for action in self.tools.take_pressed() {
                if self.building {
                    self.act_building(gpu, &action);
                }
            }
        } else {
            self.controls.poll();
            for action in self.controls.take_pressed() {
                if !self.building {
                    self.act(&action);
                }
            }
        }
        if let Some(sounds) = &mut self.sounds {
            sounds.set_volume(self.settings.share(Setting::Volume));
        }
        if let Some((_, left)) = &mut self.notice {
            // At most a quarter a frame: where a frame takes longer than a notice stays, it is still drawn.
            *left -= seconds.min(NOTICE / 4.0);
        }
        self.notice.take_if(|(_, left)| *left <= 0.0);
        if let Some((_, left)) = &mut self.split {
            *left -= seconds;
        }
        self.split.take_if(|(_, left)| *left <= 0.0);
        if self.building {
            self.play_building(gpu, seconds);
        } else if self.preparing.is_some() || self.waiting.is_some() {
            self.prepare(gpu, WORK);
        } else {
            if self.on_own() {
                self.restage(gpu);
            }
            self.try_track(build::beside(seconds));
            if let Some(watch) = self.watch.as_mut().filter(|watch| !watch.done()) {
                let until = Instant::now() + build::beside(seconds);
                while !watch.done() && Instant::now() < until {
                    watch.step(40);
                }
            } else {
                self.look(build::beside(seconds));
            }
        }
        if !self.building && self.preparing.is_none() && self.menu.is_none() {
            self.owed += seconds;
            while self.owed >= TICK {
                self.owed -= TICK;
                self.tick(&mut gpu.world);
            }
        }
    }

    /// The drivers try the track beside the player, if they have not yet.
    fn try_track(&mut self, time: Duration) {
        let was = self.medals().is_some();
        if self.on_own() {
            if let Some(builder) = &mut self.builder {
                builder.work(time);
            }
        } else if let Some(trial) = self.ready.as_mut().and_then(|ready| ready.trial.as_mut()) {
            let (until, known) = (Instant::now() + time, trial.shown.is_some());
            while !trial.done() && Instant::now() < until {
                trial.step(40);
            }
            let news = trial.shown.as_ref().filter(|_| !known);
            if let Some(shown) = news {
                let refused = shown.is_err();
                self.shown(refused);
            }
        }
        if was || self.medals().is_none() {
            return;
        }
        // Now a time is worth something, one that was driven meanwhile too.
        if let Some(run) = self.best_run() {
            let medal = self.medal(run.time);
            self.keep_run(&run, medal);
            self.best = Some((run.time, medal));
        }
        let waits = self
            .player
            .as_ref()
            .is_some_and(|player| !player.run.started());
        if waits {
            self.start_over();
        }
    }

    /// The pilot learns the track beside the player.
    fn look(&mut self, time: Duration) {
        let until = Instant::now() + time;
        // Several views on one computer have enough to do, and a seat keeps no medals.
        let seated = self.hud.seated();
        let ready = self.ready.as_mut().filter(|_| !seated);
        if !ready.is_some_and(|ready| ready.look(until)) {
            return;
        }
        // Whoever was at the finish first may have been faster.
        let ended = self.result.as_ref().filter(|result| result.medal >= 3);
        if let Some(medal) = ended.map(|result| self.medal(result.ticks))
            && let Some(result) = &mut self.result
        {
            result.medal = medal;
        }
        let Some((time, before)) = self.best else {
            return;
        };
        let medal = self.medal(time);
        self.best = Some((time, medal));
        if medal > before
            && let Some(Wanted::Day(day)) = self.ready.as_ref().map(|r| r.wanted.clone())
        {
            self.feats.drove(day, time, medal);
        }
        let waits = |player: &Driven| !player.run.started();
        if medal >= 3 && self.player.as_ref().is_some_and(waits) {
            self.start_over();
        }
    }

    /// The run that came with the track was driven again.
    fn shown(&mut self, refused: bool) {
        let challenge = self.ready.as_ref().is_some_and(|ready| ready.challenge);
        if refused {
            let whose = if challenge {
                "The run to beat"
            } else {
                "The builder's run"
            };
            self.say(format!(
                "{whose} does not come out in this version of the game"
            ));
            return;
        }
        // The player may have come to the finish meanwhile, or have been faster long ago.
        let player = self.player.as_ref().filter(|_| self.driver.is_none());
        let now = player.and_then(|player| player.run.finished);
        if let Some(ticks) = now {
            let line = self.fight(ticks);
            if let Some(result) = &mut self.result {
                result.news.extend(line);
            }
        } else if let (Some(run), Some(rival)) = (
            self.best_run(),
            self.ready.as_ref().and_then(|ready| ready.rival()),
        ) && run.time < rival.time
        {
            self.fight(run.time);
        }
    }

    /// What a time of the player's comes to against the run to beat, if there is one.
    fn fight(&mut self, ticks: u32) -> Option<(String, bool)> {
        let rival = self.ready.as_ref()?.rival()?;
        let (track, time) = (rival.track, rival.time);
        let by = time.abs_diff(ticks);
        let by = format!("{}.{:02} s", by / 100, by % 100);
        self.feats.fought(track, time, ticks < time);
        Some(match ticks.cmp(&time) {
            std::cmp::Ordering::Less => (format!("Challenge won by {by}"), true),
            std::cmp::Ordering::Equal => ("As fast as the challenge: be faster".to_owned(), false),
            std::cmp::Ordering::Greater => (format!("Challenge lost by {by}"), false),
        })
    }

    /// What the finish means beyond the track: for its tour, or for the day.
    fn news(&self, before: &[Standing; TOURS.len()]) -> Option<(String, bool)> {
        let ready = self.ready.as_ref()?;
        if let Wanted::Day(_) = ready.wanted {
            let days = self.feats.days();
            let s = if days == 1 { "" } else { "s" };
            return Some((format!("A medal on {days} day{s} so far"), false));
        }
        let print = ready.track.fingerprint();
        let tour = Tour::of(self.series.iter().position(|&track| track == print)?)?;
        let now = self.standings()[tour];
        if now.done(tour) && !before[tour].done(tour) {
            let what = TOURS.get(tour + 1).map_or_else(
                || "A medal on every track of the last tour".to_owned(),
                |next| format!("{} is open", next.name),
            );
            return Some((what, true));
        }
        let better = now.medal > before[tour].medal;
        Some((format!("{}: {}", TOURS[tour].name, now.line(tour)), better))
    }

    /// Keeps a run of the player's; whether it is the best.
    fn keep_run(&mut self, run: &Recording, medal: usize) -> bool {
        let Some(Wanted::Own(id)) = self.ready.as_ref().map(|ready| ready.wanted.clone()) else {
            return self.records.take(run, medal);
        };
        match self.shelf.take(id, run, medal) {
            Ok(best) => best,
            Err(why) => {
                self.say(format!("The run is not kept: {why}"));
                true
            }
        }
    }

    /// Works on the track for `time`.
    pub fn prepare(&mut self, gpu: &mut Gpu, time: Duration) {
        let waiting = self.waiting.as_ref().map(|ready| &ready.track);
        let known = waiting.or_else(|| self.preparing.as_ref()?.course());
        if let Some(track) = known.cloned() {
            let there = self.travel(gpu, track.lies());
            if there && let Some(ready) = self.waiting.take() {
                return self.arrive(gpu, ready);
            }
            if there && self.built != Some((track.fingerprint(), u64::MAX)) {
                let Some(wanted) = self.preparing.as_ref().map(|p| p.wanted.clone()) else {
                    return;
                };
                return self.set_up(gpu, &wanted, &track);
            }
        }
        if self.waiting.is_some() {
            return;
        }
        let Some(preparing) = &mut self.preparing else {
            return;
        };
        match preparing.work(time) {
            Ok(Some(ready)) => self.waiting = Some(ready),
            Ok(None) => {}
            Err(why) => {
                self.preparing = None;
                self.say(why);
                if let Some(ready) = self.ready.take() {
                    self.arrive(gpu, ready);
                } else {
                    self.want(Wanted::Series(0));
                }
            }
        }
    }

    fn tick(&mut self, world: &mut World) {
        let Some(player) = &mut self.player else {
            return;
        };
        let mut pedals = match &self.driver {
            Some(driver) => driver.drive(&player.run.car, &player.run.motion()),
            None => {
                let gain = self.settings.share(Setting::Stick);
                let (steer, throttle, brake) = self.controls.drive(gain);
                Pedals::new(steer, throttle, brake)
            }
        };
        pedals.respawn = std::mem::take(&mut self.respawn);
        let was = player.now;
        let events = player.tick(pedals);
        if player.run.started() {
            if player.run.finished.is_none() || events.iter().any(finished) {
                self.log.push(pedals);
                self.trail.note(&player.run, pedals, &events);
            }
            let tick = player.run.ticks_driven().saturating_sub(1) as usize;
            for ghost in &mut self.ghosts {
                let pedals = ghost.recording.controls.get(tick).copied();
                ghost.driven.tick(pedals.unwrap_or_default());
            }
        }
        let now_ms = f64::from(self.time) * 1000.0;
        for &event in &events {
            if let Some(sounds) = &mut self.sounds {
                sounds.event(event, now_ms);
            }
            self.happened(world, event, &was);
        }
        self.throw(world, &events);
        if let Some(player) = &self.player {
            let course = &player.run.course;
            let along = player.run.car.along;
            let on = course.begins.partition_point(|&from| from <= along);
            // The other axle may stand on the next piece or still on the last.
            let near = on.saturating_sub(2)..(on + 1).min(course.parts.len());
            let stage = &self.stage;
            let drawn = |at, normal| {
                let mut parts = course.parts[near.clone()].iter();
                parts.find_map(|part| stage.drawn(part, at, normal))
            };
            let wheels = &player.run.car.wheels;
            self.marks.roll(wheels, player.now.velocity, drawn);
        }
    }

    fn against(&self, number: usize, ticks: u32) -> Option<i64> {
        let recording = &self.ghosts.first()?.recording;
        let theirs = recording.splits.get(number).copied();
        Some(i64::from(ticks) - i64::from(theirs.unwrap_or(recording.time)))
    }

    /// Where the most time went against the first ghost between two checkpoints, or on all of the way.
    fn why(&self, from: Option<usize>, to: Option<usize>) -> Option<Why> {
        let course = &self.ready.as_ref()?.course;
        let gate = |number: usize| course.gates.get(number).map(|gate| gate.along);
        let from = from.and_then(gate).unwrap_or(0.0);
        let end = course.finish().map_or(course.length, |gate| gate.along);
        let to = to.and_then(gate).unwrap_or(end);
        self.watch.as_ref()?.against(&self.trail, from, to)
    }

    fn happened(&mut self, world: &mut World, event: Event, was: &Shown) {
        match event {
            Event::Split(number, ticks) => {
                let split = Split {
                    number,
                    ticks,
                    against: self.against(number, ticks),
                    why: self.why(number.checked_sub(1), Some(number)),
                };
                self.splits.push(split.clone());
                self.split = Some((split, SPLIT));
            }
            Event::Finished(ticks) => self.finish(ticks),
            Event::Missed(Pad::Askew) => self.say("Too slanted for the pad"),
            Event::Missed(Pad::Beside) => self.say("Only half on the pad"),
            Event::Landed(landing) => self.landed(landing),
            Event::Missing(1) => self.say("One checkpoint is missing"),
            Event::Missing(count) => self.say(format!("{count} checkpoints are missing")),
            Event::PutBack => {
                if was.at.y < DROWNED + 1.5 {
                    let dry = self.lies == Some(Biome::Canyon);
                    self.effects.plunge(world, was.at, was.velocity, dry);
                }
                if let Some(player) = &self.player {
                    self.camera.snap(&subject(&player.now, true, 0.0));
                }
            }
            _ => {}
        }
    }

    /// Says what a landing cost and which foot would have spared it.
    fn landed(&mut self, landing: Landing) {
        let lost = landing.lost * 3.6;
        if lost >= 4.0 && landing.off > 0.0 {
            self.say(format!(
                "Nose too high, {lost:.0} km/h lost: off the gas before the road"
            ));
        } else if lost >= 4.0 {
            self.say(format!(
                "Nose too low, {lost:.0} km/h lost: gas lifts it before the road"
            ));
        } else if landing.air > 0.6 {
            self.say("Clean landing");
        }
    }

    fn finish(&mut self, ticks: u32) {
        let last = Split {
            number: usize::MAX,
            ticks,
            against: self.against(usize::MAX, ticks),
            why: self.why(self.splits.len().checked_sub(1), None),
        };
        let whom = self.ghosts.first().map(|ghost| {
            let name = ghost.name.replace("Your", "your");
            name.replace("The ", "the ")
        });
        let most = whom.zip(self.why(None, None));
        let (Some(ready), Some(player)) = (&self.ready, &self.player) else {
            return;
        };
        let mut best = None;
        // The machine driver's runs are not the player's.
        let recording = Recording::of(&player.run, &ready.track, self.log.clone());
        let whole = recording.is_some();
        let tours = self.standings();
        let before = self.best.map(|(before, _)| before);
        let medal = self.medal(ticks);
        if self.driver.is_none()
            && let Some(run) = recording
            && before.is_none_or(|before| ticks < before)
            && self.keep_run(&run, medal)
        {
            best = Some(before.map(|before| before - ticks));
        }
        // On an own track the new time may set the medals.
        let medal = if whole { self.medal(ticks) } else { 0 };
        if best.is_some() {
            self.best = Some((ticks, medal));
            if let Some(run) = self.best_run() {
                self.keep_run(&run, medal);
            }
        }
        let mut news = Vec::new();
        if self.driver.is_none() && whole {
            news.extend(self.fight(ticks));
            if let (Some(Wanted::Day(day)), Some((time, medal))) =
                (self.ready.as_ref().map(|r| r.wanted.clone()), self.best)
            {
                self.feats.drove(day, time, medal);
            }
            news.extend(self.news(&tours));
        }
        let mut splits = self.splits.clone();
        splits.push(last);
        self.result = Some(hud::Result {
            ticks,
            medal,
            best,
            splits,
            most,
            news,
        });
    }

    /// What the wheels throw up, and what flies where the body scrapes.
    fn throw(&mut self, world: &mut World, events: &[Event]) {
        let Some(player) = &self.player else { return };
        let (run, velocity) = (&player.run, player.now.velocity);
        let car = &run.car;
        self.effects.roll(world, &car.wheels, velocity, TICK);
        let landing = events.iter().find_map(|event| match event {
            Event::Landed(landing) => Some(landing.air.min(1.5) / 1.5),
            _ => None,
        });
        if let Some(hard) = landing {
            self.effects.land(world, &car.wheels, velocity, hard);
        }
        let hit = events.iter().find_map(|event| match event {
            Event::Hit(blow) => Some((blow * 3.0).min(40.0) as u32),
            _ => None,
        });
        if !car.scraping && hit.is_none() {
            return;
        }
        // It scrapes along the rail it is nearer to, or on its belly in the middle of the road.
        let frame = run.course.at(car.along);
        let (right, up) = (vec3(frame.right()), vec3(frame.up));
        let off = (player.now.at - vec3(frame.at)).dot(right);
        let shown = &player.now;
        let turned = shown.ahead().dot(right) * off.signum() > 0.0;
        let own = effects::corner(off.signum() * shown.up().dot(up).signum(), turned);
        let rail = off.abs() > frame.half - 2.5;
        let (at, normal) = if rail {
            (shown.at + shown.turn * own, right * -off.signum())
        } else {
            (shown.at + shown.turn * own.with_y(0.08), up)
        };
        let count = hit.unwrap_or(0) + u32::from(car.scraping) * 5;
        self.effects.sparks(world, at, normal, velocity, count);
    }

    fn view(&mut self, share: f32) -> View {
        if let Some(builder) = self.builder.as_ref().filter(|_| self.building) {
            return builder.crane.view();
        }
        let (middle, reach) = self.bounds;
        if self.options.overview {
            let eye = middle + Vec3::new(reach * 0.45, reach * 1.75, reach * 0.95);
            return View::level(eye, middle + Vec3::new(0.06, 0.0, 0.14) * reach, 0.85);
        }
        let Some(player) = &self.player else {
            // Around the track while it is made ready.
            let turn = self.time * 0.12;
            let far = reach.max(120.0) * 1.25;
            let eye = middle + Vec3::new(turn.sin() * far, 60.0 + reach * 0.3, turn.cos() * far);
            return View::level(eye, middle, 0.95);
        };
        let shown = player.at(share);
        let car = &player.run.car;
        let grounded = !car.flying();
        let dirt = car
            .wheels
            .iter()
            .any(|w| w.grounded() && w.surface == Surface::Dirt);
        let subject = subject(&shown, grounded, f32::from(dirt));
        if self.camera.mount == Mount::Beside {
            let course = &player.run.course;
            let far = subject.position.distance(self.camera.post);
            let gone = (self.camera.post - subject.position).dot(subject.velocity) < 0.0;
            if self.camera.post == Vec3::ZERO || far > 90.0 || (gone && far > 45.0) {
                let frame = course.at((car.along + 50.0).min(course.length));
                self.camera.post = vec3(frame.at + frame.right() * 17.0) + Vec3::Y * 6.0;
            }
        }
        self.camera.rush = self.settings.share(Setting::Rush);
        self.camera.follow(&subject, self.frame)
    }

    /// Plays without the gamepads that are plugged in.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn leave_gamepads(&mut self) {
        (self.controls.listens, self.tools.listens) = (false, false);
    }

    /// Lets the camera follow for a frame that is not drawn.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn follow(&mut self) {
        self.view(0.0);
    }

    /// Where the button of this name is.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn button(&self, name: &str) -> Option<Vec2> {
        let mut buttons = self.hud.buttons();
        let button = buttons.find(|(button, _)| format!("{button:?}") == name)?;
        Some(button.1)
    }

    /// Draws a frame.
    ///
    /// # Errors
    ///
    /// If the GPU is gone.
    pub fn draw(&mut self, gpu: &mut Gpu) -> Result<(), String> {
        let size = Vec2::new(gpu.size().0 as f32, gpu.size().1 as f32);
        self.size = size;
        let share = (self.owed / TICK).clamp(0.0, 1.0);
        let view = self.view(share);
        let paint = usize::try_from(self.settings.percent(Setting::Paint)).unwrap_or(0);
        let paint = paint.min(SKINS.len() - 1);
        let mut cars = Vec::new();
        let mut passed: Vec<Spot> = Vec::new();
        if self.building {
            if let Some(builder) = &self.builder {
                self.stage
                    .paint(|i| builder.tint(i), |i| builder.tint_prop(i));
                self.stage.lay_over(&mut gpu.world, &builder.overlay());
            }
        } else if let Some(player) = &self.player {
            let own = player.at(share);
            // From the bonnet the own car would only be in the way.
            if self.camera.mount != Mount::Bonnet || self.options.overview {
                cars.push((own, Coat::Skin(paint)));
            }
            for ghost in &self.ghosts {
                let shown = ghost.driven.at(share);
                // One right in the way would hide the road.
                if shown.at.distance(view.eye) > 4.0 {
                    cars.push((shown, Coat::Ghost(ghost.paint)));
                }
            }
            let parts = player.run.course.parts.iter();
            let gates = parts.filter(|part| part.piece().role == Role::Gate);
            passed = gates
                .map(|gate| gate.at)
                .take(player.run.splits.len())
                .collect();
        }
        self.stage.passed(&passed);
        self.stage
            .show(&mut gpu.world, &cars, (view.eye, view.fov), self.time);
        let moving = self.menu.is_none() && self.preparing.is_none() && !self.building;
        // In the menu all of it hangs in the air.
        if self.menu.is_none() {
            gpu.pass(self.frame);
        }
        self.marks.show(&mut gpu.world);
        self.lay_out(size, SKINS[paint], &view);
        self.sound(&view, moving);
        let mut scene = scene(&view, self.stage.light());
        scene.time = self.time;
        gpu.render(&mut scene, self.hud.items())
    }

    fn sound(&mut self, view: &View, moving: bool) {
        let Some(sounds) = &mut self.sounds else {
            return;
        };
        let hum = self.player.as_ref().filter(|_| moving).map(|player| {
            let car = &player.run.car;
            let scrub = |surface: Surface| {
                let wheels = car
                    .wheels
                    .iter()
                    .filter(|w| w.grounded() && w.surface == surface);
                wheels.map(|wheel| wheel.scrub).fold(0.0, f32::max)
            };
            let speed = player.now.velocity.length();
            let on_dirt = car
                .wheels
                .iter()
                .any(|w| w.grounded() && w.surface == Surface::Dirt);
            Hum {
                speed,
                throttle: car.throttle,
                skid: scrub(Surface::Tarmac).max(0.4 * scrub(Surface::Ice)),
                gravel: if on_dirt {
                    speed.min(3.0) + scrub(Surface::Dirt)
                } else {
                    0.0
                },
                flying: car.flying(),
            }
        });
        sounds.hum(hum, self.frame, f64::from(self.time) * 1000.0);
        sounds.pump(view.eye, view.right());
    }

    fn lay_out(&mut self, size: Vec2, paint: &str, view: &View) {
        let wanted = match (&self.preparing, &self.ready) {
            (Some(preparing), _) => Some(&preparing.wanted),
            (None, ready) => ready.as_ref().map(|ready| &ready.wanted),
        };
        let name = match (&self.preparing, &self.ready) {
            (None, Some(ready)) => ready.name.clone(),
            _ => wanted.map(Wanted::name).unwrap_or_default(),
        };
        let note = match (&self.preparing, &self.ready) {
            (Some(_), _) | (_, None) => String::new(),
            (None, Some(ready)) => self.note(ready),
        };
        let tracks = self.menu == Some(Tab::Tracks);
        let tours = if tracks {
            self.tour_rows(wanted)
        } else {
            Vec::new()
        };
        let today = tracks.then(|| self.today(wanted));
        let run = self.player.as_ref().map(|player| &player.run);
        let along = |run: &Run| run.car.along / run.course.length;
        let ghosts: Vec<(Vec3, f32)> = self
            .ghosts
            .iter()
            .map(|ghost| (ghost.paint, along(&ghost.driven.run)))
            .collect();
        let medals = self.medals().filter(|_| self.preparing.is_none());
        let own = match self.menu {
            Some(Tab::Build) => self.own_rows(),
            _ => Vec::new(),
        };
        let building = self.builder.as_ref().filter(|_| self.building);
        let building = building.map(|builder| Building {
            builder,
            view,
            own: self.own_run().map(|run| run.time),
            around: self.around,
        });
        let told = Told {
            name: &name,
            note: &note,
            preparing: self.preparing.as_ref().map(|preparing| preparing.share),
            ticks: run.map_or(0, Run::ticks),
            started: run.is_some_and(Run::started),
            split: self
                .split
                .as_ref()
                .map(|(split, left)| (split.clone(), (left * 2.0).min(1.0))),
            checkpoints: run.map_or((0, 0), |run| (run.splits.len(), run.course.checkpoints())),
            speed: self
                .player
                .as_ref()
                .map_or(0.0, |p| p.now.velocity.length()),
            progress: run.map_or(0.0, along),
            ghosts: &ghosts,
            medals: medals.map(|medals| medals.times),
            pilot: self.over_gold(),
            best: self.best.map(|(time, _)| time),
            rival: self.ghosts.first().map_or("Nobody", |ghost| &ghost.name),
            result: self.result.as_ref(),
            notice: self
                .notice
                .as_ref()
                .map(|(text, left)| (text.as_str(), left.min(1.0))),
            menu: self.menu,
            tours: &tours,
            today: today.as_ref(),
            typed: match &self.typing {
                Some(Typing::Seed(typed)) => Some(typed),
                _ => None,
            },
            paint,
            binding: self.binding,
            pointer: self.pointer,
            controls: if self.building {
                &self.tools
            } else {
                &self.controls
            },
            settings: &self.settings,
            building,
            own: &own,
            page: self.page,
            naming: match &self.typing {
                Some(Typing::Name(id, name)) => Some((*id, name)),
                _ => None,
            },
            doomed: self.doomed,
            on_own: self.on_own(),
        };
        self.hud.lay_out(&told, size, self.density);
    }

    /// The tours for the menu.
    fn tour_rows(&self, driven: Option<&Wanted>) -> Vec<TourRow<'static>> {
        let times = self.series_times();
        let standings = tours::standings(&times);
        let row = |(tour, standing): (usize, &Standing)| {
            let open = self.open_tour(tour);
            let shown = Standing { open, ..*standing };
            let tracks = TOURS[tour].tracks.clone();
            let track = |index: usize| {
                let entry = &SERIES[index];
                let best = times[index];
                let medal = best.map_or(0, |time| tours::medal(entry.times, time));
                Row {
                    index,
                    name: &entry.name,
                    line: tours::goal(entry.times, best),
                    medal,
                    driven: driven == Some(&Wanted::Series(index)),
                }
            };
            TourRow {
                name: TOURS[tour].name,
                line: shown.line(tour),
                medal: if standing.done(tour) {
                    standing.medal
                } else {
                    0
                },
                open,
                tracks: tracks.map(track).collect(),
            }
        };
        standings.iter().enumerate().map(row).collect()
    }

    /// The track of the day for the menu, and what is counted beside the tours.
    fn today(&self, driven: Option<&Wanted>) -> Today {
        let day = tours::today();
        let level = hud::level_name(tours::of_day(day).level);
        let best = self.feats.day(day);
        let line = best.map_or_else(
            || format!("{level}, the same for everybody"),
            |(time, _)| format!("{level}: {}", clock(time)),
        );
        Today {
            name: Wanted::Day(day).name(),
            line,
            medal: best.map_or(0, |(_, medal)| medal),
            driven: driven == Some(&Wanted::Day(day)),
            days: self.feats.days(),
            duels: self.feats.duels(),
        }
    }

    /// A line about the track that is driven.
    fn note(&self, ready: &Ready) -> String {
        if let Some(rival) = ready.rival() {
            let time = clock(rival.time);
            return if self.feats.won(rival.track, rival.time) {
                format!("Challenge won: {time} is beaten")
            } else {
                format!("Challenge: be faster than {time}")
            };
        }
        if !ready.fresh.whole() {
            return "A try from the middle: only runs from the start count".to_owned();
        }
        let trying = self.trial().is_some_and(|trial| !trial.done());
        match self.medals().map(|medals| medals.from) {
            _ if ready.course.finish().is_none() => "Not finished yet: the road ends".to_owned(),
            None if trying => "The drivers are trying it: medals follow".to_owned(),
            None => "No driver comes through: it has no medals yet".to_owned(),
            Some(Reference::Builder) if self.on_own() => "Your best time sets gold".to_owned(),
            Some(Reference::Builder) => "Its builder's time is gold".to_owned(),
            Some(_) => ready.note.clone(),
        }
    }

    /// What the page and its checks can read (`window.game`).
    pub fn state(&self, renderer: &str) -> String {
        let buttons: serde_json::Map<String, serde_json::Value> = self
            .hud
            .buttons()
            .map(|(button, at)| (format!("{button:?}"), serde_json::json!([at.x, at.y])))
            .collect();
        let run = self.player.as_ref().map(|player| &player.run);
        let ready = self.ready.as_ref();
        let share = |run: &Run| run.car.along / run.course.length;
        serde_json::json!({
            "renderer": renderer,
            "track": ready.map(|ready| ready.name.clone()),
            "code": ready.map(|ready| ready.track.to_text()),
            "preparing": self.preparing.as_ref().map(|preparing| preparing.share),
            "length": ready.map(|ready| ready.course.length),
            "medals": self.medals().map(|medals| medals.times),
            "mode": if self.building { "build" } else { "drive" },
            "building": self.building_state(),
            "edit_ms": self.spent.0,
            "drive_ms": self.spent.1,
            "ticks": run.map(Run::ticks),
            "ticks_per_second": TICKS,
            "started": run.map(Run::started),
            "splits": run.map(|run| run.splits.clone()),
            "finished": run.and_then(|run| run.finished),
            "progress": run.map(share),
            "along": run.map(|run| run.car.along),
            "speed": self.player.as_ref().map(|player| player.now.velocity.length()),
            "flying": run.map(|run| run.car.flying()),
            "hash": run.map(|run| format!("{:016x}", run.state_hash())),
            "ghosts": self.ghosts.iter().map(|ghost| {
                serde_json::json!([ghost.name, share(&ghost.driven.run)])
            }).collect::<Vec<_>>(),
            "best": self.best.map(|(time, _)| time),
            "news": self.result.as_ref().map(|result| {
                result.news.iter().map(|(line, _)| line.clone()).collect::<Vec<_>>()
            }),
            "told": self.result.as_ref().map(|result| {
                let whys = result.splits.iter().map(|split| &split.why);
                let most = result.most.as_ref().map(|(_, why)| why);
                std::iter::once(&most.cloned())
                    .chain(whys)
                    .map(|why| why.as_ref().map(|why| (why.ticks, why.text.clone())))
                    .collect::<Vec<_>>()
            }),
            "pilot": ready.and_then(|ready| ready.piloted()).map(|run| run.time),
            "pilot_learns": ready.and_then(|ready| ready.pilot.as_ref()).map(|search| search.share()),
            "duels": self.feats.duels(),
            "link": self.link,
            "medal": self.result.as_ref().map(|result| result.medal),
            "notice": self.notice.as_ref().map(|(text, _)| text),
            "menu": self.menu.map(|tab| format!("{tab:?}")),
            "camera": self.camera.mount.name(),
            "land": self.lies.map(Biome::id),
            "frame_ms": self.frame * 1000.0,
            "buttons": buttons,
        })
        .to_string()
    }
}

fn finished(event: &Event) -> bool {
    matches!(event, Event::Finished(_))
}

fn subject(shown: &Shown, grounded: bool, rough: f32) -> Subject {
    Subject {
        position: shown.at,
        ahead: shown.ahead(),
        up: shown.up(),
        velocity: shown.velocity,
        grounded,
        rough,
    }
}

/// `4711.3` is seed 4711 at the third level; without a level it is the middle one.
fn read_seed(typed: &str) -> Option<TrackId> {
    let (seed, level) = typed.split_once('.').unwrap_or((typed, "3"));
    let level = level.parse::<u8>().unwrap_or(3).clamp(1, LEVELS) - 1;
    let seed = seed.parse::<u32>().ok()?;
    Some(TrackId { seed, level })
}

fn grading() -> ColorGrading {
    let section = ColorGradingSection {
        saturation: 1.18,
        contrast: 1.04,
        ..ColorGradingSection::default()
    };
    ColorGrading::with_identical_sections(ColorGradingGlobal::default(), section)
}

/// The light of a baked land, or without one that of the coast: a clear morning, the sun over the
/// sea.
fn scene(view: &View, light: Option<&Light>) -> Scene {
    let (way, color, illuminance) = match light {
        Some(light) => {
            let lux = light.sunlight.max_element();
            (light.sun, light.sunlight / lux, lux)
        }
        None => (SUN.normalize(), Vec3::new(1.0, 0.92, 0.80), 44_000.0),
    };
    let fill = light.map_or(Vec3::new(7_400.0, 8_800.0, 10_000.0), |light| light.fill);
    let haze = FogFalloff::Linear {
        start: models::CLEAR,
        end: models::HAZY,
    };
    let air = match light {
        // The pictures of a baked land hold its air already.
        Some(_) => None,
        None => Some((models::HAZE, haze)),
    };
    Scene {
        camera: Lens {
            eye: view.eye,
            target: view.eye + view.ahead,
            up: view.over(),
            fov_y: view.fov,
            near: 0.25,
            ev100: EV100,
            shadow_filter: ShadowFilter::Gaussian,
            tonemapping: Tonemapping::AcesFitted,
        },
        clear_color: models::HAZE,
        sun: Some(Sun {
            direction: way,
            color,
            illuminance,
            shadows: Some(SunShadows {
                first_cascade_far_bound: 26.0,
                max_distance: 320.0,
                min_caster_texels: 1.0,
                ..SunShadows::default()
            }),
        }),
        moon: None,
        sky: None,
        point_lights: Vec::new(),
        spot_lights: Vec::new(),
        shadow_maps: ShadowMapSizes::default(),
        ambient: Ambient {
            color: fill / fill.max_element(),
            brightness: fill.max_element(),
        },
        environment: light.map(|light| light.around.clone()),
        fog: air.map(|(color, falloff)| Fog {
            color: color.extend(1.0),
            falloff,
            ..Fog::default()
        }),
        overlay: Vec::new(),
        time: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jump_course() -> Run {
        let mut builder = race_master_sim::track::Builder::new(8);
        for piece in [
            "start",
            "straight-2",
            "jump-1",
            "straight-2",
            "straight-2",
            "straight-2",
            "finish",
        ] {
            builder = builder.with(piece);
        }
        Run::new(std::sync::Arc::new(builder.track.check().unwrap()))
    }

    #[test]
    fn short_respawn_does_not_unwind_the_tyres() {
        let mut car = Driven::new(jump_course());
        let gas = Pedals::new(0.0, 1.0, 0.0);
        for _ in 0..40 {
            car.tick(gas);
        }
        let prior = car.now;
        let events = car.tick(Pedals {
            respawn: true,
            ..gas
        });
        assert!(events.contains(&Event::PutBack));
        assert!(prior.at.distance(car.now.at) < 4.0 && prior.wheels[0].1 > 0.1);
        assert_eq!(car.at(0.5).wheels, car.now.wheels);
        assert_eq!(car.at(0.5).at, car.now.at);
    }

    #[test]
    fn four_hubs_follow_the_simulation_through_slip_braking_reverse_and_a_jump() {
        use race_master_sim::car::build::WHEEL_RADIUS;
        let gas = Pedals::new(0.0, 1.0, 0.0);
        let brake = Pedals::new(0.0, 0.0, 1.0);
        let mut airborne = 0;
        let mut reverse = 0;
        let mut sliding = 0;
        let mut braking = 0;
        let mut travel = (f32::MAX, f32::MIN);
        for jump in [false, true] {
            let mut run = jump_course();
            if jump {
                run.put(run.course.begins[2] - 8.0, 65.0);
            }
            let mut control = run.clone();
            let mut car = Driven::new(run);
            for tick in 0..440 {
                let input = if jump || tick < 115 { gas } else { brake };
                let before = car.now;
                let events = car.tick(input);
                assert_eq!(events, control.tick(input));
                assert_eq!(control.state_hash(), car.run.state_hash());
                if events.contains(&Event::PutBack) {
                    continue;
                }
                let halfway = car.at(0.5);
                let motion = car.run.motion();
                for (i, wheel) in car.run.car.wheels.iter().enumerate() {
                    assert_eq!(car.now.wheels[i], (wheel.lift, wheel.turned));
                    let (lift, turn) = before.wheels[i];
                    let expected = 0.5 * (lift + wheel.lift);
                    let angle = turn + 0.5 * (wheel.turned - turn);
                    let matrix = halfway.wheel(i);
                    let hub = crate::models::vec3(race_master_sim::car::build::hub(i));
                    assert!(
                        matrix
                            .transform_point3(Vec3::ZERO)
                            .distance(hub + Vec3::Y * expected)
                            < 0.00001
                    );
                    let steering = if i < 2 { -halfway.steer } else { 0.0 };
                    let rim = render_engine::glam::Quat::from_rotation_y(steering)
                        * Vec3::new(0.0, angle.cos(), -angle.sin());
                    assert!(matrix.transform_vector3(Vec3::Y).distance(rim) < 0.0001);
                    travel.0 = travel.0.min(wheel.lift);
                    travel.1 = travel.1.max(wheel.lift);
                    if !wheel.grounded() {
                        airborne += 1;
                        continue;
                    }
                    if wheel.spin < -1.0 && motion.forwards() < -1.0 {
                        reverse += 1;
                    }
                    if input.brake > 0 && motion.forwards() > 2.0 && wheel.spin > 0.0 {
                        braking += 1;
                    }
                    if wheel.slip > 1.0
                        && (wheel.spin * WHEEL_RADIUS - motion.forwards()).abs() > 0.5
                    {
                        sliding += 1;
                    }
                }
            }
        }
        println!(
            "Wheel samples in air {airborne}, reversing {reverse}, sliding {sliding}, braking {braking}, travel {travel:?}"
        );
        assert!(
            airborne > 0 && reverse > 0 && sliding > 0 && braking > 0 && travel.1 - travel.0 > 0.1
        );
    }

    #[test]
    fn options_name_a_track() {
        let read = |values: &[(&str, &str)]| {
            Options::read(|name| {
                let value = values.iter().find(|(n, _)| *n == name);
                value.map(|(_, value)| (*value).to_owned())
            })
        };
        assert!(read(&[]).wanted.is_none());
        let options = read(&[("seed", "12"), ("level", "5"), ("drive", "gold")]);
        let id = TrackId { seed: 12, level: 4 };
        assert_eq!(options.wanted, Some(Wanted::Seed(id)));
        assert_eq!(options.driven_by, Some(2));
        assert_eq!(read(&[("drive", "pilot")]).driven_by, Some(3));
        let series = read(&[("track", "1")]).wanted;
        assert_eq!(series, Some(Wanted::Series(0)));
        assert!(read(&[("track", "0")]).wanted.is_none());
        let day = read(&[("day", "2026-12-27")]).wanted;
        assert_eq!(day, Some(Wanted::Day(20_814)));
        assert!(read(&[("day", "2026-02-30")]).wanted.is_none());
    }

    #[test]
    fn a_typed_seed_may_name_its_level() {
        let id = |seed, level| Some(TrackId { seed, level });
        assert_eq!(read_seed("4711.3"), id(4711, 2));
        assert_eq!(read_seed("4711"), id(4711, 2));
        assert_eq!(read_seed("4711.9"), id(4711, 4));
        assert_eq!(read_seed(""), None);
    }
}
