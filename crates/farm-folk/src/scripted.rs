//! Das Standard-Gehirn: wählt unter den angebotenen Aktionen nach Rolle, mit etwas Zufall und ohne Wiederholungen.

use crate::agent::Role;
use crate::brain::{Brain, Decision, Observation, Tag};
use crate::rng::Rng;

pub struct ScriptedBrain {
    rng: Rng,
    last: Vec<Tag>,
}

impl ScriptedBrain {
    pub fn new(seed: u64) -> Self {
        Self { rng: Rng::new(seed), last: Vec::new() }
    }
}

/// Wie gern tut diese Rolle das? (höher = lieber)
pub fn weight(role: Role, tag: Tag) -> f32 {
    use Tag::*;
    match (role, tag) {
        (Role::Farmer, Harvest) => 6.0,
        (Role::Farmer, Feed) => 5.0,
        (Role::Farmer, Tend) => 2.5,
        (Role::Keeper, Feed) => 6.0,
        (Role::Keeper, Tend) => 3.0,
        (Role::Gardener, Tend) => 3.5,
        (Role::StationMaster, Meet) => 8.0,
        (Role::StationMaster, Patrol) => 2.5,
        (Role::Passenger, Board) => 9.0,
        (Role::Passenger, Rest) => 3.0,
        (Role::Child, Explore) => 3.5,
        (Role::Collector, Collect) => 11.0,
        (Role::Collector, Explore) => 2.6,
        (Role::Villager, Explore) => 1.8,
        (_, Socialize) => 1.6,
        (_, Rest) => 1.0,
        (_, Home) => 0.8,
        (_, Explore) => 0.9,
        (_, Patrol) => 0.4,
        _ => 0.3,
    }
}

impl Brain for ScriptedBrain {
    fn decide(&mut self, obs: &Observation) -> Option<Decision> {
        let mut best: Option<(f32, &str, Tag)> = None;
        for choice in &obs.choices {
            let mut score = weight(obs.role, choice.tag) + self.rng.range(0.0, 1.4);
            if self.last.last() == Some(&choice.tag) {
                score *= 0.35; // nicht dreimal dasselbe
            } else if self.last.contains(&choice.tag) {
                score *= 0.75;
            }
            if best.is_none_or(|(s, _, _)| score > s) {
                best = Some((score, choice.id.as_str(), choice.tag));
            }
        }
        let (_, id, tag) = best?;
        self.last.push(tag);
        if self.last.len() > 3 {
            self.last.remove(0);
        }
        Some(Decision { choice: id.to_string(), say: None })
    }

    fn name(&self) -> &str {
        "regelbasiert"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Activity;
    use crate::brain::{Choice, Intent, TrainInfo};
    use crate::train::TrainState;

    fn obs(role: Role, tags: &[(Tag, &str)]) -> Observation {
        Observation {
            time: 0.0,
            name: "Test".into(),
            role,
            persona: String::new(),
            activity: Activity::Idle,
            pos: (0.0, 0.0),
            places: vec![],
            train: TrainInfo { state: TrainState::Running },
            nearby: vec![],
            recent: vec![],
            choices: tags.iter().map(|(tag, id)| Choice { id: id.to_string(), intent: Intent::Wander, text: String::new(), tag: *tag }).collect(),
        }
    }

    #[test]
    fn farmers_harvest_when_something_is_ripe() {
        let mut brain = ScriptedBrain::new(1);
        let o = obs(Role::Farmer, &[(Tag::Rest, "rest"), (Tag::Harvest, "harvest"), (Tag::Explore, "walk")]);
        assert_eq!(brain.decide(&o).unwrap().choice, "harvest");
    }

    #[test]
    fn farmers_feed_when_an_animal_is_hungry() {
        let mut brain = ScriptedBrain::new(7);
        let o = obs(Role::Farmer, &[(Tag::Rest, "rest"), (Tag::Tend, "hoe"), (Tag::Feed, "feed")]);
        assert_eq!(brain.decide(&o).unwrap().choice, "feed");
    }

    #[test]
    fn the_station_master_meets_the_train() {
        let mut brain = ScriptedBrain::new(2);
        let o = obs(Role::StationMaster, &[(Tag::Patrol, "patrol"), (Tag::Meet, "meet"), (Tag::Rest, "rest")]);
        assert_eq!(brain.decide(&o).unwrap().choice, "meet");
    }

    #[test]
    fn passengers_board_when_the_train_is_there() {
        let mut brain = ScriptedBrain::new(3);
        let o = obs(Role::Passenger, &[(Tag::Rest, "rest"), (Tag::Board, "board"), (Tag::Explore, "walk")]);
        assert_eq!(brain.decide(&o).unwrap().choice, "board");
    }

    #[test]
    fn nobody_repeats_the_same_thing_forever() {
        let mut brain = ScriptedBrain::new(4);
        let o = obs(Role::Villager, &[(Tag::Explore, "walk"), (Tag::Rest, "rest"), (Tag::Socialize, "chat"), (Tag::Home, "home")]);
        let picks: Vec<String> = (0..24).map(|_| brain.decide(&o).unwrap().choice).collect();
        let distinct: std::collections::HashSet<_> = picks.iter().collect();
        assert!(distinct.len() >= 3, "zu eintönig: {picks:?}");
        assert!(!picks.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]), "dreimal hintereinander: {picks:?}");
    }

    #[test]
    fn it_is_deterministic_per_seed_and_silent_without_choices() {
        let o = obs(Role::Villager, &[(Tag::Explore, "walk"), (Tag::Rest, "rest"), (Tag::Home, "home")]);
        let run = |seed| {
            let mut b = ScriptedBrain::new(seed);
            (0..10).map(|_| b.decide(&o).unwrap().choice).collect::<Vec<_>>()
        };
        assert_eq!(run(5), run(5));
        assert!(ScriptedBrain::new(1).decide(&obs(Role::Child, &[])).is_none());
    }
}
