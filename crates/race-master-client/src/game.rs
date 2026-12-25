//! The game as it is played: input to ticks, ticks to a picture. The simulation runs at its own
//! rate; what is shown lies between its last two states. Ghosts are runs like the player's, driven
//! by the controls of a stored run.

use crate::audio::{Hum, Sounds};
use crate::camera::{Camera, Mount, Subject, View};
use crate::controls::{self, Controls};
use crate::effects::Effects;
use crate::gpu::Gpu;
use crate::hud::{self, Button, Hud, MEDAL_NAMES, Row, Shown as Told, Split, Tab};
use crate::kit::SKINS;
use crate::models::{self, vec3};
use crate::prepare::{Preparing, Ready, Wanted};
use crate::records::Records;
use crate::settings::{Setting, Settings};
use crate::stage::{Coat, SUN, Shown, Stage};
use crate::store::{self, Kept};
use race_master_sim::car::Controls as Pedals;
use race_master_sim::driver::{Driver, SKILLS};
use race_master_sim::generate::{LEVELS, TrackId};
use race_master_sim::replay::{Recording, Refusal};
use race_master_sim::run::{Event, Run};
use race_master_sim::series::SERIES;
use race_master_sim::surface::Surface;
use race_master_sim::track::Course;
use race_master_sim::{TICK, TICKS};
use render_engine::glam::{Mat4, Vec2, Vec3};
use render_engine::grading::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use render_engine::scene::{
    Ambient, Camera as Lens, Fog, FogFalloff, Scene, ShadowFilter, ShadowMapSizes, Sun, SunShadows,
    Tonemapping,
};
use web_time::Duration;
use winit::keyboard::KeyCode;

/// How much of a frame getting a track ready may take.
const WORK: Duration = Duration::from_millis(14);
/// Seconds a notice and a split stay.
const NOTICE: f32 = 4.0;
const SPLIT: f32 = 2.6;

/// How the program was asked to start.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Which track; the first of the series otherwise.
    pub wanted: Option<Wanted>,
    /// The machine driver of this skill holds the wheel.
    pub driven_by: Option<usize>,
    pub mount: Option<Mount>,
    /// The longest a frame may last for the game (seconds): a check whose frames take a second
    /// still drives in time.
    pub catch_up: Option<f32>,
    /// Shows the whole track instead of the car.
    pub overview: bool,
}

impl Options {
    /// Reads them from named values: the page's address, or the command line.
    pub fn read(value: impl Fn(&str) -> Option<String>) -> Self {
        let number = |name: &str| value(name)?.parse::<u32>().ok();
        let level = number("level").map(|level| level.clamp(1, u32::from(LEVELS)) as u8 - 1);
        let text = value("code").map(Wanted::Text);
        let seed = number("seed").or_else(|| level.map(|_| crate::any_seed()));
        let seed = seed.map(|seed| {
            let level = level.unwrap_or(2);
            Wanted::Seed(TrackId { seed, level })
        });
        let series = number("track").and_then(|track| (track as usize).checked_sub(1));
        let series = series.filter(|&track| track < SERIES.len());
        let skill = value("drive").and_then(|name| {
            let named = |skill: &&str| skill.eq_ignore_ascii_case(&name);
            SKILLS
                .iter()
                .map(|skill| skill.name)
                .position(|s| named(&s))
        });
        Self {
            wanted: text.or(seed).or(series.map(Wanted::Series)),
            driven_by: skill,
            mount: value("view").and_then(|name| Mount::named(&name)),
            catch_up: value("catchup").and_then(|most| most.parse().ok()),
            overview: value("view").is_some_and(|name| name == "over"),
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
    const ALL: [Self; 6] = [
        Self::Next,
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

pub struct Game {
    controls: Controls,
    settings: Settings,
    records: Records,
    sounds: Option<Sounds>,
    hud: Hud,
    stage: Stage,
    effects: Effects,
    camera: Camera,
    preparing: Option<Preparing>,
    ready: Option<Ready>,
    /// The track that stands on the stage.
    built: Option<u64>,
    /// Middle and reach of what is on the stage.
    bounds: (Vec3, f32),
    player: Option<Driven>,
    log: Vec<Pedals>,
    ghosts: Vec<Ghost>,
    choice: Choice,
    driver: Option<Driver>,
    options: Options,
    splits: Vec<Split>,
    split: Option<(Split, f32)>,
    result: Option<hud::Result>,
    /// Best time and medal here.
    best: Option<(u32, usize)>,
    series: Vec<(u64, Row)>,
    menu: Option<Tab>,
    typed: Option<String>,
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

fn bounds(course: &Course) -> (Vec3, f32) {
    let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut along = 0.0;
    while along < course.length {
        let at = vec3(course.at(along).at);
        (low, high) = (low.min(at), high.max(at));
        along += 8.0;
    }
    ((low + high) / 2.0, (high - low).with_y(0.0).length() / 2.0)
}

/// The medal for a time, 0 to 3.
fn medal(runs: &[Recording], ticks: u32) -> usize {
    runs.iter().filter(|run| ticks <= run.time).count()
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
            controls: Controls::new(profile),
            settings: Settings::open(kept),
            records: Records::open(kept),
            sounds,
            hud: Hud::default(),
            stage: Stage::new(&mut gpu.world, kit)?,
            effects: Effects::new(&mut gpu.world),
            camera,
            preparing: None,
            ready: None,
            built: None,
            bounds: (Vec3::new(0.0, 20.0, 0.0), 200.0),
            player: None,
            log: Vec::new(),
            ghosts: Vec::new(),
            choice: Choice::default(),
            driver: None,
            splits: Vec::new(),
            split: None,
            result: None,
            best: None,
            series: Vec::new(),
            menu: None,
            typed: None,
            binding: None,
            notice: None,
            pointer: Vec2::ZERO,
            density: 1.0,
            owed: 0.0,
            time: 0.0,
            frame: 0.0,
            respawn: false,
            options,
        };
        game.series = SERIES
            .iter()
            .map(|entry| {
                let row = Row {
                    name: entry.name.clone(),
                    best: None,
                    driven: false,
                };
                (entry.track().fingerprint(), row)
            })
            .collect();
        let first = game.options.wanted.clone();
        game.want(first.unwrap_or(Wanted::Series(0)));
        Ok(game)
    }

    pub fn controls(&mut self) -> &mut Controls {
        &mut self.controls
    }

    pub fn set_density(&mut self, density: f32) {
        self.density = density;
    }

    pub fn point(&mut self, at: Vec2) {
        self.pointer = at;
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

    #[cfg(not(target_arch = "wasm32"))]
    pub fn is_ready(&self) -> bool {
        self.preparing.is_none()
    }

    fn say(&mut self, what: impl Into<String>) {
        self.notice = Some((what.into(), NOTICE));
    }

    /// Goes to another track.
    fn want(&mut self, wanted: Wanted) {
        self.menu = None;
        self.typed = None;
        match Preparing::new(wanted) {
            Ok(preparing) => self.preparing = Some(preparing),
            Err(why) => {
                self.say(why);
                if self.ready.is_none() && self.preparing.is_none() && !SERIES.is_empty() {
                    self.preparing = Preparing::new(Wanted::Series(0)).ok();
                }
            }
        }
    }

    fn next_track(&mut self) {
        let now = self.ready.as_ref().map(|ready| ready.wanted.clone());
        let wanted = match now {
            Some(Wanted::Series(index)) => Wanted::Series((index + 1) % SERIES.len()),
            Some(Wanted::Seed(id)) => Wanted::Seed(TrackId {
                seed: id.seed.wrapping_add(1),
                ..id
            }),
            _ => Wanted::Series(0),
        };
        self.want(wanted);
    }

    fn arrive(&mut self, gpu: &mut Gpu, ready: Ready) {
        let fingerprint = ready.track.fingerprint();
        if self.built != Some(fingerprint) {
            self.build(gpu, &ready.course, fingerprint);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::remember(&ready.wanted.parameters());
        self.best = self.records.of(fingerprint);
        if let Err(Refusal::OtherVersion) = self.records.run(fingerprint) {
            self.say("Your best here is from an older version of the game and does not count now");
            self.best = None;
        }
        let skill = self.options.driven_by.map(|skill| SKILLS[skill]);
        self.driver = skill.map(|skill| Driver::new(&ready.course, skill));
        self.ready = Some(ready);
        self.preparing = None;
        self.start_over();
    }

    fn build(&mut self, gpu: &mut Gpu, course: &Course, fingerprint: u64) {
        self.effects.clear();
        self.player = None;
        self.ghosts.clear();
        self.stage.build(
            &mut gpu.world,
            course,
            fingerprint as u32 ^ (fingerprint >> 32) as u32,
        );
        self.bounds = bounds(course);
        self.built = Some(fingerprint);
    }

    /// Back to the start line, at once.
    fn start_over(&mut self) {
        let Some(ready) = &self.ready else { return };
        let player = Driven::new(ready.fresh.clone());
        let fingerprint = ready.track.fingerprint();
        let own = self.records.run(fingerprint).ok().flatten();
        let own = own.map(|run| ("Your best".to_owned(), run, Vec3::splat(0.8)));
        let of = |medal: usize| {
            let paint = [
                Vec3::new(0.60, 0.25, 0.08),
                Vec3::new(0.55, 0.62, 0.68),
                Vec3::new(0.95, 0.62, 0.05),
            ][medal - 1];
            (
                MEDAL_NAMES[medal].to_owned(),
                ready.runs[medal - 1].clone(),
                paint,
            )
        };
        let chosen: Vec<_> = match self.choice {
            Choice::Next => {
                let next = self.best.map_or(1, |(_, medal)| medal + 1);
                let next = (next <= 3).then(|| of(next));
                next.into_iter().chain(own).collect()
            }
            Choice::Medal(medal) => vec![of(medal)],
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
        self.log.clear();
        self.splits.clear();
        self.split = None;
        self.result = None;
        self.owed = 0.0;
        self.respawn = false;
        self.effects.clear();
        self.camera.snap(&subject(&shown, true, 0.0));
    }

    pub fn press(&mut self, at: Vec2) -> bool {
        let Some(button) = self.hud.button(at) else {
            return false;
        };
        self.binding = None;
        match button {
            Button::Panel => {}
            Button::Action(action) => self.act(action),
            Button::Series(index) => self.want(Wanted::Series(index)),
            Button::Any(level) => self.want(Wanted::Seed(TrackId {
                seed: crate::any_seed(),
                level,
            })),
            Button::Seed => self.typed = Some(String::new()),
            Button::Tab(tab) => {
                self.menu = Some(tab);
                self.typed = None;
            }
            Button::Option(setting, steps) => self.settings.step(setting, steps),
            Button::Paint => {
                let last = self.settings.percent(Setting::Paint) + 1 == SKINS.len() as i64;
                let steps = if last { -(SKINS.len() as i64) } else { 1 };
                self.settings.step(Setting::Paint, steps);
            }
            Button::Bind(action) => self.binding = Some(action),
            Button::DefaultKeys => {
                self.controls.reset();
                store::clear(Kept::Keys);
            }
        }
        true
    }

    /// A key that is typed rather than pressed; whether it was taken.
    pub fn type_key(&mut self, code: KeyCode) -> bool {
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
        let Some(typed) = &mut self.typed else {
            return false;
        };
        let name = format!("{code:?}");
        let digit = name.strip_prefix("Digit").or(name.strip_prefix("Numpad"));
        match code {
            KeyCode::Escape => self.typed = None,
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
                self.typed = None;
                self.binding = None;
            }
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
        self.controls.poll();
        for action in self.controls.take_pressed() {
            self.act(&action);
        }
        if let Some(sounds) = &mut self.sounds {
            sounds.set_volume(self.settings.share(Setting::Volume));
        }
        if let Some((_, left)) = &mut self.notice {
            *left -= seconds;
        }
        self.notice.take_if(|(_, left)| *left <= 0.0);
        if let Some((_, left)) = &mut self.split {
            *left -= seconds;
        }
        self.split.take_if(|(_, left)| *left <= 0.0);
        if self.preparing.is_some() {
            self.prepare(gpu, WORK);
        } else if self.menu.is_none() {
            self.owed += seconds;
            while self.owed >= TICK {
                self.owed -= TICK;
                self.tick();
            }
        }
    }

    /// Works on the track for `time`.
    pub fn prepare(&mut self, gpu: &mut Gpu, time: Duration) {
        let Some(preparing) = &mut self.preparing else {
            return;
        };
        if let Some((course, fingerprint)) = preparing.course()
            && self.built != Some(fingerprint)
        {
            self.build(gpu, &course, fingerprint);
            return;
        }
        match preparing.work(time) {
            Ok(Some(ready)) => self.arrive(gpu, ready),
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

    fn tick(&mut self) {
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
            self.happened(event, &was);
        }
        self.dust();
    }

    fn against(&self, number: usize, ticks: u32) -> Option<i64> {
        let recording = &self.ghosts.first()?.recording;
        let theirs = recording.splits.get(number).copied();
        Some(i64::from(ticks) - i64::from(theirs.unwrap_or(recording.time)))
    }

    fn happened(&mut self, event: Event, was: &Shown) {
        match event {
            Event::Split(number, ticks) => {
                let split = Split {
                    number,
                    ticks,
                    against: self.against(number, ticks),
                };
                self.splits.push(split);
                self.split = Some((split, SPLIT));
            }
            Event::Finished(ticks) => self.finish(ticks),
            Event::Missing(1) => self.say("One checkpoint is missing"),
            Event::Missing(count) => self.say(format!("{count} checkpoints are missing")),
            Event::PutBack => {
                for i in 0..10 {
                    let way = Vec3::new((i as f32).sin() * 3.0, 7.0, (i as f32).cos() * 3.0);
                    let white = Vec3::new(0.75, 0.82, 0.84);
                    self.effects.puff(was.at.with_y(0.4), way, 1.1, 0.8, white);
                }
                if let Some(player) = &self.player {
                    self.camera.snap(&subject(&player.now, true, 0.0));
                }
            }
            _ => {}
        }
    }

    fn finish(&mut self, ticks: u32) {
        let (Some(ready), Some(player)) = (&self.ready, &self.player) else {
            return;
        };
        let last = Split {
            number: usize::MAX,
            ticks,
            against: self.against(usize::MAX, ticks),
        };
        let medal = medal(&ready.runs, ticks);
        let mut best = None;
        // The machine driver's runs are not the player's.
        if self.driver.is_none()
            && let Some(run) = Recording::of(&player.run, &ready.track, self.log.clone())
            && self.records.take(&run, medal)
        {
            best = Some(self.best.map(|(before, _)| before.saturating_sub(ticks)));
            self.best = Some((ticks, medal));
        }
        let mut splits = self.splits.clone();
        splits.push(last);
        self.result = Some(hud::Result {
            ticks,
            medal,
            best,
            splits,
        });
    }

    /// What the wheels throw up.
    fn dust(&mut self) {
        let Some(player) = &self.player else { return };
        let car = &player.run.car;
        let ticks = player.run.ticks_driven();
        let velocity = player.now.velocity;
        for (i, wheel) in car.wheels.iter().enumerate().skip(2) {
            if !wheel.grounded() || !(ticks + i as u32 * 4).is_multiple_of(5) {
                continue;
            }
            let (at, normal) = (vec3(wheel.contact), vec3(wheel.normal));
            let speed = velocity.length();
            match wheel.surface {
                Surface::Dirt if wheel.scrub > 1.5 || speed > 16.0 => {
                    let color = Vec3::new(0.50, 0.34, 0.20);
                    let way = velocity * 0.25 + normal * 1.6;
                    self.effects.puff(at + normal * 0.2, way, 0.55, 0.9, color);
                }
                Surface::Tarmac if wheel.slip > 1.3 && wheel.scrub > 5.0 => {
                    let way = velocity * 0.2 + normal;
                    let color = Vec3::splat(0.75);
                    self.effects.puff(at + normal * 0.2, way, 0.4, 0.7, color);
                }
                _ => {}
            }
        }
    }

    fn view(&mut self, share: f32) -> View {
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
        let share = (self.owed / TICK).clamp(0.0, 1.0);
        let view = self.view(share);
        let (tilt, ahead) = view.tilt();
        let paint = usize::try_from(self.settings.percent(Setting::Paint)).unwrap_or(0);
        let paint = paint.min(SKINS.len() - 1);
        let mut cars = Vec::new();
        if let Some(player) = &self.player {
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
            self.stage.passed(player.run.splits.len());
        }
        self.stage
            .show(&mut gpu.world, &cars, (view.eye, view.fov), tilt, self.time);
        let moving = self.menu.is_none() && self.preparing.is_none();
        let seconds = if moving { self.frame } else { 0.0 };
        self.effects.show(&mut gpu.world, seconds, tilt);
        self.lay_out(size, SKINS[paint]);
        self.sound(&view, moving);
        let mut scene = scene(&view, ahead, tilt);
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
                skid: scrub(Surface::Tarmac),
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

    fn lay_out(&mut self, size: Vec2, paint: &str) {
        let wanted = match (&self.preparing, &self.ready) {
            (Some(preparing), _) => Some(&preparing.wanted),
            (None, ready) => ready.as_ref().map(|ready| &ready.wanted),
        };
        let name = wanted.map(Wanted::name).unwrap_or_default();
        let note = wanted.map(Wanted::note).unwrap_or_default();
        if self.menu.is_some() {
            for (index, (track, row)) in self.series.iter_mut().enumerate() {
                row.best = self.records.of(*track);
                row.driven = wanted == Some(&Wanted::Series(index));
            }
        }
        let rows: Vec<Row> = self.series.iter().map(|(_, row)| row.clone()).collect();
        let run = self.player.as_ref().map(|player| &player.run);
        let along = |run: &Run| run.car.along / run.course.length;
        let ghosts: Vec<(Vec3, f32)> = self
            .ghosts
            .iter()
            .map(|ghost| (ghost.paint, along(&ghost.driven.run)))
            .collect();
        let medals = self.ready.as_ref().filter(|_| self.preparing.is_none());
        let told = Told {
            name: &name,
            note: &note,
            preparing: self.preparing.as_ref().map(|preparing| preparing.share),
            ticks: run.map_or(0, Run::ticks),
            started: run.is_some_and(Run::started),
            split: self
                .split
                .map(|(split, left)| (split, (left * 2.0).min(1.0))),
            checkpoints: run.map_or((0, 0), |run| (run.splits.len(), run.course.gates.len() - 1)),
            speed: self
                .player
                .as_ref()
                .map_or(0.0, |p| p.now.velocity.length()),
            progress: run.map_or(0.0, along),
            ghosts: &ghosts,
            medals: medals.map(|ready| std::array::from_fn(|i| ready.runs[i].time)),
            best: self.best.map(|(time, _)| time),
            rival: self.ghosts.first().map_or("Nobody", |ghost| &ghost.name),
            result: self.result.as_ref(),
            notice: self
                .notice
                .as_ref()
                .map(|(text, left)| (text.as_str(), left.min(1.0))),
            menu: self.menu,
            series: &rows,
            typed: self.typed.as_deref(),
            paint,
            binding: self.binding,
            pointer: self.pointer,
            controls: &self.controls,
            settings: &self.settings,
        };
        self.hud.lay_out(&told, size, self.density);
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
            "track": ready.map(|ready| ready.wanted.name()),
            "code": ready.map(|ready| ready.track.to_text()),
            "preparing": self.preparing.as_ref().map(|preparing| preparing.share),
            "length": ready.map(|ready| ready.course.length),
            "medals": ready.map(|ready| ready.runs.iter().map(|r| r.time).collect::<Vec<_>>()),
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
            "medal": self.result.as_ref().map(|result| result.medal),
            "notice": self.notice.as_ref().map(|(text, _)| text),
            "menu": self.menu.map(|tab| format!("{tab:?}")),
            "camera": self.camera.mount.name(),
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

/// The light of the coast: a clear morning, the sun over the sea.
fn scene(view: &View, ahead: Vec3, tilt: Mat4) -> Scene {
    Scene {
        camera: Lens {
            eye: view.eye,
            target: view.eye + ahead,
            fov_y: view.fov,
            near: 0.25,
            ev100: 12.6,
            shadow_filter: ShadowFilter::Gaussian,
            tonemapping: Tonemapping::AcesFitted,
        },
        clear_color: models::HAZE,
        sun: Some(Sun {
            direction: tilt.transform_vector3(SUN).normalize(),
            color: Vec3::new(1.0, 0.92, 0.80),
            illuminance: 44_000.0,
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
            color: Vec3::new(0.74, 0.88, 1.0),
            brightness: 10_000.0,
        },
        environment: None,
        fog: Some(Fog {
            color: models::HAZE.extend(1.0),
            falloff: FogFalloff::Linear {
                start: models::CLEAR,
                end: models::HAZY,
            },
            ..Fog::default()
        }),
        overlay: Vec::new(),
        time: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let series = read(&[("track", "1")]).wanted;
        assert_eq!(series, Some(Wanted::Series(0)));
        assert!(read(&[("track", "0")]).wanted.is_none());
    }

    #[test]
    fn a_typed_seed_may_name_its_level() {
        let id = |seed, level| Some(TrackId { seed, level });
        assert_eq!(read_seed("4711.3"), id(4711, 2));
        assert_eq!(read_seed("4711"), id(4711, 2));
        assert_eq!(read_seed("4711.9"), id(4711, 4));
        assert_eq!(read_seed(""), None);
    }

    #[test]
    fn medals_go_by_the_drivers_times() {
        let run = |time| Recording {
            track: 0,
            controls: Vec::new(),
            time,
            splits: Vec::new(),
        };
        let runs = [run(300), run(200), run(100)];
        assert_eq!([301, 300, 150, 100].map(|t| medal(&runs, t)), [0, 1, 2, 3]);
    }
}
