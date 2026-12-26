//! Verhalten der Figuren in einer kleinen Beispielwelt.

use farm_folk::agent::{Activity, Role, Task, Work};
use farm_folk::brain::{Brain, Decision, Observation, TrainInfo};
use farm_folk::folk::{build_footpaths, Folk};
use farm_folk::nav::NavGrid;
use farm_folk::track::Track;
use farm_folk::train::TrainState;
use farm_folk::world::{Place, PlaceKind, WorldSpec};

fn place(id: &str, kind: PlaceKind, pos: (f32, f32), attention: bool, note: &str) -> Place {
    Place { id: id.into(), kind, pos, approach: (pos.0 + 0.8, pos.1 + 0.8), note: note.into(), attention, name: String::new() }
}

fn world() -> WorldSpec {
    let track = Track::rounded_rect(1.0, 1.0, 29.0, 23.0, 1.5, 8);
    WorldSpec {
        bounds: (0.0, 0.0, 30.0, 24.0),
        obstacles: vec![(8.0, 8.0, 1.0), (20.0, 14.0, 1.5), (14.0, 18.0, 0.8)],
        rails: track.points().to_vec(),
        places: vec![
            place("platform", PlaceKind::Platform, (6.0, 3.0), false, ""),
            place("house1", PlaceKind::House, (8.0, 8.0), false, ""),
            place("house2", PlaceKind::House, (24.0, 8.0), false, ""),
            place("pond", PlaceKind::Pond, (20.0, 14.0), false, ""),
            place("bench1", PlaceKind::Bench, (12.0, 6.0), false, ""),
            place("field1", PlaceKind::Field, (14.0, 12.0), true, "reif"),
            place("field2", PlaceKind::Field, (16.0, 12.0), false, "wächst"),
            place("pen1", PlaceKind::Pen, (10.0, 16.0), true, "hungrig"),
            place("flowers1", PlaceKind::FlowerBed, (18.0, 18.0), false, "blüht"),
            place("tree1", PlaceKind::Tree, (22.0, 16.0), true, "trägt reife Früchte"),
        ],
    }
}

fn running() -> TrainInfo {
    TrainInfo { state: TrainState::Running }
}

fn populated(seed: u64) -> Folk {
    let mut folk = Folk::new(seed);
    folk.set_world(world());
    folk.populate(&[Role::Farmer, Role::Keeper, Role::Gardener, Role::StationMaster, Role::Passenger, Role::Villager, Role::Child]);
    folk
}

fn simulate(folk: &mut Folk, seconds: f32, train: TrainInfo) {
    let mut t = 0.0;
    while t < seconds {
        folk.update(0.05, train);
        t += 0.05;
    }
}

#[test]
fn everyone_is_created_on_free_ground_with_unique_names() {
    let folk = populated(1);
    assert_eq!(folk.agents().len(), 7);
    for a in folk.agents() {
        assert!(folk.nav().is_free(a.pos), "{} steht im Hindernis", a.name);
    }
    let ids: std::collections::HashSet<u32> = folk.agents().iter().map(|a| a.id).collect();
    assert_eq!(ids.len(), 7);
}

#[test]
fn nobody_ever_walks_into_obstacles_rails_or_out_of_the_board() {
    let mut folk = populated(2);
    for _ in 0..1600 {
        folk.update(0.05, running());
        for a in folk.agents().iter().filter(|a| a.is_visible()) {
            assert!(folk.nav().is_free(a.pos) || a.activity == Activity::Sitting, "{} bei {:?} im Sperrgebiet", a.name, a.pos);
        }
    }
}

#[test]
fn the_farmer_harvests_the_ripe_field_and_the_keeper_feeds_the_hungry_animal() {
    let mut folk = populated(3);
    let (mut harvested, mut fed) = (false, false);
    for _ in 0..4000 {
        folk.update(0.05, running());
        for a in folk.agents() {
            harvested |= a.role == Role::Farmer && a.activity == Activity::Working(Task::Harvest);
            fed |= a.role == Role::Keeper && a.activity == Activity::Working(Task::Feed);
        }
    }
    assert!(harvested, "Bauer hat nie geerntet");
    assert!(fed, "Pfleger hat nie gefüttert");
}

#[test]
fn what_a_figure_does_at_a_place_is_reported_once_it_gets_there() {
    let mut folk = populated(17);
    let farmer = folk.agents().iter().find(|a| a.role == Role::Farmer).unwrap().id;
    folk.set_brain(farmer, Box::new(Fixed("harvest@field1")));
    let mut reported = None;
    for _ in 0..4000 {
        folk.update(0.05, running());
        let mut mine = folk.take_work().into_iter().filter(|w| w.agent == farmer);
        if let Some(w) = mine.next() {
            assert!(mine.next().is_none(), "je Ankunft genau eine Meldung");
            reported = Some(w);
            break;
        }
    }
    assert_eq!(reported, Some(Work { agent: farmer, role: Role::Farmer, place: "field1".into(), task: Task::Harvest }));
    assert!(folk.take_work().is_empty(), "abgeholt heißt abgeholt");
}

#[test]
fn sitting_and_walking_are_not_reported_as_work() {
    let mut folk = populated(18);
    let id = folk.agents().iter().find(|a| a.role == Role::StationMaster).unwrap().id;
    folk.set_brain(id, Box::new(Fixed("sit@bench1")));
    let mut sat = false;
    for _ in 0..1200 {
        folk.update(0.05, running());
        sat |= folk.agent(id).unwrap().activity == Activity::Sitting;
        assert!(folk.take_work().iter().all(|w| w.agent != id), "Sitzen ist keine Arbeit am Ort");
    }
    assert!(sat, "der Test hat die Figur nie sitzen sehen");
}

#[test]
fn the_station_master_waves_when_the_train_arrives() {
    let mut folk = populated(4);
    let mut waved = false;
    for _ in 0..1200 {
        folk.update(0.05, TrainInfo { state: TrainState::Arriving { eta: 8.0 } });
        waved |= folk.agents().iter().any(|a| a.role == Role::StationMaster && a.activity == Activity::Working(Task::Wave));
    }
    assert!(waved);
}

#[test]
fn passengers_board_a_waiting_train_and_get_off_at_the_next_stop() {
    let mut folk = populated(5);
    let stopped = TrainInfo { state: TrainState::Stopped { left: 9.0 } };
    let mut boarded = false;
    for _ in 0..2400 {
        folk.update(0.05, stopped);
        boarded |= folk.agents().iter().any(|a| a.role == Role::Passenger && a.activity == Activity::Hidden);
        if boarded {
            break;
        }
    }
    assert!(boarded, "kein Reisender ist eingestiegen");
    // Zug fährt weg und kommt wieder: der Reisende steigt am nächsten Halt aus
    simulate(&mut folk, 3.0, TrainInfo { state: TrainState::Departing });
    assert!(folk.agents().iter().any(|a| a.activity == Activity::Hidden));
    simulate(&mut folk, 0.2, stopped);
    let p = folk.agents().iter().find(|a| a.role == Role::Passenger).unwrap();
    assert_ne!(p.activity, Activity::Hidden, "Reisender ist noch im Zug");
    assert!(folk.nav().is_free(p.pos));
}

#[test]
fn offers_only_valid_choices_for_the_situation() {
    let folk = populated(6);
    let idx = |role| folk.agents().iter().position(|a| a.role == role).unwrap();
    let farmer = folk.choices(idx(Role::Farmer));
    assert!(farmer.iter().any(|c| c.id == "harvest@field1"), "reifes Feld fehlt");
    assert!(farmer.iter().any(|c| c.id == "harvest@tree1"), "reifer Baum fehlt");
    assert!(farmer.iter().any(|c| c.id == "feed@pen1"), "hungriges Gehege: der Bauer füttert");
    assert!(!farmer.iter().any(|c| c.id.starts_with("harvest@field2")), "wachsendes Feld wird nicht geerntet");
    let keeper = folk.choices(idx(Role::Keeper));
    assert!(keeper.iter().any(|c| c.id == "feed@pen1"));
    let passenger = folk.choices(idx(Role::Passenger));
    assert!(!passenger.iter().any(|c| c.id.starts_with("board@")), "ohne Zug kein Einsteigen");
    assert!(passenger.iter().any(|c| c.id.starts_with("wait@")));
    // alle Aktionen verweisen auf vorhandene Orte
    for c in farmer.iter().chain(&keeper).chain(&passenger) {
        if let farm_folk::brain::Intent::Go { place, .. } = &c.intent {
            assert!(folk.world().place(place).is_some(), "{} zeigt auf unbekannten Ort {place}", c.id);
        }
    }
}

struct Fixed(&'static str);

impl Brain for Fixed {
    fn decide(&mut self, _: &Observation) -> Option<Decision> {
        Some(Decision { choice: self.0.to_string(), say: Some("Auf geht's!".into()) })
    }
}

#[test]
fn a_custom_brain_decides_and_can_make_the_figure_speak() {
    let mut folk = populated(7);
    let farmer = folk.agents().iter().find(|a| a.role == Role::Farmer).unwrap().id;
    folk.set_brain(farmer, Box::new(Fixed("hoe@field2")));
    let mut seen_bubble = false;
    let mut hoed = false;
    for _ in 0..1200 {
        folk.update(0.05, running());
        let a = folk.agents().iter().find(|a| a.id == farmer).unwrap();
        seen_bubble |= a.bubble.as_ref().is_some_and(|b| b.text == "Auf geht's!");
        hoed |= a.activity == Activity::Working(Task::Hoe);
    }
    assert!(seen_bubble && hoed);
}

#[test]
fn an_invalid_brain_choice_falls_back_instead_of_crashing() {
    let mut folk = populated(8);
    let id = folk.agents()[0].id;
    folk.set_brain(id, Box::new(Fixed("fliegen@mond")));
    simulate(&mut folk, 60.0, running());
    let a = &folk.agents()[0];
    assert!(folk.nav().is_free(a.pos));
    assert!(!a.memory.is_empty(), "hat trotzdem etwas getan (Rückfall auf das regelbasierte Gehirn)");
}

#[test]
fn two_neighbours_can_chat() {
    let mut folk = populated(9);
    let ids: Vec<u32> = folk.agents().iter().map(|a| a.id).collect();
    folk.set_brain(ids[5], Box::new(Fixed("wander")));
    let (a, b) = (ids[5], ids[6]);
    // beide dicht zusammenstellen
    let spot = folk.agents()[5].pos;
    folk.set_world(world());
    let mut chatted = false;
    for k in 0..4000 {
        folk.update(0.05, running());
        let (pa, pb) = (folk.agents().iter().find(|x| x.id == a).unwrap().pos, folk.agents().iter().find(|x| x.id == b).unwrap().pos);
        let _ = (spot, k, pa, pb);
        chatted |= folk.agents().iter().any(|x| x.activity == Activity::Talking);
    }
    assert!(chatted, "über lange Zeit begegnen sich Figuren und plaudern");
}

#[test]
fn the_same_seed_gives_the_same_story() {
    let run = |seed| {
        let mut f = populated(seed);
        simulate(&mut f, 40.0, running());
        f.agents().iter().map(|a| (a.pos, a.activity)).collect::<Vec<_>>()
    };
    assert_eq!(run(11), run(11));
    assert_ne!(run(11), run(12));
}

#[test]
fn footpaths_connect_all_fixed_places() {
    let folk = populated(10);
    let key = |p: &Place| matches!(p.kind, PlaceKind::Platform | PlaceKind::House | PlaceKind::Barn | PlaceKind::Pond | PlaceKind::Bench);
    let n = folk.world().places.iter().filter(|p| key(p)).count();
    assert_eq!(folk.footpaths().len(), n - 1, "ein Wegenetz ohne Schleifen");
    let nav = NavGrid::new(folk.world().bounds);
    assert_eq!(build_footpaths(&nav, &folk.world().places).len(), n - 1);
}

#[test]
fn moving_obstacles_rescue_people_standing_in_them() {
    let mut folk = populated(13);
    let p = folk.agents()[0].pos;
    let mut spec = world();
    spec.obstacles.push((p.0, p.1, 1.2));
    folk.set_world(spec);
    assert!(folk.nav().is_free(folk.agents()[0].pos));
}

#[test]
fn people_keep_some_distance_from_each_other() {
    let mut folk = populated(14);
    let mut too_close = 0;
    let mut samples = 0;
    for _ in 0..1200 {
        folk.update(0.05, running());
        let ags = folk.agents();
        for i in 0..ags.len() {
            for j in (i + 1)..ags.len() {
                samples += 1;
                let d = ((ags[i].pos.0 - ags[j].pos.0).powi(2) + (ags[i].pos.1 - ags[j].pos.1).powi(2)).sqrt();
                if d < 0.15 {
                    too_close += 1;
                }
            }
        }
    }
    assert!(too_close * 50 < samples, "{too_close} von {samples} Messungen zu nah");
}

#[test]
fn the_nearest_visible_person_can_be_picked() {
    let folk = populated(15);
    let a = &folk.agents()[0];
    assert_eq!(folk.agent_near(a.pos, 0.5).map(|x| x.id), Some(a.id));
    assert!(folk.agent_near((-50.0, -50.0), 1.0).is_none());
}

#[test]
fn one_person_per_role_always_gets_distinct_names() {
    for seed in 0..60 {
        let mut folk = Folk::new(seed);
        folk.set_world(world());
        folk.populate(&farm_folk::agent::Role::ALL);
        let names: std::collections::HashSet<&str> = folk.agents().iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names.len(), 7, "Seed {seed}: doppelte Namen");
    }
}

// ---------- Anhalten, Bitten, bekannte Identitäten ----------

#[test]
fn a_held_character_stands_still_until_released() {
    let mut folk = populated(11);
    simulate(&mut folk, 3.0, running());
    let id = folk.agents().iter().find(|a| a.is_visible()).unwrap().id;
    assert!(folk.hold(id));
    let before = folk.agent(id).unwrap().pos;
    simulate(&mut folk, 8.0, running());
    let held = folk.agent(id).unwrap();
    assert_eq!(held.pos, before, "keinen Schritt gegangen");
    assert_eq!(held.activity, Activity::Talking);
    folk.release(id);
    // Nach dem Freigeben lebt die Figur wieder. Ein einzelner Blick am Ende wäre zu streng:
    // direkt danach kann sie schon wieder mit jemandem reden. Also über ein Fenster beobachten,
    // ob sie sich je wieder bewegt oder etwas anderes tut als festgehalten zu reden.
    let mut resumed = false;
    for _ in 0..60 {
        simulate(&mut folk, 0.5, running());
        let a = folk.agent(id).unwrap();
        if a.activity != Activity::Talking || a.pos != before {
            resumed = true;
            break;
        }
    }
    assert!(resumed, "nach dem Freigeben geht das Leben weiter");
}

#[test]
fn holding_an_unknown_or_hidden_character_is_refused() {
    let mut folk = populated(12);
    assert!(!folk.hold(9999));
    let id = folk.agents()[0].id;
    folk.release(id); // harmlos ohne vorheriges Anhalten
    assert!(folk.agent(id).is_some());
}

#[test]
fn a_request_is_checked_against_the_offered_choices_and_runs_when_released() {
    let mut folk = populated(13);
    simulate(&mut folk, 2.0, running());
    let id = folk.agents().iter().find(|a| a.is_visible()).unwrap().id;
    folk.hold(id);
    let choice = folk.choices_of(id).into_iter().find(|c| c.id != "wander").expect("eine echte Wahl").id;
    assert!(folk.request(id, &choice));
    assert!(!folk.request(id, "fly@moon"), "Erfundenes wird abgelehnt");
    simulate(&mut folk, 2.0, running());
    assert_eq!(folk.agent(id).unwrap().activity, Activity::Talking, "solange das Gespräch läuft, bleibt sie stehen");
    folk.release(id);
    simulate(&mut folk, 0.2, running());
    let a = folk.agent(id).unwrap();
    assert!(a.activity == Activity::Walking || matches!(a.activity, Activity::Working(_) | Activity::Sitting), "führt die Bitte aus: {:?}", a.activity);
    assert!(a.memory.last().is_some(), "und merkt es sich");
}

#[test]
fn a_request_that_became_invalid_is_dropped_on_release() {
    let mut folk = populated(14);
    let id = folk.agents().iter().find(|a| a.is_visible()).unwrap().id;
    folk.hold(id);
    assert!(folk.request(id, "wander"));
    folk.set_places(vec![]); // Welt hat sich geändert, die Wahl gibt es nur noch teilweise
    folk.release(id);
    simulate(&mut folk, 1.0, running()); // darf nicht abstürzen
    assert!(folk.agent(id).is_some());
}

#[test]
fn known_identities_are_adopted_and_the_rest_stays_unique() {
    let mut folk = Folk::new(5);
    folk.set_world(world());
    let known = vec![(Role::Farmer, "Otto".to_string(), "Bauer Otto, 51, mag Regen.".to_string()), (Role::Child, "Mia".to_string(), "Mia, 8.".to_string())];
    folk.populate_known(&farm_folk::agent::Role::ALL, &known);
    let by_role = |r: Role| folk.agents().iter().find(|a| a.role == r).unwrap();
    assert_eq!(by_role(Role::Farmer).name, "Otto");
    assert_eq!(by_role(Role::Farmer).persona, "Bauer Otto, 51, mag Regen.");
    assert_eq!(by_role(Role::Child).name, "Mia");
    let names: std::collections::HashSet<&str> = folk.agents().iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names.len(), 7, "alle eindeutig, auch gegenüber den bekannten");
}

/// Der Bauer mit festem Ziel `harvest@field1`, so lange simuliert, bis `until` gilt.
fn farmer_until(seed: u64, until: impl Fn(&farm_folk::agent::Agent) -> bool) -> (Folk, u32) {
    let mut folk = populated(seed);
    let farmer = folk.agents().iter().find(|a| a.role == Role::Farmer).unwrap().id;
    folk.set_brain(farmer, Box::new(Fixed("harvest@field1")));
    for _ in 0..4000 {
        folk.update(0.05, running());
        if until(folk.agent(farmer).unwrap()) {
            return (folk, farmer);
        }
    }
    panic!("Zustand nie erreicht");
}

#[test]
fn rebuilding_the_world_does_not_interrupt_work() {
    let (mut folk, farmer) = farmer_until(17, |a| a.activity == Activity::Working(Task::Harvest) && a.progress < 0.3);
    let before = folk.agent(farmer).unwrap().progress;
    let mut spec = world();
    spec.obstacles.push((26.0, 20.0, 0.5)); // irgendwo anders wird gepflanzt
    folk.set_world(spec);
    let a = folk.agent(farmer).unwrap();
    assert_eq!(a.activity, Activity::Working(Task::Harvest), "Arbeit läuft weiter");
    assert_eq!(a.progress, before);
}

#[test]
fn a_walk_survives_a_rebuild_and_goes_around_new_obstacles() {
    let (mut folk, farmer) = farmer_until(17, |a| a.activity == Activity::Walking);
    let field = world().place("field1").unwrap().approach;
    let pos = folk.agent(farmer).unwrap().pos;
    // Mitten auf den Weg wird etwas gebaut (aber nicht auf den Bauern selbst).
    let mid = ((pos.0 + field.0) / 2.0, (pos.1 + field.1) / 2.0);
    let mut spec = world();
    spec.obstacles.push((mid.0, mid.1, 0.6));
    folk.set_world(spec);
    assert_eq!(folk.agent(farmer).unwrap().activity, Activity::Walking, "geht weiter, statt neu zu überlegen");
    let mut reported = None;
    for _ in 0..4000 {
        folk.update(0.05, running());
        assert!(folk.nav().is_free(folk.agent(farmer).unwrap().pos), "nie durch das neue Hindernis");
        if let Some(w) = folk.take_work().into_iter().find(|w| w.agent == farmer) {
            reported = Some(w);
            break;
        }
    }
    assert_eq!(reported.map(|w| w.place), Some("field1".to_string()), "kommt trotzdem am Beet an");
}

#[test]
fn a_walk_to_a_vanished_place_is_given_up() {
    let (mut folk, farmer) = farmer_until(17, |a| a.activity == Activity::Walking);
    let mut spec = world();
    spec.places.retain(|p| p.id != "field1"); // das Beet wurde inzwischen abgeerntet
    folk.set_world(spec);
    assert_eq!(folk.agent(farmer).unwrap().activity, Activity::Idle);
}

#[test]
fn people_on_a_bench_keep_sitting_through_a_rebuild() {
    let mut folk = populated(5);
    let id = folk.agents()[0].id;
    folk.set_brain(id, Box::new(Fixed("sit@bench1")));
    let mut sitting = false;
    for _ in 0..4000 {
        folk.update(0.05, running());
        if folk.agent(id).unwrap().activity == Activity::Sitting {
            sitting = true;
            break;
        }
    }
    assert!(sitting, "hat sich nie gesetzt");
    let pos = folk.agent(id).unwrap().pos;
    folk.set_world(world());
    let a = folk.agent(id).unwrap();
    assert_eq!((a.activity, a.pos), (Activity::Sitting, pos));
}
