//! Die Engine der kleinen Leute: Welt, Wege, Figuren, Zug und Entscheidungen.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::agent::{Activity, Agent, Bubble, Deposit, Plan, Role, Task, Work};
use crate::brain::{Brain, Choice, Decision, Intent, Observation, Tag, Then, TrainInfo};
use crate::nav::NavGrid;
use crate::names::make_person;
use crate::rng::Rng;
use crate::scripted::ScriptedBrain;
use crate::train::TrainState;
use crate::world::{Place, PlaceKind, WorldSpec};
use crate::Pt;

const ARRIVE_EPS: f32 = 0.1;
const TURN_RATE: f32 = 7.0;
const NEARBY: f32 = 3.2;
const CHAT_RADIUS: f32 = 1.6;
const SEPARATION: f32 = 0.3;
const RAIL_BLOCK: f32 = 0.42;
const OBSTACLE_MARGIN: f32 = 0.12;
const PATH_WIDTH: f32 = 0.3;
const PATH_COST: f32 = 0.45;
const BUBBLE_SECS: f32 = 3.5;
/// So viele noch nicht abgeholte Tätigkeiten werden höchstens aufbewahrt (für Abnehmer, die nie abholen).
const MAX_WORK: usize = 32;
/// So lange braucht eine geleerte Mülltonne, bis wieder etwas darin ist.
const BIN_REFILL_SECS: f32 = 75.0;
/// So lange darf eine Figur auf der Stelle laufen, bevor sie die Ecke schneidet.
const STALL_SECS: f32 = 0.8;
const RUMMAGE_SECS: f32 = 3.5;
const CHEER_SECS: f32 = 2.8;
/// Wie oft eine volle Tonne Pfand enthält, und wie oft es davon eine Dose ist.
const DEPOSIT_CHANCE: f32 = 0.65;
const CAN_SHARE: f32 = 0.35;

fn dist(a: Pt, b: Pt) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn angle_to(a: Pt, b: Pt) -> f32 {
    (b.1 - a.1).atan2(b.0 - a.0)
}

fn turn_towards(current: f32, target: f32, step: f32) -> f32 {
    let diff = (target - current + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    if diff.abs() <= step { target } else { current + step * diff.signum() }
}

fn key_place(kind: PlaceKind) -> bool {
    matches!(kind, PlaceKind::Platform | PlaceKind::House | PlaceKind::Barn | PlaceKind::Pond | PlaceKind::Bench)
}

/// Fußwege als Minimalgerüst zwischen den festen Orten (Bahnsteig, Häuser, Teich, Bänke).
pub fn build_footpaths(nav: &NavGrid, places: &[Place]) -> Vec<Vec<Pt>> {
    let nodes: Vec<&Place> = places.iter().filter(|p| key_place(p.kind)).collect();
    if nodes.len() < 2 {
        return Vec::new();
    }
    let mut connected = vec![false; nodes.len()];
    connected[0] = true;
    let mut paths = Vec::new();
    for _ in 1..nodes.len() {
        let mut best: Option<(f32, Vec<Pt>, usize)> = None;
        for (i, from) in nodes.iter().enumerate().filter(|(i, _)| connected[*i]) {
            let _ = i;
            for (j, to) in nodes.iter().enumerate().filter(|(j, _)| !connected[*j]) {
                if let Some(path) = nav.path(from.approach, to.approach) {
                    let len = NavGrid::polyline_length(&path);
                    if best.as_ref().is_none_or(|(l, _, _)| len < *l) {
                        best = Some((len, path, j));
                    }
                }
            }
        }
        let Some((_, path, j)) = best else { break };
        connected[j] = true;
        paths.push(path);
    }
    paths
}

pub struct Folk {
    world: WorldSpec,
    nav: NavGrid,
    footpaths: Vec<Vec<Pt>>,
    agents: Vec<Agent>,
    brains: HashMap<u32, Box<dyn Brain>>,
    scripted: HashMap<u32, ScriptedBrain>,
    rng: Rng,
    time: f32,
    train: TrainInfo,
    was_at_stop: bool,
    next_id: u32,
    /// Figuren, die gerade mit dem Spieler sprechen und deshalb stehen
    held: HashSet<u32>,
    /// Bitten des Spielers (Kennung einer angebotenen Wahl), die beim Freigeben ausgeführt werden
    requests: HashMap<u32, String>,
    /// Tätigkeiten an einem Ort, die die Außenwelt abholen kann (siehe `take_work`)
    work: Vec<Work>,
    /// Wann welche Mülltonne zuletzt geleert wurde (Folk-Zeit); fehlt sie hier, ist sie voll
    emptied: HashMap<String, f32>,
    finds: Vec<(Deposit, Pt)>,
}

impl Folk {
    pub fn new(seed: u64) -> Self {
        Self {
            world: WorldSpec::default(),
            nav: NavGrid::new((0.0, 0.0, 4.0, 4.0)),
            footpaths: Vec::new(),
            agents: Vec::new(),
            brains: HashMap::new(),
            scripted: HashMap::new(),
            rng: Rng::new(seed),
            time: 0.0,
            train: TrainInfo { state: TrainState::Running },
            was_at_stop: false,
            next_id: 1,
            held: HashSet::new(),
            requests: HashMap::new(),
            work: Vec::new(),
            emptied: HashMap::new(),
            finds: Vec::new(),
        }
    }

    /// Pfandfunde seit dem letzten Abruf mit dem Ort, an dem gejubelt wird.
    pub fn take_finds(&mut self) -> Vec<(Deposit, Pt)> {
        std::mem::take(&mut self.finds)
    }

    /// Ist in dieser Mülltonne wieder etwas drin?
    pub fn bin_is_full(&self, id: &str) -> bool {
        self.emptied.get(id).is_none_or(|t| self.time - t >= BIN_REFILL_SECS)
    }

    /// Die Figur bleibt kurz stehen und winkt (nicht, während sie im Zug sitzt oder etwas tut).
    pub fn wave(&mut self, id: u32, secs: f32) {
        let Some(a) = self.agents.iter_mut().find(|a| a.id == id && matches!(a.activity, Activity::Idle | Activity::Walking)) else { return };
        a.plan = None;
        a.progress = 0.0;
        a.activity = Activity::Working(Task::Wave);
        a.timer = secs;
        a.set_duration(secs);
    }

    /// Die Tonne ist durchsucht: leer machen, Fund bestimmen und bei Erfolg jubeln.
    fn finish_rummage(&mut self, idx: usize) {
        let Some(bin) = self.agents[idx].work_at.take() else { return };
        self.emptied.insert(bin, self.time);
        let found = self.rng.chance(DEPOSIT_CHANCE).then(|| if self.rng.chance(CAN_SHARE) { Deposit::Can } else { Deposit::Bottle });
        let line = crate::lines::find_line(found, self.rng.below(1000) as u32);
        let a = &mut self.agents[idx];
        a.bubble = Some(Bubble { text: line.into(), left: BUBBLE_SECS });
        a.holding = found;
        if let Some(what) = found {
            a.activity = Activity::Working(Task::Cheer);
            a.timer = CHEER_SECS;
            a.set_duration(CHEER_SECS);
            a.remember(if what == Deposit::Can { "hat eine Pfanddose gefunden" } else { "hat eine Pfandflasche gefunden" });
            if self.finds.len() < MAX_WORK {
                self.finds.push((what, a.pos));
            }
        }
    }

    pub fn agents(&self) -> &[Agent] {
        &self.agents
    }

    pub fn footpaths(&self) -> &[Vec<Pt>] {
        &self.footpaths
    }

    pub fn world(&self) -> &WorldSpec {
        &self.world
    }

    pub fn nav(&self) -> &NavGrid {
        &self.nav
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    /// Holt ab, was die Figuren seit dem letzten Abruf an einem Ort getan haben; danach ist die Liste
    /// leer. Wer nie abholt (z. B. die Menü-Vorschau), verliert nur die ältesten Meldungen.
    pub fn take_work(&mut self) -> Vec<Work> {
        std::mem::take(&mut self.work)
    }

    /// Setzt die Welt neu auf (Gelände, Gleise, Orte), legt Fußwege an und holt Figuren aus Hindernissen heraus.
    pub fn set_world(&mut self, spec: WorldSpec) {
        let mut nav = NavGrid::new(spec.bounds);
        for &(x, y, r) in &spec.obstacles {
            nav.block_circle(x, y, r + OBSTACLE_MARGIN);
        }
        if spec.rails.len() > 1 {
            nav.block_polyline(&spec.rails, RAIL_BLOCK, true);
            nav.raise_cost_polyline(&spec.rails, RAIL_BLOCK + 0.5, 3.0, true);
        }
        self.footpaths = build_footpaths(&nav, &spec.places);
        for path in &self.footpaths {
            nav.scale_cost_polyline(path, PATH_WIDTH, PATH_COST, false);
        }
        self.nav = nav;
        self.world = spec;
        for idx in 0..self.agents.len() {
            self.keep_on_course(idx);
        }
    }

    /// Nach einem Umbau der Welt: Figur aus neuen Hindernissen holen, ihre Tätigkeit aber behalten.
    /// Ein Weg wird nur neu berechnet, wenn er zugebaut ist; ist das Ziel verschwunden oder
    /// unerreichbar, überlegt die Figur neu.
    fn keep_on_course(&mut self, idx: usize) {
        let activity = self.agents[idx].activity;
        // Im Zug gibt es nichts zu tun; wer sitzt, sitzt auf der Bank (die selbst ein Hindernis ist).
        if matches!(activity, Activity::Hidden | Activity::Sitting) {
            return;
        }
        let pos = self.agents[idx].pos;
        if !self.nav.is_free(pos) {
            if let Some(p) = self.nav.nearest_free(pos) {
                self.agents[idx].pos = p;
            }
        }
        let Some(plan) = self.agents[idx].plan.take() else { return };
        // Ziel verschwunden (z. B. das Beet wurde inzwischen abgeerntet): neu überlegen.
        if plan.place.as_deref().is_some_and(|id| self.world.place(id).is_none()) {
            self.give_up(idx);
            return;
        }
        let pos = self.agents[idx].pos;
        let clear = plan.path.iter().try_fold(pos, |from, &to| self.nav.line_free(from, to).then_some(to)).is_some();
        let Some(&target) = plan.path.back().filter(|_| !clear) else {
            self.agents[idx].plan = Some(plan); // Weg noch frei (oder schon angekommen)
            return;
        };
        match self.nav.path(pos, target) {
            Some(path) => {
                let mut path: VecDeque<Pt> = path.into();
                path.pop_front(); // erster Punkt = aktuelle Position
                self.agents[idx].closest = f32::INFINITY;
                self.agents[idx].stalled = 0.0;
                self.agents[idx].plan = Some(Plan { path, ..plan });
            }
            None => self.give_up(idx),
        }
    }

    fn give_up(&mut self, idx: usize) {
        let a = &mut self.agents[idx];
        a.plan = None;
        a.activity = Activity::Idle;
        a.timer = 0.0;
    }

    /// Erzeugt je Rolle eine Figur an einem passenden Ort.
    pub fn populate(&mut self, roles: &[Role]) {
        self.populate_known(roles, &[]);
    }

    /// Wie `populate`, aber Rollen mit bekannter Identität (Rolle, Name, Beschreibung) behalten sie; das Aussehen
    /// wird neu gewürfelt. Neue Namen sind eindeutig auch gegenüber den bekannten.
    pub fn populate_known(&mut self, roles: &[Role], known: &[(Role, String, String)]) {
        let reserved: Vec<&str> = known.iter().map(|(_, name, _)| name.as_str()).collect();
        for &role in roles {
            let spot = self.spawn_point(role);
            let (mut name, mut persona, mut look) = make_person(&mut self.rng, role);
            // Namen sollen eindeutig sein (man erkennt die Leute daran); notfalls neu würfeln
            if let Some((_, known_name, known_persona)) = known.iter().find(|(r, _, _)| *r == role) {
                name = known_name.clone();
                persona = known_persona.clone();
            } else {
                for _ in 0..40 {
                    if !self.agents.iter().any(|a| a.name == name) && !reserved.contains(&name.as_str()) {
                        break;
                    }
                    (name, persona, look) = make_person(&mut self.rng, role);
                }
            }
            let id = self.next_id;
            self.next_id += 1;
            let mut agent = Agent::new(id, name, role, persona, look, spot);
            agent.heading = self.rng.range(-3.1, 3.1);
            agent.timer = self.rng.range(0.0, 2.0);
            self.scripted.insert(id, ScriptedBrain::new(id as u64 * 7919 + 13));
            self.agents.push(agent);
        }
    }

    fn spawn_point(&mut self, role: Role) -> Pt {
        let kinds: &[PlaceKind] = match role {
            Role::StationMaster | Role::Passenger => &[PlaceKind::Platform, PlaceKind::Bench],
            Role::Farmer => &[PlaceKind::Field, PlaceKind::Barn, PlaceKind::House],
            Role::Keeper => &[PlaceKind::Pen, PlaceKind::Barn],
            Role::Gardener => &[PlaceKind::FlowerBed, PlaceKind::House],
            Role::Villager | Role::Child => &[PlaceKind::House, PlaceKind::Pond, PlaceKind::Bench],
            Role::Collector => &[PlaceKind::Bin, PlaceKind::Bench],
        };
        let candidates: Vec<Pt> = self.world.places.iter().filter(|p| kinds.contains(&p.kind)).map(|p| p.approach).collect();
        let base = if candidates.is_empty() {
            let (x0, y0, x1, y1) = self.world.bounds;
            ((x0 + x1) / 2.0, (y0 + y1) / 2.0)
        } else {
            candidates[self.rng.below(candidates.len())]
        };
        let jitter = (base.0 + self.rng.range(-0.6, 0.6), base.1 + self.rng.range(-0.6, 0.6));
        self.nav.nearest_free(jitter).or_else(|| self.nav.nearest_free(base)).unwrap_or(base)
    }

    /// Ersetzt nur die Orte (Zustand von Beeten und Gehegen); Gelände und Wege bleiben, laufende Wege auch.
    pub fn set_places(&mut self, places: Vec<Place>) {
        self.world.places = places;
    }

    /// Ersetzt das Gehirn einer Figur (z. B. durch ein LLM).
    pub fn set_brain(&mut self, agent_id: u32, brain: Box<dyn Brain>) {
        self.brains.insert(agent_id, brain);
    }

    /// Lässt eine Figur etwas sagen.
    pub fn say(&mut self, agent_id: u32, text: impl Into<String>) {
        if let Some(a) = self.agents.iter_mut().find(|a| a.id == agent_id) {
            a.bubble = Some(Bubble { text: text.into(), left: BUBBLE_SECS });
        }
    }

    /// Die Figur, die dem Punkt am nächsten ist (höchstens `radius` entfernt, nur sichtbare).
    pub fn agent_near(&self, p: Pt, radius: f32) -> Option<&Agent> {
        self.agents
            .iter()
            .filter(|a| a.is_visible())
            .map(|a| (dist(a.pos, p), a))
            .filter(|(d, _)| *d <= radius)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, a)| a)
    }

    // ---------- Simulation ----------

    pub fn update(&mut self, dt: f32, train: TrainInfo) {
        let dt = dt.min(0.1);
        self.time += dt;
        self.train = train;
        let at_stop = matches!(train.state, TrainState::Stopped { .. });
        if at_stop && !self.was_at_stop {
            self.alight_passengers();
        }
        self.was_at_stop = at_stop;
        for idx in 0..self.agents.len() {
            self.step(idx, dt);
        }
        self.separate();
        for a in &mut self.agents {
            if let Some(b) = &mut a.bubble {
                b.left -= dt;
            }
            if a.bubble.as_ref().is_some_and(|b| b.left <= 0.0) {
                a.bubble = None;
            }
        }
    }

    fn alight_passengers(&mut self) {
        let Some(platform) = self.world.of_kind(PlaceKind::Platform).next().map(|p| p.approach) else { return };
        let mut n = 0.0;
        for i in 0..self.agents.len() {
            if self.agents[i].activity == Activity::Hidden && self.agents[i].alight_on_stop {
                let spot = self.nav.nearest_free((platform.0 + n * 0.45 - 0.5, platform.1 + n * 0.2)).unwrap_or(platform);
                n += 1.0;
                let a = &mut self.agents[i];
                a.pos = spot;
                a.activity = Activity::Idle;
                a.alight_on_stop = false;
                a.timer = 0.4 * n;
                a.bubble = Some(Bubble { text: "Endlich da!".into(), left: BUBBLE_SECS });
                a.remember("ist mit dem Zug angekommen");
            }
        }
    }

    /// Die Figur mit dieser Kennung.
    pub fn agent(&self, id: u32) -> Option<&Agent> {
        self.agents.iter().find(|a| a.id == id)
    }

    fn index_of(&self, id: u32) -> Option<usize> {
        self.agents.iter().position(|a| a.id == id)
    }

    /// Alle gültigen Aktionen der Figur mit dieser Kennung (leer, wenn es sie nicht gibt).
    pub fn choices_of(&self, id: u32) -> Vec<Choice> {
        self.index_of(id).map(|i| self.choices(i)).unwrap_or_default()
    }

    /// Hält die Figur an, damit sie mit dem Spieler sprechen kann. `false`, wenn es sie nicht gibt oder sie im Zug sitzt.
    pub fn hold(&mut self, id: u32) -> bool {
        let Some(idx) = self.index_of(id) else { return false };
        if self.agents[idx].activity == Activity::Hidden {
            return false;
        }
        self.held.insert(id);
        let a = &mut self.agents[idx];
        a.activity = Activity::Talking;
        a.plan = None;
        true
    }

    /// Merkt eine Bitte vor, die die Figur beim Freigeben erfüllt; nur angebotene Wahlen sind möglich.
    pub fn request(&mut self, id: u32, choice_id: &str) -> bool {
        if !self.choices_of(id).iter().any(|c| c.id == choice_id) {
            return false;
        }
        self.requests.insert(id, choice_id.to_string());
        true
    }

    /// Gibt die Figur frei und führt eine vorgemerkte Bitte aus, wenn sie noch möglich ist.
    pub fn release(&mut self, id: u32) {
        let Some(idx) = self.index_of(id) else { return };
        let wanted = self.requests.remove(&id);
        if !self.held.remove(&id) {
            return;
        }
        let a = &mut self.agents[idx];
        a.activity = Activity::Idle;
        a.timer = 0.3;
        if let Some(choice) = wanted.and_then(|w| self.choices(idx).into_iter().find(|c| c.id == w)) {
            self.apply(idx, &choice, &Decision { choice: choice.id.clone(), say: None });
        }
    }

    fn step(&mut self, idx: usize, dt: f32) {
        if self.held.contains(&self.agents[idx].id) && self.agents[idx].activity != Activity::Hidden {
            self.agents[idx].activity = Activity::Talking; // spricht gerade mit dem Spieler: bleibt stehen
            return;
        }
        match self.agents[idx].activity {
            Activity::Hidden => {}
            Activity::Idle => {
                if self.agents[idx].timer > 0.0 {
                    self.agents[idx].timer -= dt;
                } else {
                    self.decide(idx);
                }
            }
            Activity::Walking => self.walk(idx, dt),
            Activity::Working(_) | Activity::Sitting | Activity::Talking => {
                let a = &mut self.agents[idx];
                a.timer -= dt;
                a.progress = (a.progress + dt / a.duration().max(0.1)).min(1.0);
                if a.timer <= 0.0 {
                    let rummaged = a.activity == Activity::Working(Task::Rummage);
                    a.activity = Activity::Idle;
                    a.progress = 0.0;
                    a.timer = 0.0;
                    a.holding = None;
                    if rummaged {
                        self.finish_rummage(idx);
                    }
                }
            }
        }
    }

    fn walk(&mut self, idx: usize, dt: f32) {
        let speed = self.agents[idx].role.speed();
        let Some(target) = self.agents[idx].plan.as_ref().and_then(|p| p.path.front().copied()) else {
            self.finish_plan(idx);
            return;
        };
        let a = &mut self.agents[idx];
        let d = dist(a.pos, target);
        let step = speed * dt;
        if d > ARRIVE_EPS {
            a.heading = turn_towards(a.heading, angle_to(a.pos, target), TURN_RATE * dt);
        }
        if d <= step.max(ARRIVE_EPS) {
            a.pos = target;
            a.closest = f32::INFINITY;
            a.stalled = 0.0;
            if let Some(plan) = &mut a.plan {
                plan.path.pop_front();
            }
        } else {
            let next = (a.pos.0 + (target.0 - a.pos.0) / d * step, a.pos.1 + (target.1 - a.pos.1) / d * step);
            // Kommt die Figur dem Wegpunkt nicht mehr näher, schiebt das Sicherheitsnetz sie an einer Ecke immer wieder zurück
            // (dann bis zum nächsten Wegpunkt durchgehen lassen, sonst wird sie sofort wieder zurückgeschoben)
            if a.stalled <= STALL_SECS && d < a.closest - 0.02 {
                a.closest = d;
                a.stalled = 0.0;
            } else {
                a.stalled += dt;
            }
            let cut_corner = a.stalled > STALL_SECS;
            // Sicherheitsnetz: nie in gesperrtes Gelände treten (Ecken des Rasters), außer sie hinge sonst für immer fest
            a.pos = if cut_corner || self.nav.is_free(next) { next } else { self.nav.nearest_free(next).unwrap_or(a.pos) };
            a.walk_phase += step * 4.6;
        }
        if self.agents[idx].plan.as_ref().is_some_and(|p| p.path.is_empty()) {
            self.finish_plan(idx);
        }
    }

    fn finish_plan(&mut self, idx: usize) {
        let Some(plan) = self.agents[idx].plan.take() else {
            self.agents[idx].activity = Activity::Idle;
            return;
        };
        let place_pos = plan.place.as_deref().and_then(|id| self.world.place(id)).map(|p| p.pos);
        let train_at_station = self.train.at_station();
        let rail_point = self.world.rails.first().copied();
        // Was die Figur jetzt an diesem Ort tut, für die Außenwelt vormerken (siehe `take_work`).
        let work = match (plan.then, plan.place.clone()) {
            (Then::Work(task, _), Some(place)) => Some(Work { agent: self.agents[idx].id, role: self.agents[idx].role, place, task }),
            _ => None,
        };
        let a = &mut self.agents[idx];
        a.progress = 0.0;
        a.work_at = plan.place.clone();
        match plan.then {
            Then::Idle(t) => {
                a.activity = Activity::Idle;
                a.timer = t;
            }
            Then::Work(task, t) => {
                if let Some(p) = place_pos {
                    a.heading = angle_to(a.pos, p);
                }
                a.activity = Activity::Working(task);
                a.timer = t;
                a.set_duration(t);
            }
            Then::Sit(t) => {
                if let Some(p) = place_pos {
                    a.heading = angle_to(a.pos, p);
                    a.pos = p;
                }
                a.activity = Activity::Sitting;
                a.timer = t;
                a.set_duration(t);
            }
            Then::Wave(t) => {
                if let Some(p) = rail_point.or(place_pos) {
                    a.heading = angle_to(a.pos, p);
                }
                a.activity = Activity::Working(Task::Wave);
                a.timer = t;
                a.set_duration(t);
            }
            Then::Board => {
                if train_at_station {
                    a.activity = Activity::Hidden;
                    a.alight_on_stop = true;
                    a.remember("ist in den Zug gestiegen");
                } else {
                    a.activity = Activity::Idle;
                    a.timer = 2.0;
                }
            }
        }
        if let Some(work) = work {
            if self.work.len() >= MAX_WORK {
                self.work.remove(0);
            }
            self.work.push(work);
        }
    }

    fn separate(&mut self) {
        let n = self.agents.len();
        for i in 0..n {
            for j in (i + 1)..n {
                if !self.agents[i].is_visible() || !self.agents[j].is_visible() {
                    continue;
                }
                // Zwei, die sich auf einem schmalen Weg gegenüberstehen, schöben sich sonst endlos zurück: aneinander vorbeilassen
                if self.agents[i].stalled > STALL_SECS || self.agents[j].stalled > STALL_SECS {
                    continue;
                }
                let (pi, pj) = (self.agents[i].pos, self.agents[j].pos);
                let d = dist(pi, pj);
                if d < SEPARATION && d > 1e-4 {
                    let push = (SEPARATION - d) / 2.0;
                    let (ux, uy) = ((pi.0 - pj.0) / d, (pi.1 - pj.1) / d);
                    for (k, sign) in [(i, 1.0), (j, -1.0)] {
                        if matches!(self.agents[k].activity, Activity::Walking | Activity::Idle) {
                            let np = (self.agents[k].pos.0 + ux * push * sign, self.agents[k].pos.1 + uy * push * sign);
                            if self.nav.is_free(np) {
                                self.agents[k].pos = np;
                            }
                        }
                    }
                }
            }
        }
    }

    // ---------- Entscheidungen ----------

    fn decide(&mut self, idx: usize) {
        let obs = self.observe(idx);
        let id = self.agents[idx].id;
        let decision = match self.brains.get_mut(&id) {
            Some(brain) => brain.decide(&obs),
            None => self.scripted.get_mut(&id).and_then(|b| b.decide(&obs)),
        };
        let Some(decision) = decision else {
            self.agents[idx].timer = 0.8; // später noch einmal fragen
            return;
        };
        let choice = obs.choices.iter().find(|c| c.id == decision.choice).cloned().or_else(|| {
            // ungültige Wahl (z. B. vom LLM): auf das regelbasierte Gehirn ausweichen
            self.scripted.get_mut(&id).and_then(|b| b.decide(&obs)).and_then(|d| obs.choices.iter().find(|c| c.id == d.choice).cloned())
        });
        let Some(choice) = choice else {
            self.agents[idx].timer = 1.5;
            return;
        };
        self.apply(idx, &choice, &decision);
    }

    fn apply(&mut self, idx: usize, choice: &Choice, decision: &Decision) {
        let a = &mut self.agents[idx];
        a.remember(choice.text.clone());
        a.recent_tags.push(choice.tag);
        if a.recent_tags.len() > 4 {
            a.recent_tags.remove(0);
        }
        if let Some(say) = &decision.say {
            a.bubble = Some(Bubble { text: say.clone(), left: BUBBLE_SECS });
        }
        match &choice.intent {
            Intent::Go { place, then } => self.start_go(idx, place, *then),
            Intent::Wait(secs) => {
                self.agents[idx].timer = *secs;
            }
            Intent::Wander => {
                let pos = self.agents[idx].pos;
                let target = (pos.0 + self.rng.range(-5.0, 5.0), pos.1 + self.rng.range(-5.0, 5.0));
                let pause = self.rng.range(1.0, 3.0);
                match self.nav.path(pos, target) {
                    Some(path) if path.len() > 1 => self.start_path(idx, path, Then::Idle(pause), None),
                    _ => self.agents[idx].timer = 1.5,
                }
            }
            Intent::Chat { with } => self.start_chat(idx, *with),
        }
    }

    fn start_go(&mut self, idx: usize, place_id: &str, then: Then) {
        let Some(place) = self.world.place(place_id).cloned() else {
            self.agents[idx].timer = 1.5;
            return;
        };
        match self.nav.path(self.agents[idx].pos, place.approach) {
            Some(path) => self.start_path(idx, path, then, Some(place.id)),
            None => self.agents[idx].timer = 2.0,
        }
    }

    fn start_path(&mut self, idx: usize, path: Vec<Pt>, then: Then, place: Option<String>) {
        let a = &mut self.agents[idx];
        let mut path: VecDeque<Pt> = path.into();
        path.pop_front(); // erster Punkt = aktuelle Position
        a.closest = f32::INFINITY;
        a.stalled = 0.0;
        a.plan = Some(Plan { path, then, place });
        a.activity = Activity::Walking;
    }

    fn start_chat(&mut self, idx: usize, with: u32) {
        let Some(other) = self.agents.iter().position(|b| b.id == with && b.is_visible()) else {
            self.agents[idx].timer = 1.0;
            return;
        };
        if other == idx || dist(self.agents[idx].pos, self.agents[other].pos) > CHAT_RADIUS * 1.5 {
            self.agents[idx].timer = 1.0;
            return;
        }
        let secs = self.rng.range(4.0, 7.0);
        let (pa, pb) = (self.agents[idx].pos, self.agents[other].pos);
        let names = (self.agents[idx].name.clone(), self.agents[other].name.clone());
        for (i, toward, who) in [(idx, pb, names.1), (other, pa, names.0)] {
            let a = &mut self.agents[i];
            a.heading = angle_to(a.pos, toward);
            a.plan = None;
            a.activity = Activity::Talking;
            a.timer = secs;
            a.set_duration(secs);
            a.progress = 0.0;
            a.bubble = Some(Bubble { text: "…".into(), left: secs.min(BUBBLE_SECS) });
            a.remember(format!("hat sich mit {who} unterhalten"));
        }
    }

    pub fn observe(&self, idx: usize) -> Observation {
        let a = &self.agents[idx];
        let mut places: Vec<(String, PlaceKind, f32, String)> = self.world.places.iter().map(|p| (p.id.clone(), p.kind, dist(a.pos, p.pos), p.note.clone())).collect();
        places.sort_by(|x, y| x.2.total_cmp(&y.2));
        places.truncate(10);
        let nearby = self
            .agents
            .iter()
            .filter(|b| b.id != a.id && b.is_visible())
            .map(|b| (b.id, b.name.clone(), dist(a.pos, b.pos)))
            .filter(|(_, _, d)| *d <= NEARBY)
            .collect();
        Observation {
            time: self.time,
            name: a.name.clone(),
            role: a.role,
            persona: a.persona.clone(),
            activity: a.activity,
            pos: a.pos,
            places,
            train: self.train,
            nearby,
            recent: a.memory.clone(),
            choices: self.choices(idx),
        }
    }

    /// Alle gültigen Aktionen dieser Figur gerade jetzt.
    pub fn choices(&self, idx: usize) -> Vec<Choice> {
        let a = &self.agents[idx];
        let mut out: Vec<Choice> = Vec::new();
        let nearest = |kind: PlaceKind, attention: Option<bool>| -> Vec<&Place> {
            let mut v: Vec<&Place> = self.world.of_kind(kind).filter(|p| attention.is_none_or(|w| p.attention == w)).collect();
            v.sort_by(|x, y| dist(a.pos, x.pos).total_cmp(&dist(a.pos, y.pos)));
            v
        };
        let go = |tag: Tag, verb: &str, place: &Place, then: Then, text: String| Choice { id: format!("{verb}@{}", place.id), intent: Intent::Go { place: place.id.clone(), then }, text, tag };

        // gemeinsam: spazieren, Bank, Haus, Teich, Unterhaltung
        out.push(Choice { id: "wander".into(), intent: Intent::Wander, text: "Ein Stück spazieren gehen".into(), tag: Tag::Explore });
        if let Some(b) = nearest(PlaceKind::Bench, None).first() {
            out.push(go(Tag::Rest, "sit", b, Then::Sit(self.rng_peek(a.id, 8.0, 14.0)), "Sich auf die Bank setzen und ausruhen".into()));
        }
        if let Some(h) = nearest(PlaceKind::House, None).get(1).or(nearest(PlaceKind::House, None).first()) {
            out.push(go(Tag::Home, "visit", h, Then::Idle(3.0), "Zum Haus gehen und kurz verweilen".into()));
        }
        if let Some(p) = nearest(PlaceKind::Pond, None).first() {
            out.push(go(Tag::Explore, "pond", p, Then::Work(Task::Look, 5.0), "Am Teich stehen und aufs Wasser schauen".into()));
        }
        for (id, name, d) in self.nearby_visible(a) {
            if d <= CHAT_RADIUS {
                out.push(Choice { id: format!("chat@{id}"), intent: Intent::Chat { with: id }, text: format!("Mit {name} plaudern"), tag: Tag::Socialize });
            }
        }

        // rollenspezifisch
        match a.role {
            Role::Farmer => {
                for p in nearest(PlaceKind::Field, Some(true)).into_iter().take(3) {
                    out.push(go(Tag::Harvest, "harvest", p, Then::Work(Task::Harvest, 6.0), format!("Das Beet{} ist {}: ernten", named(p), p.note)));
                }
                for p in nearest(PlaceKind::Tree, Some(true)).into_iter().take(2) {
                    out.push(go(Tag::Harvest, "harvest", p, Then::Work(Task::Harvest, 7.0), format!("Der Baum{} {}: pflücken", named(p), p.note)));
                }
                for p in nearest(PlaceKind::Pen, Some(true)).into_iter().take(2) {
                    out.push(go(Tag::Feed, "feed", p, Then::Work(Task::Feed, 6.0), format!("Das Tier im Gehege{} ist {}: füttern", named(p), p.note)));
                }
                for p in nearest(PlaceKind::Field, Some(false)).into_iter().take(2) {
                    out.push(go(Tag::Tend, "hoe", p, Then::Work(Task::Hoe, 4.5), format!("Das Beet{} hacken und pflegen ({})", named(p), p.note)));
                }
            }
            Role::Keeper => {
                for p in nearest(PlaceKind::Pen, Some(true)).into_iter().take(3) {
                    out.push(go(Tag::Feed, "feed", p, Then::Work(Task::Feed, 6.0), format!("Das Tier im Gehege{} ist {}: füttern", named(p), p.note)));
                }
                for p in nearest(PlaceKind::Pen, Some(false)).into_iter().take(2) {
                    out.push(go(Tag::Tend, "brush", p, Then::Work(Task::Brush, 4.5), format!("Das Tier im Gehege{} bürsten und streicheln", named(p))));
                }
            }
            Role::Gardener => {
                for p in nearest(PlaceKind::FlowerBed, None).into_iter().take(3) {
                    out.push(go(Tag::Tend, "water", p, Then::Work(Task::Water, 5.0), format!("Das Blumenbeet{} gießen ({})", named(p), p.note)));
                }
                for p in nearest(PlaceKind::Field, Some(false)).into_iter().take(1) {
                    out.push(go(Tag::Tend, "water", p, Then::Work(Task::Water, 5.0), format!("Das Beet{} gießen", named(p))));
                }
            }
            Role::StationMaster => {
                if let Some(p) = nearest(PlaceKind::Platform, None).first() {
                    let coming = matches!(self.train.state, TrainState::Arriving { eta } if eta < 18.0) || matches!(self.train.state, TrainState::Stopped { .. });
                    if coming {
                        out.push(go(Tag::Meet, "meet", p, Then::Wave(8.0), "Dem Zug am Bahnsteig entgegengehen und winken".into()));
                    }
                    out.push(go(Tag::Patrol, "patrol", p, Then::Idle(6.0), "Auf dem Bahnsteig nach dem Rechten sehen".into()));
                }
            }
            Role::Passenger => {
                if let Some(p) = nearest(PlaceKind::Platform, None).first() {
                    if self.train.at_station() {
                        out.push(go(Tag::Board, "board", p, Then::Board, "In den Zug einsteigen".into()));
                    } else {
                        out.push(go(Tag::Rest, "wait", p, Then::Idle(5.0), "Am Bahnsteig auf den Zug warten".into()));
                    }
                }
            }
            Role::Collector => {
                for p in nearest(PlaceKind::Bin, None).into_iter().filter(|p| self.bin_is_full(&p.id)).take(1) {
                    out.push(go(Tag::Collect, "rummage", p, Then::Work(Task::Rummage, RUMMAGE_SECS), "Die Mülltonne leeren und nach Pfand schauen".into()));
                }
            }
            Role::Villager | Role::Child => {
                for p in nearest(PlaceKind::Field, None).into_iter().take(1) {
                    out.push(go(Tag::Explore, "watch", p, Then::Work(Task::Look, 4.0), format!("Das Beet{} anschauen", named(p))));
                }
                for p in nearest(PlaceKind::Tree, None).into_iter().take(1) {
                    out.push(go(Tag::Explore, "tree", p, Then::Work(Task::Look, 4.0), "Unter dem Baum stehen und hinaufschauen".into()));
                }
            }
        }
        out
    }

    fn nearby_visible(&self, a: &Agent) -> Vec<(u32, String, f32)> {
        self.agents.iter().filter(|b| b.id != a.id && b.is_visible() && matches!(b.activity, Activity::Idle | Activity::Walking)).map(|b| (b.id, b.name.clone(), dist(a.pos, b.pos))).collect()
    }

    /// Zeitspanne aus Kennung und Tageszeit abgeleitet (ohne den Zufallsgenerator zu verändern).
    fn rng_peek(&self, id: u32, lo: f32, hi: f32) -> f32 {
        let mut r = Rng::new(id as u64 * 31 + (self.time as u64 / 10));
        r.range(lo, hi)
    }
}

impl Agent {
    pub(crate) fn duration(&self) -> f32 {
        self.progress_total
    }

    pub(crate) fn set_duration(&mut self, secs: f32) {
        self.progress_total = secs;
    }
}

/// „ (Schaf)“ für Texte an Spieler und KI; nie die interne Kennung wie `pen_4_12`.
fn named(p: &crate::world::Place) -> String {
    if p.name.is_empty() { String::new() } else { format!(" ({})", p.name) }
}

