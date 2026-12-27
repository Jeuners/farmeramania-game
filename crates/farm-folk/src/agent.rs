//! Eine Figur: Rolle, Aussehen, Persönlichkeit und der aktuelle Zustand.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::brain::Then;
use crate::Pt;

pub type Rgb = (f32, f32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Farmer,
    Keeper,
    Gardener,
    StationMaster,
    Passenger,
    Villager,
    Child,
    /// Jeuner: geht spazieren, leert die Mülltonnen und sammelt Pfand
    Collector,
}

impl Role {
    /// Alle Typen, in Anzeigereihenfolge.
    pub const ALL: [Role; 8] = [Role::StationMaster, Role::Farmer, Role::Keeper, Role::Gardener, Role::Villager, Role::Child, Role::Passenger, Role::Collector];

    pub fn label(self) -> &'static str {
        match self {
            Role::Farmer => "Bauer",
            Role::Keeper => "Tierpfleger",
            Role::Gardener => "Gärtner",
            Role::StationMaster => "Bahnhofsvorsteher",
            Role::Passenger => "Reisender",
            Role::Villager => "Dorfbewohner",
            Role::Child => "Kind",
            Role::Collector => "Pfandsammler",
        }
    }

    /// Gehgeschwindigkeit in Kacheln je Sekunde.
    pub fn speed(self) -> f32 {
        match self {
            Role::Child => 0.95,
            Role::Collector => 0.85,
            Role::StationMaster | Role::Farmer => 0.7,
            _ => 0.62,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hat {
    None,
    Straw,
    Cap,
    Beret,
    Conductor,
    Kerchief,
    /// abgewetzte Jeanskappe mit Schriftzug
    Denim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gear {
    None,
    Basket,
    Shovel,
    Bag,
    Flag,
    Bucket,
    Lantern,
    /// Tragetasche, aus der Flaschen schauen
    BottleBag,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub skin: Rgb,
    pub hair: Rgb,
    /// 0 kurz, 1 mittel, 2 lang/Zopf, 3 Glatze
    pub hair_style: u8,
    pub shirt: Rgb,
    pub trousers: Rgb,
    pub hat: Hat,
    pub gear: Gear,
    /// Körpergröße relativ zu einem Erwachsenen
    pub height: f32,
    /// trägt ein Kleid statt Hose
    pub dress: bool,
    /// Farbe von Bart und Schnurrbart
    #[serde(default)]
    pub beard: Option<Rgb>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Task {
    Harvest,
    Feed,
    Water,
    Hoe,
    Brush,
    Wave,
    Look,
    /// in einer Mülltonne nach Pfand suchen
    Rummage,
    /// sich über einen Fund freuen
    Cheer,
}

/// Was in einer Mülltonne stecken kann.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Deposit {
    Bottle,
    Can,
}

impl Task {
    pub fn label(self) -> &'static str {
        match self {
            Task::Harvest => "erntet",
            Task::Feed => "füttert",
            Task::Water => "gießt",
            Task::Hoe => "hackt",
            Task::Brush => "pflegt die Tiere",
            Task::Wave => "winkt dem Zug",
            Task::Look => "schaut sich um",
            Task::Rummage => "leert die Mülltonne",
            Task::Cheer => "freut sich über Pfand",
        }
    }
}

/// Was eine Figur an einem Ort wirklich tut. `farm-folk` weiß nicht, was das für den Spielstand
/// bedeutet: die Welt außerhalb entscheidet, ob daraus eine echte Handlung wird (siehe `Folk::take_work`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    /// Kennung der Figur
    pub agent: u32,
    pub role: Role,
    /// Kennung des Ortes, z. B. `field_3_4`
    pub place: String,
    pub task: Task,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Activity {
    Idle,
    Walking,
    Working(Task),
    Sitting,
    Talking,
    /// im Zug (nicht sichtbar)
    Hidden,
}

impl Activity {
    pub fn label(self) -> &'static str {
        match self {
            Activity::Idle => "überlegt",
            Activity::Walking => "geht spazieren",
            Activity::Working(task) => task.label(),
            Activity::Sitting => "ruht sich aus",
            Activity::Talking => "unterhält sich",
            Activity::Hidden => "sitzt im Zug",
        }
    }
}

/// Eine Sprechblase über dem Kopf.
#[derive(Debug, Clone, PartialEq)]
pub struct Bubble {
    pub text: String,
    pub left: f32,
}

/// Was die Figur gerade vorhat: Weg und was danach geschieht.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub path: VecDeque<Pt>,
    pub then: Then,
    pub place: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Agent {
    pub id: u32,
    pub name: String,
    pub role: Role,
    /// Kurzbeschreibung der Persönlichkeit (für Anzeige und als Kontext für ein LLM)
    pub persona: String,
    pub look: Look,
    pub pos: Pt,
    /// Blickrichtung in Gartenkoordinaten (Bogenmaß)
    pub heading: f32,
    pub activity: Activity,
    /// Fortschritt der aktuellen Tätigkeit 0..1
    pub progress: f32,
    /// Laufphase (wächst beim Gehen), treibt die Beinbewegung
    pub walk_phase: f32,
    pub bubble: Option<Bubble>,
    pub(crate) plan: Option<Plan>,
    pub(crate) timer: f32,
    /// Gesamtdauer der aktuellen Tätigkeit in Sekunden
    pub(crate) progress_total: f32,
    /// kurze Erinnerung an die letzten Tätigkeiten (Text), neueste zuletzt
    pub memory: Vec<String>,
    /// Fund, den die Figur gerade hochhält
    pub holding: Option<Deposit>,
    /// Ort der laufenden Tätigkeit
    pub(crate) work_at: Option<String>,
    /// Kleinste Entfernung zum nächsten Wegpunkt bisher, und wie lange sie nicht mehr kleiner wurde
    pub(crate) closest: f32,
    pub(crate) stalled: f32,
    pub(crate) alight_on_stop: bool,
    pub(crate) recent_tags: Vec<crate::brain::Tag>,
}

impl Agent {
    pub fn new(id: u32, name: String, role: Role, persona: String, look: Look, pos: Pt) -> Self {
        Self {
            id,
            name,
            role,
            persona,
            look,
            pos,
            heading: 0.0,
            activity: Activity::Idle,
            progress: 0.0,
            walk_phase: 0.0,
            bubble: None,
            plan: None,
            timer: 0.0,
            progress_total: 1.0,
            memory: Vec::new(),
            holding: None,
            work_at: None,
            closest: f32::INFINITY,
            stalled: 0.0,
            alight_on_stop: false,
            recent_tags: Vec::new(),
        }
    }

    pub fn is_visible(&self) -> bool {
        self.activity != Activity::Hidden
    }

    pub fn remember(&mut self, text: impl Into<String>) {
        self.memory.push(text.into());
        if self.memory.len() > 6 {
            self.memory.remove(0);
        }
    }
}
