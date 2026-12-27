//! Verbindet Szenerie und Spielstand mit den kleinen Leuten (`farm-folk`): baut ihre Welt und hält sie aktuell.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use farm_core::{Catalog, Command, Event, GameState, ItemKind, PlotStatus};
use farm_folk::agent::{Deposit, Role, Task, Work};
use farm_folk::bond::{DepositCount, Seen};
use farm_folk::brain::TrainInfo;
use farm_folk::folk::Folk;
use farm_folk::talk::Talk;
use farm_folk::world::{Place, PlaceKind, WorldSpec};
use farm_folk::Pt;

use macroquad::prelude::get_time;

use crate::ai_config::{self, AiChoice};
use crate::Game;
use crate::folk_store::{self, Loaded};
use crate::scene::{self, Kind, PlantClass, Scene};

/// Wie nah die Figuren dem Rand der Platte kommen dürfen.
const BOARD_EDGE: f32 = 0.35;
/// Abstand der Bahnsteigmitte zur Gleismitte.
const PLATFORM_OFFSET: f32 = 0.62;
const MAX_TREE_PLACES: usize = 4;
/// Bei so vielen Funden wird gefeiert.
const PFAND_MILESTONE: u32 = 100;
/// Frühestens so oft wird das Gedächtnis auf die Platte geschrieben.
const SAVE_EVERY: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    Field,
    FlowerBed,
    Pen,
    Tree,
    Obstacle,
}

/// Ein Spielobjekt im Garten, wie es die Figuren sehen.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectInfo {
    pub id: String,
    pub kind: ObjectKind,
    pub x: f32,
    pub y: f32,
    pub w: u8,
    pub h: u8,
    pub note: String,
    pub attention: bool,
    /// Deutscher Name des Items, z. B. „Schaf“
    pub name: String,
}

/// Die Objekte des aktiven Gartens als Orte und Hindernisse.
pub fn objects_from_state(state: &GameState, catalog: &Catalog, now: u64) -> Vec<ObjectInfo> {
    state
        .garden
        .plots
        .iter()
        .filter_map(|plot| {
            let item = catalog.item(&plot.item)?;
            let (w, h) = item.footprint();
            let status = PlotStatus::of(plot, item, now);
            let (kind, note, attention) = match (&item.kind, status) {
                (ItemKind::Field, _) => (ObjectKind::Field, "leerer Acker".to_string(), false),
                (ItemKind::Plant, PlotStatus::Ready) => (plant_kind(&item.id), "reif".to_string(), true),
                (ItemKind::Plant, PlotStatus::Growing { percent }) => (plant_kind(&item.id), format!("wächst, {percent} %"), false),
                (ItemKind::Tree, PlotStatus::Ready) => (ObjectKind::Tree, "trägt reife Früchte".to_string(), true),
                (ItemKind::Tree, _) => (ObjectKind::Tree, "wächst".to_string(), false),
                (ItemKind::Animal, PlotStatus::Hungry) => (ObjectKind::Pen, "hungrig".to_string(), true),
                (ItemKind::Animal, PlotStatus::Ready) => (ObjectKind::Pen, "bereit zur Ernte".to_string(), true),
                (ItemKind::Animal, _) => (ObjectKind::Pen, "zufrieden".to_string(), false),
                _ => (ObjectKind::Obstacle, String::new(), false),
            };
            Some(ObjectInfo { id: format!("{}_{}_{}", short(kind), plot.x, plot.y), kind, x: plot.x as f32, y: plot.y as f32, w: w as u8, h: h as u8, note, attention, name: crate::names::display_name(&item.id) })
        })
        .collect()
}

fn plant_kind(id: &str) -> ObjectKind {
    if scene::plant_class(id) == PlantClass::Flower { ObjectKind::FlowerBed } else { ObjectKind::Field }
}

fn short(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Field => "field",
        ObjectKind::FlowerBed => "flowers",
        ObjectKind::Pen => "pen",
        ObjectKind::Tree => "tree",
        ObjectKind::Obstacle => "deco",
    }
}

/// Nur diese Rolle arbeitet wirklich: was sie an einem Beet tut, ändert den Spielstand. Alle anderen
/// und alles andere (schauen, hacken, bürsten, winken) bleibt Schau.
pub const WORKING_ROLE: Role = Role::Farmer;

/// Die echte Handlung hinter einer Tätigkeit: `None`, wenn die Figur nur spielt (schauen, hacken,
/// bürsten, winken), der Ort nicht mehr zum Garten passt oder Tätigkeit und Objekt nicht zusammenpassen.
pub fn command_for(work: &Work, objects: &[ObjectInfo]) -> Option<Command> {
    if work.role != WORKING_ROLE {
        return None;
    }
    let object = objects.iter().find(|o| o.id == work.place)?;
    match (work.task, object.kind) {
        (Task::Harvest, ObjectKind::Field | ObjectKind::Tree) => Some(Command::Harvest { x: object.x as u8, y: object.y as u8 }),
        (Task::Feed, ObjectKind::Pen) => Some(Command::Feed { x: object.x as u8, y: object.y as u8 }),
        _ => None,
    }
}

fn toward(from: Pt, to: Pt, distance: f32) -> Pt {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-4);
    (from.0 + dx / len * distance, from.1 + dy / len * distance)
}

/// Die Welt der Figuren: Gelände, Gleise und Orte aus der Szenerie plus den Spielobjekten.
pub fn build_world(scene: &Scene, objects: &[ObjectInfo]) -> WorldSpec {
    let (x0, y0, x1, y1) = scene.board;
    let center = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let mut spec = WorldSpec { bounds: (x0 + BOARD_EDGE, y0 + BOARD_EDGE, x1 - BOARD_EDGE, y1 - BOARD_EDGE), rails: scene.track.points().to_vec(), ..Default::default() };
    let (mut houses, mut ponds, mut benches, mut trees, mut bins) = (0, 0, 0, 0, 0);
    for e in &scene.elements {
        let r = e.kind.radius() * e.scale;
        let pos = (e.x, e.y);
        match e.kind {
            Kind::Lamp | Kind::Fence => {}
            Kind::Station => {
                spec.obstacles.push((e.x, e.y, 0.5));
                let s = scene.track.project(e.x, e.y);
                let t = scene.track.at(s);
                let platform = toward((t.x, t.y), pos, PLATFORM_OFFSET);
                spec.places.push(Place { id: "platform".into(), kind: PlaceKind::Platform, pos: platform, approach: platform, note: "Bahnsteig am Bahnhof".into(), attention: false, name: String::new() });
            }
            Kind::House | Kind::Barn => {
                spec.obstacles.push((e.x, e.y, r * 0.9));
                let kind = if e.kind == Kind::Barn { PlaceKind::Barn } else { PlaceKind::House };
                spec.places.push(Place { id: format!("house_{houses}"), kind, pos, approach: toward(pos, center, r + 0.5), note: String::new(), attention: false, name: String::new() });
                houses += 1;
            }
            Kind::Pond => {
                spec.obstacles.push((e.x, e.y, r));
                spec.places.push(Place { id: format!("pond_{ponds}"), kind: PlaceKind::Pond, pos, approach: toward(pos, center, r + 0.45), note: String::new(), attention: false, name: String::new() });
                ponds += 1;
            }
            Kind::Bench => {
                spec.obstacles.push((e.x, e.y, 0.2));
                spec.places.push(Place { id: format!("bench_{benches}"), kind: PlaceKind::Bench, pos, approach: toward(pos, center, 0.7), note: String::new(), attention: false, name: String::new() });
                benches += 1;
            }
            Kind::Oak | Kind::Birch | Kind::Pine | Kind::Palm => {
                spec.obstacles.push((e.x, e.y, 0.25));
                if trees < MAX_TREE_PLACES && e.variant == 0 {
                    spec.places.push(Place { id: format!("tree_{trees}"), kind: PlaceKind::Tree, pos, approach: toward(pos, center, r + 0.4), note: String::new(), attention: false, name: String::new() });
                    trees += 1;
                }
            }
            Kind::Bush | Kind::Rock | Kind::Haystack => spec.obstacles.push((e.x, e.y, r)),
            // Brunnen und Vogelscheuche stehen im Weg; das Blumenbeet wird nicht zertreten.
            Kind::Well => spec.obstacles.push((e.x, e.y, r)),
            Kind::Scarecrow => spec.obstacles.push((e.x, e.y, 0.2)),
            Kind::Flowers => spec.obstacles.push((e.x, e.y, r * 0.8)),
            Kind::Bin => {
                spec.obstacles.push((e.x, e.y, 0.1));
                // seitlich davorstehen (im Bild links oder rechts), sonst verdeckt die Tonne die Figur
                let side = if center.0 - e.x > center.1 - e.y { 0.27 } else { -0.27 };
                let beside = (e.x + side, e.y - side);
                spec.places.push(Place { id: format!("bin_{bins}"), kind: PlaceKind::Bin, pos, approach: beside, note: String::new(), attention: false, name: String::new() });
                bins += 1;
            }
        }
    }
    for o in objects {
        let (w, h) = (o.w.max(1) as f32, o.h.max(1) as f32);
        let mid = (o.x + w / 2.0, o.y + h / 2.0);
        for dy in 0..o.h.max(1) {
            for dx in 0..o.w.max(1) {
                spec.obstacles.push((o.x + dx as f32 + 0.5, o.y + dy as f32 + 0.5, if o.kind == ObjectKind::Pen { 0.75 } else { 0.5 }));
            }
        }
        let place_kind = match o.kind {
            ObjectKind::Field => PlaceKind::Field,
            ObjectKind::FlowerBed => PlaceKind::FlowerBed,
            ObjectKind::Pen => PlaceKind::Pen,
            ObjectKind::Tree => PlaceKind::Tree,
            ObjectKind::Obstacle => continue,
        };
        spec.places.push(Place { id: o.id.clone(), kind: place_kind, pos: mid, approach: toward(mid, center, w.max(h) / 2.0 + 0.7), note: o.note.clone(), attention: o.attention, name: o.name.clone() });
    }
    spec
}

/// Rollen der Figuren eines Gartens: genau eine Figur je Typ (wenige, dafür mit Persönlichkeit).
pub fn roles_for(_objects: &[ObjectInfo]) -> Vec<Role> {
    Role::ALL.to_vec()
}

fn obstacles_signature(spec: &WorldSpec) -> Vec<(i32, i32, i32)> {
    spec.obstacles.iter().map(|&(x, y, r)| ((x * 10.0) as i32, (y * 10.0) as i32, (r * 10.0) as i32)).collect()
}

/// Die Datei, in der das Gedächtnis liegt, und ob sie beschrieben werden darf.
struct Store {
    path: PathBuf,
    /// Beschädigte Datei: nie überschreiben.
    blocked: bool,
    last_save: Instant,
}

/// Was ein Ereignis für die Figuren bedeutet: wer es mitbekommt und was.
pub fn seen_for(event: &Event) -> Vec<(Role, Seen)> {
    match event {
        Event::Harvested { .. } => vec![(Role::Farmer, Seen::Harvest), (Role::Gardener, Seen::Harvest)],
        Event::LevelUp { .. } => vec![(Role::Villager, Seen::LevelUp), (Role::StationMaster, Seen::LevelUp), (Role::Farmer, Seen::LevelUp)],
        Event::FreightOffered { lines, .. } => {
            let ware = lines.first().map(|(id, _)| crate::names::ware_name(id)).unwrap_or_default();
            vec![(Role::StationMaster, Seen::FreightOffered { ware: ware.clone() }), (Role::Passenger, Seen::FreightOffered { ware })]
        }
        Event::FreightDelivered { .. } => vec![(Role::StationMaster, Seen::FreightDelivered), (Role::Farmer, Seen::FreightDelivered)],
        Event::CrossFinished { variety: Some(_), .. } => vec![(Role::Gardener, Seen::NewVariety), (Role::Child, Seen::NewVariety)],
        Event::ShowJudged { medal: Some(m), .. } => {
            let medal = ["Bronze", "Silber", "Gold"][usize::from(*m).min(2)].to_string();
            [Role::Gardener, Role::Villager, Role::Child].into_iter().map(|r| (r, Seen::ShowMedal { medal: medal.clone() })).collect()
        }
        _ => Vec::new(),
    }
}

/// Die kleinen Leute eines Gartens samt Abgleich mit Szenerie und Spielstand.
pub struct People {
    folk: Folk,
    talk: Talk,
    layout: Option<usize>,
    signature: Vec<(i32, i32, i32)>,
    last_places: Vec<Place>,
    /// Wohin die KI sich verbinden würde; gestartet wird sie erst, wenn der Spieler im Gespräch „Mit KI reden“ wählt.
    ai: AiChoice,
    store: Option<Store>,
}

impl People {
    /// Ohne KI und ohne Speicherung (Menü-Vorschau, Tests).
    pub fn new() -> Self {
        Self::build(Talk::new(None), AiChoice::Off, None)
    }

    fn build(talk: Talk, ai: AiChoice, store: Option<Store>) -> Self {
        Self { folk: Folk::new(1), talk, layout: None, signature: Vec::new(), last_places: Vec::new(), ai, store }
    }

    /// Mit (möglicher) KI und einer Datei für das Gedächtnis. Die KI startet hier noch nicht. Gibt eine Warnung zurück,
    /// wenn die Datei beschädigt ist.
    pub fn with_ai(ai: AiChoice, folk_file: PathBuf) -> (Self, Option<String>) {
        let mut talk = Talk::new(None);
        let (mut blocked, mut warning) = (false, None);
        match folk_store::load(&folk_file) {
            Loaded::Book(book) => talk.load_book(book),
            Loaded::Fresh => {}
            Loaded::Broken(e) => {
                blocked = true;
                warning = Some(format!("Beziehungsdatei nicht lesbar ({e}); sie wird nicht überschrieben, das Gedächtnis startet leer."));
            }
        }
        (Self::build(talk, ai, Some(Store { path: folk_file, blocked, last_save: Instant::now() })), warning)
    }

    /// Kann man im Gespräch die KI einschalten? (Aus, wenn `FARM_OLLAMA=""` oder `ai.json` sie abschaltet.)
    pub fn ai_available(&self) -> bool {
        self.ai != AiChoice::Off
    }

    pub fn ai_running(&self) -> bool {
        self.talk.ai_status().is_some()
    }

    /// Schaltet die KI für Gespräche an (verbindet erst jetzt mit Ollama) oder wieder aus.
    pub fn set_ai_running(&mut self, on: bool) {
        if on == self.ai_running() {
            return;
        }
        self.talk.set_ai(if on { ai_config::start(&self.ai) } else { None });
    }

    pub fn folk(&self) -> &Folk {
        &self.folk
    }

    pub fn talk(&self) -> &Talk {
        &self.talk
    }

    /// Beides zugleich, weil Gespräche die Figuren verändern (anhalten, Bitten).
    pub fn parts_mut(&mut self) -> (&mut Folk, &mut Talk) {
        (&mut self.folk, &mut self.talk)
    }

    pub fn set_today(&mut self, day: u32) {
        self.talk.set_today(day);
    }

    /// Ereignisse aus dem Spiel: die Figuren merken sich, was sie mitbekommen, und der Reisende sagt die Bestellung an.
    pub fn on_events(&mut self, events: &[Event]) {
        for event in events {
            for (role, seen) in seen_for(event) {
                self.talk.notice(role, seen);
            }
            if let Some((role, line)) = crate::varieties::folk_line(event) {
                if let Some(id) = self.folk.agents().iter().find(|a| a.role == role).map(|a| a.id) {
                    self.folk.say(id, line);
                }
            }
            if let Event::FreightOffered { lines, .. } = event {
                let wares: Vec<String> = lines.iter().take(2).map(|(id, qty)| format!("{qty}x {}", crate::names::ware_name(id))).collect();
                let speaker = self.folk.agents().iter().find(|a| a.role == Role::Passenger && a.is_visible()).or_else(|| self.folk.agents().iter().find(|a| a.role == Role::StationMaster)).map(|a| a.id);
                if let Some(id) = speaker {
                    self.folk.say(id, format!("Für den Zug: {}!", wares.join(" und ")));
                }
            }
        }
    }

    /// Jeuners Funde seit dem letzten Bild: zählen (gespeichert neben dem Spielstand) und zurückgeben.
    pub fn collect_finds(&mut self) -> Vec<(Deposit, Pt, DepositCount)> {
        self.folk.take_finds().into_iter().map(|(what, at)| (what, at, self.talk.add_deposit(what))).collect()
    }

    pub fn deposit(&self) -> DepositCount {
        self.talk.book().deposit
    }

    /// Orte der gerade leeren Mülltonnen, fürs Zeichnen.
    pub fn empty_bins(&self) -> Vec<Pt> {
        self.folk.world().of_kind(PlaceKind::Bin).filter(|p| !self.folk.bin_is_full(&p.id)).map(|p| p.pos).collect()
    }

    /// Jeuner angeklickt: Er winkt und sagt einen Satz. Ein richtiges Gespräch gibt es mit ihm noch nicht.
    /// `false`, wenn die Figur jemand anderes ist.
    pub fn greet_collector(&mut self, id: u32, seed: u32) -> bool {
        if self.folk.agent(id).is_none_or(|a| a.role != Role::Collector) {
            return false;
        }
        let line = farm_folk::lines::collector_line(self.deposit().total(), seed);
        self.folk.wave(id, 2.5);
        self.folk.say(id, line);
        true
    }

    pub fn on_train_arrived(&mut self) {
        self.talk.notice(Role::StationMaster, Seen::TrainArrived);
    }

    /// Schreibt das Gedächtnis, wenn sich etwas geändert hat (höchstens alle paar Sekunden, außer `force`).
    fn save_if_needed(&mut self, force: bool) {
        let Some(store) = &mut self.store else { return };
        if store.blocked || (!force && store.last_save.elapsed() < SAVE_EVERY) {
            return;
        }
        if self.talk.take_dirty() {
            store.last_save = Instant::now();
            if let Err(e) = folk_store::save(&store.path, self.talk.book()) {
                eprintln!("Beziehungen konnten nicht gespeichert werden: {e}");
            }
        }
    }

    /// Vor dem Verlassen des Spiels: alles sofort sichern.
    pub fn flush(&mut self) {
        self.save_if_needed(true);
    }

    /// Gleicht die Welt mit dem Garten ab: neues Layout = neue Leute; geänderte Hindernisse = neue Wege;
    /// nur geänderter Zustand = Orte aktualisieren (laufende Wege bleiben).
    pub fn sync(&mut self, layout_index: usize, scene: &Scene, objects: &[ObjectInfo]) {
        let spec = build_world(scene, objects);
        if self.layout != Some(layout_index) {
            self.folk = Folk::new(layout_index as u64 * 101 + 7);
            self.signature = obstacles_signature(&spec);
            self.last_places = spec.places.clone();
            self.folk.set_world(spec);
            self.folk.populate_known(&roles_for(objects), &self.talk.known_for(layout_index));
            self.talk.adopt(layout_index, &self.folk);
            self.layout = Some(layout_index);
            return;
        }
        let signature = obstacles_signature(&spec);
        if signature != self.signature {
            self.signature = signature;
            self.last_places = spec.places.clone();
            self.folk.set_world(spec);
        } else if spec.places != self.last_places {
            self.last_places = spec.places.clone();
            self.folk.set_places(spec.places);
        }
    }

    pub fn update(&mut self, dt: f32, train: TrainInfo) {
        self.folk.update(dt, train);
        self.talk.poll(&mut self.folk);
        self.save_if_needed(false);
    }

    /// Was die Figuren seit dem letzten Abruf an einem Ort getan haben (siehe `Folk::take_work`).
    pub fn take_work(&mut self) -> Vec<Work> {
        self.folk.take_work()
    }
}

impl Game {
    /// Übersetzt, was die arbeitende Figur gerade tut (`people::WORKING_ROLE`), in ein echtes Kommando.
    /// Es läuft durch denselben Weg wie ein Klick des Spielers: Partikel, XP, Level-Up-Banner und das
    /// Gedächtnis der Figuren.
    pub(crate) fn tick_folk_work(&mut self) {
        for (_, at, count) in self.people.collect_finds() {
            self.particles.burst(crate::particles::Burst::Sparkle, at.0, at.1);
            if count.total() == PFAND_MILESTONE {
                self.banner = Some((format!("{PFAND_MILESTONE} PFANDFUNDE!"), get_time()));
                self.cam.shake();
            }
        }
        let work = self.people.take_work();
        if work.is_empty() {
            return;
        }
        let now = self.now();
        let objects = objects_from_state(self.backend.state(), &self.catalog, now);
        for work in work {
            let Some(command) = command_for(&work, &objects) else { continue };
            let who = self.people.folk().agent(work.agent).map(|a| a.name.clone());
            // Ein Fehlschlag ist hier normal (z. B. war der Spieler mit dem Beet schneller).
            let _ = self.submit_for(command, who.as_deref());
        }
    }
}

impl Drop for People {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_core::Catalog;

    fn scene_for(layout: usize) -> (Catalog, Scene) {
        let catalog = Catalog::embedded().unwrap();
        let scene = scene::generate(layout, &catalog.garden_layouts()[layout]);
        (catalog, scene)
    }

    #[test]
    fn every_garden_world_has_a_platform_and_a_place_to_sit() {
        for layout in 0..15 {
            let (_, scene) = scene_for(layout);
            let world = build_world(&scene, &[]);
            assert!(world.place("platform").is_some(), "Layout {layout}");
            assert!(world.of_kind(PlaceKind::Bench).count() >= 1, "Layout {layout} ohne Bank");
            assert!(world.of_kind(PlaceKind::House).count() + world.of_kind(PlaceKind::Barn).count() >= 1);
        }
    }

    #[test]
    fn every_place_can_be_reached_from_the_platform() {
        for layout in 0..15 {
            let (_, scene) = scene_for(layout);
            let mut folk = Folk::new(1);
            folk.set_world(build_world(&scene, &[]));
            let start = folk.world().place("platform").unwrap().approach;
            for p in &folk.world().places {
                assert!(folk.nav().path(start, p.approach).is_some(), "Layout {layout}: {} nicht erreichbar", p.id);
            }
        }
    }

    #[test]
    fn people_stay_inside_the_rails_and_off_the_tracks() {
        let (_, scene) = scene_for(1);
        let mut people = People::new();
        people.sync(1, &scene, &[]);
        for a in people.folk().agents() {
            assert!(scene.track.distance_to(a.pos.0, a.pos.1) >= 0.4, "{} steht auf dem Gleis", a.name);
            assert!(a.pos.0 > scene.board.0 && a.pos.0 < scene.board.2 && a.pos.1 > scene.board.1 && a.pos.1 < scene.board.3);
        }
    }

    #[test]
    fn game_objects_become_places_with_their_state() {
        let (catalog, scene) = scene_for(1);
        let layout = &catalog.garden_layouts()[1];
        let (x, y) = (0..22usize).flat_map(|y| (0..22usize).map(move |x| (x, y))).find(|&(x, y)| layout.zone(x, y) == 1).unwrap();
        let mut state = GameState::new_game();
        let plant = farm_core::Command::Plant { item: "wheat".into(), x: x as u8, y: y as u8 };
        state = farm_core::apply(&state, &catalog, 0, &plant).unwrap().0;
        let growing = objects_from_state(&state, &catalog, 100);
        assert_eq!(growing.len(), 1);
        assert!(!growing[0].attention && growing[0].note.starts_with("wächst"), "{:?}", growing[0]);
        let ripe = objects_from_state(&state, &catalog, 10_000);
        assert!(ripe[0].attention && ripe[0].note == "reif");
        let world = build_world(&scene, &ripe);
        assert!(world.place(&ripe[0].id).is_some_and(|p| p.attention));
        assert!(world.obstacles.len() > build_world(&scene, &[]).obstacles.len(), "Beet ist ein Hindernis");
    }

    #[test]
    fn syncing_keeps_people_when_only_states_change() {
        let (_, scene) = scene_for(1);
        let mut people = People::new();
        let field = |note: &str, attention| ObjectInfo { id: "field_5_5".into(), kind: ObjectKind::Field, x: 5.0, y: 5.0, w: 1, h: 1, note: note.into(), attention, name: String::new() };
        people.sync(1, &scene, &[field("wächst", false)]);
        let before: Vec<(u32, (f32, f32))> = people.folk().agents().iter().map(|a| (a.id, a.pos)).collect();
        people.sync(1, &scene, &[field("reif", true)]);
        let after: Vec<(u32, (f32, f32))> = people.folk().agents().iter().map(|a| (a.id, a.pos)).collect();
        assert_eq!(before, after);
        assert!(people.folk().world().place("field_5_5").unwrap().attention);
    }

    #[test]
    fn jeuner_walks_his_round_empties_bins_and_counts_what_he_finds() {
        for layout in 0..15 {
            let (_, scene) = scene_for(layout);
            let mut people = People::new();
            people.sync(layout, &scene, &[]);
            let id = people.folk().agents().iter().find(|a| a.role == Role::Collector).unwrap().id;
            let train = TrainInfo { state: farm_folk::train::TrainState::Running };
            let (mut found, mut cheered, mut walked, mut emptied) = (0, false, false, false);
            for _ in 0..(10 * 60 * 20) {
                people.update(0.05, train);
                found += people.collect_finds().len() as u32;
                let a = people.folk().agent(id).unwrap();
                use farm_folk::agent::Activity::{Walking, Working};
                walked |= a.activity == Walking;
                assert_eq!(a.activity == Working(Task::Cheer), a.holding.is_some(), "gejubelt wird genau mit einem Fund in der Hand");
                cheered |= a.holding.is_some();
                emptied |= !people.empty_bins().is_empty();
            }
            assert!(walked && cheered && emptied, "Layout {layout}");
            assert!((6..=40).contains(&found), "Layout {layout}: {found} Funde in zehn Minuten");
            assert_eq!(people.deposit().total(), found);
        }
    }

    #[test]
    fn nobody_walks_on_the_spot_forever() {
        for layout in 0..15 {
            let (_, scene) = scene_for(layout);
            let mut people = People::new();
            people.sync(layout, &scene, &[]);
            let train = TrainInfo { state: farm_folk::train::TrainState::Running };
            let mut spots: std::collections::HashMap<u32, (Pt, u32)> = std::collections::HashMap::new();
            for _ in 0..(10 * 60 * 20) {
                people.update(0.05, train);
                for a in people.folk().agents() {
                    let (at, ticks) = spots.entry(a.id).or_insert((a.pos, 0));
                    let far = ((a.pos.0 - at.0).powi(2) + (a.pos.1 - at.1).powi(2)).sqrt() > 0.5;
                    if far || a.activity != farm_folk::agent::Activity::Walking {
                        (*at, *ticks) = (a.pos, 0);
                    } else {
                        *ticks += 1;
                    }
                    assert!(*ticks < 200, "Layout {layout}: {} läuft seit zehn Sekunden auf der Stelle", a.name);
                }
            }
        }
    }

    #[test]
    fn clicking_jeuner_waves_and_everyone_else_still_talks() {
        let (_, scene) = scene_for(1);
        let mut people = People::new();
        people.sync(1, &scene, &[]);
        let by = |p: &People, r: Role| p.folk().agents().iter().find(|a| a.role == r).unwrap().id;
        let (jeuner, farmer) = (by(&people, Role::Collector), by(&people, Role::Farmer));
        assert!(people.greet_collector(jeuner, 0));
        assert!(people.folk().agent(jeuner).unwrap().bubble.is_some());
        assert!(!people.greet_collector(farmer, 0));
    }

    #[test]
    fn a_new_layout_gets_new_people() {
        let (_, a) = scene_for(1);
        let (_, b) = scene_for(4);
        let mut people = People::new();
        people.sync(1, &a, &[]);
        let first: Vec<String> = people.folk().agents().iter().map(|x| x.name.clone()).collect();
        people.sync(4, &b, &[]);
        let second: Vec<String> = people.folk().agents().iter().map(|x| x.name.clone()).collect();
        assert_ne!(first, second);
    }

    #[test]
    fn every_garden_has_exactly_one_person_per_role() {
        let field = |i: u32| ObjectInfo { id: format!("f{i}"), kind: ObjectKind::Field, x: i as f32, y: 0.0, w: 1, h: 1, note: String::new(), attention: false, name: String::new() };
        for objects in [vec![], vec![field(1)], vec![field(1), field(2), field(3), field(4)]] {
            let roles = roles_for(&objects);
            for role in Role::ALL {
                assert_eq!(roles.iter().filter(|r| **r == role).count(), 1, "{role:?} bei {} Objekten", objects.len());
            }
            assert_eq!(roles.len(), Role::ALL.len());
        }
    }

    #[test]
    fn a_populated_garden_shows_eight_distinct_people() {
        let (catalog, scene) = scene_for(1);
        let mut people = People::new();
        people.sync(1, &scene, &[]);
        let agents = people.folk().agents();
        assert_eq!(agents.len(), 8);
        let names: std::collections::HashSet<&str> = agents.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names.len(), 8, "alle Namen verschieden");
        let _ = catalog;
    }

    fn work(role: Role, task: Task, place: &str) -> Work {
        Work { agent: 1, role, place: place.into(), task }
    }

    fn field(x: u8, y: u8, note: &str) -> ObjectInfo {
        ObjectInfo { id: format!("field_{x}_{y}"), kind: ObjectKind::Field, x: x as f32, y: y as f32, w: 1, h: 1, note: note.into(), attention: true, name: String::new() }
    }

    fn tree(x: u8, y: u8) -> ObjectInfo {
        ObjectInfo { id: format!("tree_{x}_{y}"), kind: ObjectKind::Tree, x: x as f32, y: y as f32, w: 1, h: 1, note: "trägt reife Früchte".into(), attention: true, name: String::new() }
    }

    fn pen(x: u8, y: u8) -> ObjectInfo {
        ObjectInfo { id: format!("pen_{x}_{y}"), kind: ObjectKind::Pen, x: x as f32, y: y as f32, w: 1, h: 1, note: "hungrig".into(), attention: true, name: String::new() }
    }

    #[test]
    fn only_the_one_working_figure_turns_its_work_into_a_command() {
        let objects = vec![field(3, 4, "reif"), tree(5, 6), pen(1, 2)];
        assert_eq!(command_for(&work(Role::Farmer, Task::Harvest, "field_3_4"), &objects), Some(Command::Harvest { x: 3, y: 4 }));
        assert_eq!(command_for(&work(Role::Farmer, Task::Harvest, "tree_5_6"), &objects), Some(Command::Harvest { x: 5, y: 6 }), "auch die Früchte am Baum");
        assert_eq!(command_for(&work(Role::Farmer, Task::Feed, "pen_1_2"), &objects), Some(Command::Feed { x: 1, y: 2 }));
        assert_eq!(command_for(&work(Role::Keeper, Task::Feed, "pen_1_2"), &objects), None, "nur eine Figur arbeitet wirklich");
        assert_eq!(command_for(&work(Role::Farmer, Task::Hoe, "field_3_4"), &objects), None, "Hacken bleibt Schau");
        assert_eq!(command_for(&work(Role::Farmer, Task::Feed, "field_3_4"), &objects), None, "Füttern passt nicht zum Beet");
        assert_eq!(command_for(&work(Role::Farmer, Task::Harvest, "field_9_9"), &objects), None, "das Beet gibt es nicht mehr");
    }

    #[test]
    fn a_ripe_fruit_tree_is_worth_a_walk_for_the_figures() {
        let catalog = Catalog::embedded().unwrap();
        let mut state = GameState::new_game();
        state.xp_centi = 10_000_000; // Bäume gibt es erst ab einem höheren Level
        let layout_index = state.garden.layout;
        let layout = &catalog.garden_layouts()[layout_index];
        let (x, y) = (0..22usize).flat_map(|y| (0..22usize).map(move |x| (x, y))).find(|&(x, y)| layout.is_buildable(x, y) && layout.zone(x, y) <= state.garden.zones).unwrap();
        let plant = Command::Plant { item: "apple".into(), x: x as u8, y: y as u8 };
        state = farm_core::apply(&state, &catalog, 0, &plant).unwrap().0;
        let growing = objects_from_state(&state, &catalog, 0);
        assert_eq!(growing[0].kind, ObjectKind::Tree);
        assert!(!growing[0].attention, "ohne Früchte kein Weg");
        let ripe = objects_from_state(&state, &catalog, 10_000_000);
        assert!(ripe[0].attention, "reife Früchte sind einen Weg wert");
    }

    /// Ein Gehirn, das immer dieselbe Wahl trifft — für den Weg von der Arbeit zum Kommando.
    struct Fixed(String);

    impl farm_folk::brain::Brain for Fixed {
        fn decide(&mut self, _: &farm_folk::brain::Observation) -> Option<farm_folk::brain::Decision> {
            Some(farm_folk::brain::Decision { choice: self.0.clone(), say: None })
        }
    }

    #[test]
    fn the_working_figure_harvests_a_ripe_field_and_that_brings_xp() {
        let catalog = Catalog::embedded().unwrap();
        let mut state = GameState::new_game();
        let layout_index = state.garden.layout;
        let layout = &catalog.garden_layouts()[layout_index];
        let (x, y) = (0..22usize).flat_map(|y| (0..22usize).map(move |x| (x, y))).find(|&(x, y)| layout.is_buildable(x, y) && layout.zone(x, y) <= state.garden.zones).unwrap();
        let plant = Command::Plant { item: "wheat".into(), x: x as u8, y: y as u8 };
        state = farm_core::apply(&state, &catalog, 0, &plant).unwrap().0;
        let now = 10_000_000; // lange genug gewachsen
        let objects = objects_from_state(&state, &catalog, now);
        assert_eq!(objects.len(), 1);
        assert!(objects[0].attention, "das Beet ist reif");

        let scene = scene::generate(layout_index, layout);
        let mut folk = Folk::new(1);
        folk.set_world(build_world(&scene, &objects));
        folk.populate(&[Role::Farmer]);
        let farmer = folk.agents()[0].id;
        folk.set_brain(farmer, Box::new(Fixed(format!("harvest@{}", objects[0].id))));

        let mut reported = None;
        for _ in 0..4000 {
            folk.update(0.05, TrainInfo { state: farm_folk::train::TrainState::Running });
            if let Some(w) = folk.take_work().first() {
                reported = Some(w.clone());
                break;
            }
        }
        let reported = reported.expect("die Figur arbeitet am Beet");
        assert_eq!(reported.agent, farmer);
        let command = command_for(&reported, &objects).expect("aus der Arbeit wird ein Kommando");
        let xp_before = state.xp_centi;
        let (after, events) = farm_core::apply(&state, &catalog, now, &command).unwrap();
        assert!(after.xp_centi > xp_before, "die Ernte der Figur bringt XP ({} -> {})", xp_before, after.xp_centi);
        assert!(events.iter().any(|e| matches!(e, Event::Harvested { .. })), "es ist wirklich geerntet");
    }
}

#[cfg(test)]
mod talk_tests {
    use super::*;
    use farm_core::Catalog;

    fn scene_and_objects() -> (Scene, Vec<ObjectInfo>) {
        let catalog = Catalog::embedded().unwrap();
        (scene::generate(1, &catalog.garden_layouts()[1]), vec![])
    }

    #[test]
    fn events_are_mapped_to_who_notices_what() {
        let harvest = seen_for(&Event::Harvested { item: "wheat".into(), yield_item: "wheat".into(), yield_count: 2, xp_centi: 5 });
        assert!(harvest.iter().any(|(r, s)| *r == Role::Farmer && *s == Seen::Harvest));
        let offered = seen_for(&Event::FreightOffered { lines: vec![("carrot".into(), 2)], reward_centi: 100, xp_centi: 25 });
        assert!(offered.iter().any(|(r, s)| *r == Role::Passenger && matches!(s, Seen::FreightOffered { ware } if ware == "Karotte")));
        assert!(seen_for(&Event::Planted { item: "wheat".into(), x: 1, y: 1, cost_centi: 200 }).is_empty(), "Alltägliches bleibt unbemerkt");
    }

    #[test]
    fn a_freight_offer_is_announced_by_the_passenger_or_the_station_master() {
        let (scene, objects) = scene_and_objects();
        let mut people = People::new();
        people.sync(1, &scene, &objects);
        people.on_events(&[Event::FreightOffered { lines: vec![("carrot".into(), 2), ("wheat".into(), 6)], reward_centi: 100, xp_centi: 25 }]);
        let spoken: Vec<String> = people.folk().agents().iter().filter_map(|a| a.bubble.as_ref().map(|b| b.text.clone())).collect();
        assert_eq!(spoken, vec!["Für den Zug: 2x Karotte und 6x Weizen!".to_string()]);
    }

    #[test]
    fn identities_are_stable_across_a_restart_through_the_saved_file() {
        let (scene, objects) = scene_and_objects();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("save.folk.json");
        let (mut first, warning) = People::with_ai(AiChoice::Off, file.clone());
        assert!(warning.is_none());
        first.sync(1, &scene, &objects);
        let names: Vec<(Role, String)> = first.folk().agents().iter().map(|a| (a.role, a.name.clone())).collect();
        first.flush();
        drop(first);
        let (mut second, _) = People::with_ai(AiChoice::Off, file);
        second.sync(1, &scene, &objects);
        for (role, name) in names {
            assert_eq!(second.folk().agents().iter().find(|a| a.role == role).unwrap().name, name);
        }
    }

    #[test]
    fn a_broken_file_is_never_overwritten_and_play_continues() {
        let (scene, objects) = scene_and_objects();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("save.folk.json");
        std::fs::write(&file, "{kaputt").unwrap();
        let (mut people, warning) = People::with_ai(AiChoice::Off, file.clone());
        assert!(warning.unwrap().contains("nicht überschrieben"));
        people.sync(1, &scene, &objects);
        people.flush();
        drop(people);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{kaputt");
    }

    #[test]
    fn saving_is_throttled_but_flush_writes_at_once() {
        let (scene, objects) = scene_and_objects();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("save.folk.json");
        let (mut people, _) = People::with_ai(AiChoice::Off, file.clone());
        people.sync(1, &scene, &objects);
        // Uhr der Drosselung erst hier stellen: unter Last dauert der Aufbau oben sonst länger als `SAVE_EVERY`.
        if let Some(store) = people.store.as_mut() {
            store.last_save = Instant::now();
        }
        people.update(0.05, TrainInfo { state: farm_folk::train::TrainState::Running });
        assert!(!file.exists(), "direkt nach dem Start noch nicht (gedrosselt)");
        people.flush();
        assert!(file.exists());
    }
}
