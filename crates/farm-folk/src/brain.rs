//! Entscheidungen: Die Engine bietet gültige Aktionen an (`Choice`), ein Gehirn wählt eine aus.
//! So kann ein regelbasiertes Gehirn oder ein LLM entscheiden, ohne etwas Unmögliches zu tun.

use crate::agent::{Activity, Role, Task};
use crate::train::TrainState;
use crate::world::PlaceKind;
use crate::Pt;

/// Was nach dem Hingehen passiert.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Then {
    Idle(f32),
    Work(Task, f32),
    Sit(f32),
    /// in den Zug steigen
    Board,
    /// dem Zug winken
    Wave(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Intent {
    Go { place: String, then: Then },
    /// mit einer Figur in der Nähe sprechen
    Chat { with: u32 },
    Wait(f32),
    /// ein Stück spazieren gehen
    Wander,
}

/// Grobe Art einer Aktion; das regelbasierte Gehirn gewichtet danach, ein LLM sieht den Text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tag {
    Harvest,
    Feed,
    Tend,
    Patrol,
    Rest,
    Socialize,
    Explore,
    Home,
    Meet,
    Board,
    /// Mülltonnen leeren
    Collect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// Stabile Kennung, z. B. `harvest@field_3_4`
    pub id: String,
    pub intent: Intent,
    /// Beschreibung in Worten (für ein LLM und die Anzeige)
    pub text: String,
    pub tag: Tag,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrainInfo {
    pub state: TrainState,
}

impl TrainInfo {
    pub fn describe(&self) -> String {
        match self.state {
            TrainState::Running => "Der Zug fährt seine Runde.".to_string(),
            TrainState::Arriving { eta } => format!("Der Zug fährt in etwa {:.0} Sekunden im Bahnhof ein.", eta.ceil()),
            TrainState::Stopped { left } => format!("Der Zug steht im Bahnhof und fährt in {:.0} Sekunden ab.", left.ceil()),
            TrainState::Departing => "Der Zug fährt gerade aus dem Bahnhof.".to_string(),
        }
    }

    pub fn at_station(&self) -> bool {
        matches!(self.state, TrainState::Arriving { .. } | TrainState::Stopped { .. })
    }
}

/// Alles, was eine Figur für ihre Entscheidung wissen darf.
#[derive(Debug, Clone)]
pub struct Observation {
    pub time: f32,
    pub name: String,
    pub role: Role,
    pub persona: String,
    pub activity: Activity,
    pub pos: Pt,
    /// Orte in der Nähe: (Kennung, Art, Entfernung, Zustand)
    pub places: Vec<(String, PlaceKind, f32, String)>,
    pub train: TrainInfo,
    /// Figuren in der Nähe: (Kennung, Name, Entfernung)
    pub nearby: Vec<(u32, String, f32)>,
    pub recent: Vec<String>,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    /// Kennung einer der angebotenen `Choice`s
    pub choice: String,
    /// Optional etwas, das die Figur dabei sagt (Sprechblase)
    pub say: Option<String>,
}

pub trait Brain: Send {
    /// `None`: noch keine Entscheidung (z. B. ein LLM antwortet noch); später erneut fragen.
    fn decide(&mut self, obs: &Observation) -> Option<Decision>;

    fn name(&self) -> &str {
        "gehirn"
    }
}
