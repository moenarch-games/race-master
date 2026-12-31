//! The game while somebody builds: the ways between building and driving, and the player's own tracks
//! with what goes in and out of them.

use super::{Game, Medals, Typing};
use crate::build::{self, Builder, Drag, Hit, Order};
use crate::controls;
use crate::exchange;
use crate::gpu::Gpu;
use crate::hud::{Button, OwnRow, ROWS, Tab};
use crate::prepare::{Ready, Wanted};
use crate::share;
use crate::stage::{Coast, Overlay};
use race_master_sim::medals::{Reference, Trial};
use race_master_sim::replay::{Recording, clock};
use race_master_sim::track::Track;
use render_engine::glam::{Vec2, Vec3};
use web_time::Instant;
use winit::keyboard::KeyCode;

/// What the mouse does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Left,
    Right,
    Middle,
}

impl Game {
    /// The builder's own best run on the track as it is being built or driven.
    pub(super) fn own_run(&self) -> Option<Recording> {
        let builder = self.builder.as_ref()?;
        let entry = self.shelf.get(builder.id)?;
        entry.best(builder.track().fingerprint())
    }

    /// Whether the track that is driven is the builder's.
    pub(super) fn on_own(&self) -> bool {
        matches!(&self.ready, Some(ready) if matches!(ready.wanted, Wanted::Own(_)))
    }

    /// How the drivers fared on the track that is driven.
    pub(super) fn trial(&self) -> Option<&Trial> {
        if self.on_own() {
            self.builder.as_ref()?.trial.as_ref()
        } else {
            self.ready.as_ref()?.trial.as_ref()
        }
    }

    pub(super) fn medals(&self) -> Option<Medals> {
        let own = self.on_own().then(|| self.own_run()).flatten();
        self.trial()?.medals(own.map(|run| run.time))
    }

    /// Goes to building.
    fn build_on(&mut self, builder: Builder) {
        self.keep();
        self.builder = Some(builder);
        self.go_building();
    }

    fn go_building(&mut self) {
        self.building = true;
        self.menu = None;
        self.typing = None;
        self.preparing = None;
        self.controls.release_all();
        self.tools.release_all();
        self.controls.take_pressed();
        self.effects.clear();
        self.marks.clear();
        #[cfg(target_arch = "wasm32")]
        if let Some(builder) = &self.builder {
            let own = [("own", builder.id.to_string()), ("build", "1".to_owned())];
            crate::web::remember(&own, None);
        }
    }

    /// From driving to building on what is driven: the player's own track, or a copy of any other.
    pub(super) fn build_this(&mut self) {
        if self.preparing.is_some() {
            return;
        }
        if self.on_own() && self.builder.is_some() {
            return self.go_building();
        }
        let Some(ready) = &self.ready else { return };
        let name = self.shelf.name(&format!("{}, changed", ready.name));
        let builder = Builder::new(self.shelf.number(), name, ready.track.clone());
        self.build_on(builder);
        self.say("A copy of the track: the first thing you change makes it yours");
    }

    /// Opens a track of the shelf in the builder; whether it is there.
    pub(super) fn open(&mut self, id: u64) -> bool {
        if self
            .builder
            .as_ref()
            .is_some_and(|builder| builder.id == id)
        {
            return true;
        }
        self.keep();
        let Some(entry) = self.shelf.get(id) else {
            return false;
        };
        let Ok(track) = Track::from_text(&entry.text) else {
            return false;
        };
        self.builder = Some(Builder::new(id, entry.name.clone(), track));
        self.kept_at = 1;
        true
    }

    pub(super) fn new_track(&mut self) {
        let (id, name) = (self.shelf.number(), self.shelf.name("My track"));
        self.build_on(Builder::new(id, name, Builder::fresh()));
    }

    /// Opens what is not finished and came from somebody else.
    pub(super) fn go_on_with(&mut self, name: &str, track: Track) {
        let name = self.shelf.name(name);
        self.build_on(Builder::new(self.shelf.number(), name, track));
        self.say("This track is not finished: you can go on building it");
    }

    /// From building to driving, at once.
    pub(super) fn drive_own(&mut self, gpu: &mut Gpu, here: bool) {
        let from = Instant::now();
        self.keep();
        let Some(builder) = &mut self.builder else {
            return;
        };
        let Some(run) = builder.run(here) else {
            self.say("There is nothing to drive on yet");
            return;
        };
        builder.hurry();
        builder.drag(None);
        self.building = false;
        self.menu = None;
        self.stage.lay_over(&mut gpu.world, &Overlay::default());
        self.stage.paint(|_| Vec3::ONE, |_| Vec3::ONE);
        let mut ready = Ready::new(Wanted::Own(builder.id), builder.track().clone(), run, None);
        ready.name.clone_from(&builder.name);
        self.controls.release_all();
        self.controls.take_pressed();
        self.arrive(gpu, ready);
        self.spent.1 = from.elapsed().as_secs_f32() * 1000.0;
    }

    /// Opens the list, with the track that is being built as it is now.
    fn show_own(&mut self) {
        self.keep();
        self.menu = Some(Tab::Build);
    }

    /// Writes the track that is being built down, if it was changed since.
    pub(super) fn keep(&mut self) {
        let Some(builder) = &self.builder else { return };
        let (done, undone) = builder.draft.history();
        if builder.revision == self.kept_at || done + undone == 0 {
            return;
        }
        self.kept_at = builder.revision;
        let put = self.shelf.put(builder.id, &builder.name, builder.track());
        if let Err(why) = put {
            self.say(format!("The track is not kept: {why}"));
        }
    }

    /// Puts the track as it is now on the stage.
    pub(super) fn restage(&mut self, gpu: &mut Gpu) {
        let Some(builder) = &self.builder else { return };
        let to = builder.track().lies();
        // Until another land is there, the track stands where it is.
        self.travel(gpu, to);
        let Some(builder) = &self.builder else { return };
        let now = Some((builder.id, u64::from(builder.revision)));
        if self.built == now {
            return;
        }
        self.stage
            .build(&mut gpu.world, builder.track(), Coast::Open);
        self.built = now;
        self.bounds = super::bounds(&builder.track().parts);
    }

    /// Building goes on for `seconds`.
    pub(super) fn play_building(&mut self, gpu: &mut Gpu, seconds: f32) {
        let size = self.size;
        let aimed = self.hud.button(self.pointer).is_none();
        let idle = self.menu.is_none() && self.typing.is_none();
        let Some(builder) = &mut self.builder else {
            self.building = false;
            return;
        };
        if idle {
            builder.play(seconds, &self.tools, size, aimed);
        } else {
            builder.work(build::beside(seconds));
        }
        if let Some(said) = builder.said.take() {
            self.say(said);
        }
        self.restage(gpu);
        if self.builder.as_ref().is_some_and(Builder::calm) {
            self.keep();
        }
        self.send();
    }

    /// An action while building.
    pub(super) fn act_building(&mut self, gpu: &mut Gpu, action: &str) {
        if self.menu.is_some() {
            if action == controls::MENU {
                self.menu = None;
            }
            return;
        }
        let from = Instant::now();
        let Some(builder) = &mut self.builder else {
            return;
        };
        let before = builder.revision;
        let action = match action {
            // As everywhere: Shift+Z does again what Z took back.
            controls::UNDO if self.shift => controls::REDO,
            action => action,
        };
        match builder.act(action) {
            Some(Order::Menu) => self.show_own(),
            Some(Order::Drive { here }) => self.drive_own(gpu, here),
            None => self.changed(gpu, before, from),
        }
    }

    /// Shows a change at once and notes how long it took.
    fn changed(&mut self, gpu: &mut Gpu, before: u32, from: Instant) {
        if self.builder.as_ref().is_some_and(|b| b.revision != before) {
            self.restage(gpu);
            self.spent.0 = from.elapsed().as_secs_f32() * 1000.0;
        }
    }

    /// A click into the world, or the start of a drag.
    pub(super) fn click_world(&mut self, gpu: &mut Gpu, press: Press) {
        let from = Instant::now();
        let Some(builder) = &mut self.builder else {
            return;
        };
        match press {
            Press::Right => builder.drag(Some(Drag::Turn)),
            Press::Middle => builder.drag(Some(Drag::Slide)),
            Press::Left => {
                let before = builder.revision;
                builder.click(self.shift);
                self.changed(gpu, before, from);
            }
        }
    }

    /// A button of the palette, the tools or the list.
    pub(super) fn press_own(&mut self, gpu: &mut Gpu, button: Button) {
        let from = Instant::now();
        let before = self.builder.as_ref().map_or(0, |builder| builder.revision);
        if let Some(builder) = &mut self.builder {
            match button {
                Button::Tile(piece) => builder.take_piece(piece),
                Button::Thing(kind) => builder.take_thing(kind),
                Button::Harder => builder.harder(),
                Button::Land(biome) => builder.lie(biome),
                _ => {}
            }
        }
        match button {
            Button::Tile(_) | Button::Land(_) => self.changed(gpu, before, from),
            Button::Around(around) => {
                self.around = around;
                if let Some(builder) = &mut self.builder {
                    if around {
                        builder.take_thing(0);
                    } else {
                        builder.take_piece(crate::palette::GROUPS[0].pieces[0]);
                    }
                }
            }
            Button::Drive => self.act_building(gpu, controls::BUILD),
            Button::Menu => self.show_own(),
            Button::Share => {
                self.sending = true;
                self.send();
            }
            Button::New => self.new_track(),
            Button::Change => {
                if self.building {
                    self.menu = None;
                } else {
                    self.build_this();
                }
            }
            Button::Challenge => self.challenge(),
            Button::OpenFile => {
                if let Some(said) = exchange::open() {
                    self.say(said);
                }
            }
            Button::OpenText => {
                if let Err(why) = exchange::ask() {
                    self.say(why);
                }
            }
            Button::Own(id) => self.want(Wanted::Own(id)),
            Button::Build(id) => {
                if self.open(id) {
                    self.go_building();
                }
            }
            Button::Link(id) => {
                if self.open(id) {
                    self.go_building();
                    self.sending = true;
                }
            }
            Button::File(id) => self.save_file(id),
            Button::Name(id) => {
                let name = self.name_of(id).unwrap_or_default();
                self.typing = Some(Typing::Name(id, name));
            }
            Button::Double(id) => {
                self.keep();
                if let Err(why) = self.shelf.double(id) {
                    self.say(why);
                }
            }
            Button::Delete(id) if self.doomed != Some(id) => {
                self.doomed = Some(id);
                return;
            }
            Button::Delete(id) => self.delete(id),
            Button::Page(by) => {
                let last = self.shelf.entries().len().div_ceil(ROWS).max(1) - 1;
                self.page = self.page.saturating_add_signed(by as isize).min(last);
            }
            _ => {}
        }
        self.doomed = None;
    }

    fn name_of(&self, id: u64) -> Option<String> {
        let here = self.builder.as_ref().filter(|builder| builder.id == id);
        let there = || Some(self.shelf.get(id)?.name.clone());
        here.map(|builder| builder.name.clone()).or_else(there)
    }

    pub(super) fn rename(&mut self, id: u64, name: &str) {
        let name = crate::shelf::tidy(name);
        if name.is_empty() {
            return;
        }
        if let Some(builder) = self.builder.as_mut().filter(|builder| builder.id == id) {
            builder.name.clone_from(&name);
        }
        if let Some(ready) = &mut self.ready
            && ready.wanted == Wanted::Own(id)
        {
            ready.name.clone_from(&name);
        }
        if let Err(why) = self.shelf.rename(id, &name) {
            self.say(why);
        }
    }

    fn delete(&mut self, id: u64) {
        if let Err(why) = self.shelf.remove(id) {
            self.say(why);
        }
        if self
            .builder
            .as_ref()
            .is_some_and(|builder| builder.id == id)
        {
            // What is on the stage stays until something else is wanted, but is nobody's any more.
            let fresh = self.shelf.number();
            if self.on_own() || self.building {
                self.building = false;
                self.want(Wanted::Series(0));
                self.menu = Some(Tab::Build);
            }
            if let Some(builder) = &mut self.builder {
                builder.id = fresh;
                self.kept_at = builder.revision;
            }
        }
        self.page = 0;
    }

    fn save_file(&mut self, id: u64) {
        self.keep();
        let Some(entry) = self.shelf.get(id) else {
            return;
        };
        let Ok(track) = Track::from_text(&entry.text) else {
            return;
        };
        let run = entry.best(track.fingerprint());
        let text = share::file(&entry.name, &track, run.as_ref(), false);
        let said = exchange::save(&share::file_name(&entry.name), &text);
        self.say(said.unwrap_or_else(|why| why));
    }

    /// Copies the link to the track that is being built, as soon as it is known that somebody can
    /// drive it.
    pub(super) fn send(&mut self) {
        let Some(builder) = self.builder.as_ref().filter(|_| self.sending) else {
            return;
        };
        if builder.course.is_none() {
            let why = builder.told().first().map(|&fault| builder.explain(fault));
            let why = why.unwrap_or_else(|| "it needs a finish".to_owned());
            self.sending = false;
            self.say(format!("The track is not ready to be sent: {why}"));
            return;
        }
        let run = self.own_run();
        let medals = builder.medals(run.as_ref().map(|run| run.time));
        if medals.is_none() && run.is_none() && !builder.trial.as_ref().is_some_and(Trial::done) {
            self.say("The drivers try the track first, then the link is ready");
            return;
        }
        self.sending = false;
        let Some(medals) = medals.or_else(|| {
            let time = run.as_ref()?.time;
            Medals::of(&[], Some(time))
        }) else {
            self.say("No driver comes through: drive it to the finish yourself, then send it");
            return;
        };
        let link = share::link(&page(), &builder.name, builder.track(), run.as_ref(), false);
        // Nobody but the builder is known to have come through: the run is the proof.
        if medals.from == Reference::Builder && !link.run {
            self.say("Your run is too long for a link, and only it shows the way: send the file");
            return;
        }
        let what = match (&run, link.run) {
            (Some(_), true) => "the track and your best run",
            (Some(_), false) => "the track; your run is too long for a link, a file carries it",
            (None, _) => "the track; you have not driven it yet",
        };
        let said = match exchange::copy(&link.address) {
            Ok(()) => format!("The link is copied. It carries {what}"),
            Err(why) => why,
        };
        self.link = Some(link.address);
        self.say(said);
    }

    /// Copies a link that challenges whoever opens it to beat the player's best run here. A run that
    /// is too long for a link goes into a file.
    pub(super) fn challenge(&mut self) {
        let (Some(run), Some(ready)) = (self.best_run(), &self.ready) else {
            self.say("Come to the finish first: a challenge carries your best run");
            return;
        };
        let time = clock(run.time);
        let link = share::link(&page(), &ready.name, &ready.track, Some(&run), true);
        let said = if link.run {
            self.link = Some(link.address.clone());
            let copied = exchange::copy(&link.address);
            copied.map(|()| format!("The link is copied: who opens it drives against your {time}"))
        } else {
            let text = share::file(&ready.name, &ready.track, Some(&run), true);
            let saved = exchange::save(&share::file_name(&ready.name), &text);
            saved.map(|said| format!("Too long for a link, so it is a file. {said}"))
        };
        self.say(said.unwrap_or_else(|why| why));
    }

    /// Takes what came in as a file, a link or a text.
    pub(super) fn receive(&mut self) {
        if let Some(text) = exchange::take() {
            self.building = false;
            self.want(Wanted::Sent(text));
        }
    }

    /// Whether the key belongs to building; the letters go by what is written on them.
    pub(super) fn letter(code: KeyCode, written: Option<char>) -> KeyCode {
        match written.map(|c| c.to_ascii_lowercase()) {
            Some('z') => KeyCode::KeyZ,
            Some('y') => KeyCode::KeyY,
            _ => code,
        }
    }

    /// The list of the player's tracks.
    pub(super) fn own_rows(&self) -> Vec<OwnRow> {
        let row = |entry: &crate::shelf::Entry| {
            let track = Track::from_text(&entry.text).unwrap_or_default();
            let best = entry.best(track.fingerprint());
            let here = self.builder.as_ref().is_some_and(|b| b.id == entry.id);
            OwnRow {
                id: entry.id,
                name: entry.name.clone(),
                pieces: track.parts.len(),
                best: best.map(|run| (run.time, entry.medal)),
                driven: here && (self.building || self.on_own()),
            }
        };
        self.shelf.entries().map(row).collect()
    }

    /// What the page's checks see of the building.
    pub(super) fn building_state(&self) -> serde_json::Value {
        let Some(builder) = &self.builder else {
            return serde_json::Value::Null;
        };
        let told = builder.told().into_iter().map(|f| builder.explain(f));
        let ghost = builder.ghost.as_ref();
        let own = self.own_run().map(|run| run.time);
        serde_json::json!({
            "name": builder.name,
            "pieces": builder.track().parts.len(),
            "code": builder.track().to_text(),
            "ready": builder.course.is_some(),
            "faults": told.collect::<Vec<_>>(),
            "tried": builder.trial.as_ref().map(Trial::done),
            "medals": builder.medals(own).map(|medals| medals.times),
            "laying": builder.stretch.is_some(),
            "over": builder.hover.map(|hit| match hit {
                Hit::Part(i) => i,
                Hit::Prop(i) => 1000 + i,
            }),
            "chosen": builder.chosen,
            "ghost": ghost.map(|ghost| serde_json::json!({
                "joined": ghost.joined,
                "faults": ghost.faults.len(),
                "piece": ghost.parts.first().map(|part| part.piece().id.clone()),
            })),
            "link": self.link,
        })
    }
}

/// The address of the page the game is played on, for links.
fn page() -> String {
    #[cfg(target_arch = "wasm32")]
    if let Some(page) = crate::web::page() {
        return page;
    }
    share::PAGE.to_owned()
}

/// Where a pointer is that is nowhere.
pub const NOWHERE: Vec2 = Vec2::new(-1.0, -1.0);
