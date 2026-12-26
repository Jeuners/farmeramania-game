//! Mühlen-Stapel: Abbrechen wartender Aufträge und reine Anzeigehilfen (Restzeit, Fertigzeiten, Maximum).

use farm_core::{apply, batch_ingredients, max_batches, ActionError, Catalog, Command, Event, GameState};

const CHICKEN: u32 = 1; // 2x Weizen -> 1x Hühnerfutter, 120 s, Level 2
const RABBIT: u32 = 2; // 2x Karotte + 1x Salat, 150 s, Level 4
const STARTER_STACK: usize = 12;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn stocked(pairs: &[(&str, u32)]) -> GameState {
    let mut s = GameState::new(1, 1_000_000_00);
    s.xp_centi = 100_000_00;
    for (ware, n) in pairs {
        s.inventory.insert((*ware).to_string(), *n);
    }
    s
}

fn queue_all(s: &GameState, c: &Catalog, now: u64, recipes: &[u32]) -> GameState {
    recipes.iter().fold(s.clone(), |s, r| apply(&s, c, now, &Command::MillQueue { recipe: *r }).unwrap().0)
}

// ---------- Stapelgröße ----------

#[test]
fn the_starter_mill_stacks_twelve_jobs() {
    let c = catalog();
    assert_eq!(c.mill_queue_size(), STARTER_STACK);
    let s = queue_all(&stocked(&[("wheat", 100)]), &c, 0, &[CHICKEN; STARTER_STACK]);
    assert_eq!(s.mill.queue.len(), STARTER_STACK);
    assert_eq!(apply(&s, &c, 0, &Command::MillQueue { recipe: CHICKEN }).unwrap_err(), ActionError::QueueFull);
}

// ---------- Abbrechen ----------

#[test]
fn cancelling_a_waiting_job_refunds_all_ingredients() {
    let c = catalog();
    let s = queue_all(&stocked(&[("wheat", 4), ("carrot", 2), ("salad", 1)]), &c, 100, &[CHICKEN, RABBIT, CHICKEN]);
    assert_eq!((s.inventory.get("carrot"), s.inventory.get("salad")), (None, None), "verbraucht");

    let (next, events) = apply(&s, &c, 110, &Command::MillCancel { index: 1 }).unwrap();
    assert_eq!(next.mill.queue, vec![CHICKEN, CHICKEN]);
    assert_eq!((next.inventory.get("carrot"), next.inventory.get("salad")), (Some(&2), Some(&1)));
    assert_eq!(events, vec![Event::MillCancelled { recipe: RABBIT }]);
    assert_eq!(next.mill.started_at, 100, "der laufende Auftrag läuft unverändert weiter");
}

#[test]
fn the_running_job_cannot_be_cancelled() {
    let c = catalog();
    let s = queue_all(&stocked(&[("wheat", 4)]), &c, 0, &[CHICKEN]);
    assert_eq!(apply(&s, &c, 10, &Command::MillCancel { index: 0 }).unwrap_err(), ActionError::MillJobRunning);
}

#[test]
fn cancelling_a_missing_slot_is_an_error() {
    let c = catalog();
    let empty = stocked(&[]);
    assert_eq!(apply(&empty, &c, 0, &Command::MillCancel { index: 0 }).unwrap_err(), ActionError::NoMillJob);
    let s = queue_all(&stocked(&[("wheat", 4)]), &c, 0, &[CHICKEN, CHICKEN]);
    assert_eq!(apply(&s, &c, 0, &Command::MillCancel { index: 2 }).unwrap_err(), ActionError::NoMillJob);
}

#[test]
fn the_index_refers_to_the_settled_queue() {
    let c = catalog();
    let s = queue_all(&stocked(&[("wheat", 6)]), &c, 0, &[CHICKEN, CHICKEN, CHICKEN]);
    // nach 120 s ist der erste fertig: Index 1 ist jetzt der letzte, Index 2 gibt es nicht mehr
    assert_eq!(apply(&s, &c, 130, &Command::MillCancel { index: 2 }).unwrap_err(), ActionError::NoMillJob);
    let (next, events) = apply(&s, &c, 130, &Command::MillCancel { index: 1 }).unwrap();
    assert_eq!(next.mill.queue, vec![CHICKEN]);
    assert_eq!(next.feed.get("chicken"), Some(&1));
    assert_eq!(next.inventory.get("wheat"), Some(&2));
    assert!(events.iter().any(|e| matches!(e, Event::MillFinished { .. })));
}

#[test]
fn errors_have_german_messages() {
    assert_eq!(ActionError::MillJobRunning.to_string(), "der laufende Auftrag lässt sich nicht abbrechen");
    assert_eq!(ActionError::NoMillJob.to_string(), "diesen Auftrag gibt es nicht");
}

#[test]
fn old_commands_and_new_variants_survive_json() {
    let old: Command = serde_json::from_str(r#"{"MillQueue":{"recipe":1}}"#).unwrap();
    assert_eq!(old, Command::MillQueue { recipe: 1 });
    let cancel = Command::MillCancel { index: 3 };
    assert_eq!(serde_json::from_str::<Command>(&serde_json::to_string(&cancel).unwrap()).unwrap(), cancel);
    let event = Event::MillCancelled { recipe: 2 };
    assert_eq!(serde_json::from_str::<Event>(&serde_json::to_string(&event).unwrap()).unwrap(), event);
}

// ---------- Anzeigehilfen ----------

#[test]
fn the_running_job_reports_time_left_and_progress() {
    let c = catalog();
    let s = queue_all(&stocked(&[("wheat", 4)]), &c, 1_000, &[CHICKEN, CHICKEN]);
    let p = s.mill.running(&c, 1_030).unwrap();
    assert_eq!((p.recipe, p.left, p.total), (CHICKEN, 90, 120));
    assert!((p.fraction() - 0.25).abs() < 1e-6);
    assert_eq!(s.mill.running(&c, 5_000).unwrap().left, 0, "überfällig: nie negativ");
    assert!(stocked(&[]).mill.running(&c, 0).is_none());
}

#[test]
fn every_slot_has_an_expected_finish_time() {
    let c = catalog();
    let s = queue_all(&stocked(&[("wheat", 4), ("carrot", 2), ("salad", 1)]), &c, 1_000, &[CHICKEN, RABBIT, CHICKEN]);
    assert_eq!(s.mill.finish_times(&c), vec![1_120, 1_270, 1_390]);
    assert_eq!(s.mill.stack_left(&c, 1_100), 290);
    assert_eq!(s.mill.stack_left(&c, 9_999), 0);
    assert_eq!(stocked(&[]).mill.stack_left(&c, 0), 0);
}

#[test]
fn max_batches_is_limited_by_ingredients_and_free_slots() {
    let c = catalog();
    let chicken = c.feed_recipe(CHICKEN).unwrap();
    let rabbit = c.feed_recipe(RABBIT).unwrap();
    assert_eq!(max_batches(&stocked(&[("wheat", 7)]), &c, chicken), 3);
    assert_eq!(max_batches(&stocked(&[("carrot", 9), ("salad", 2)]), &c, rabbit), 2, "knappste Zutat zählt");
    assert_eq!(max_batches(&stocked(&[]), &c, chicken), 0);
    assert_eq!(max_batches(&stocked(&[("wheat", 1_000)]), &c, chicken), STARTER_STACK as u32, "nie mehr als freie Plätze");
    let busy = queue_all(&stocked(&[("wheat", 1_000)]), &c, 0, &[CHICKEN; 10]);
    assert_eq!(max_batches(&busy, &c, chicken), 2);
}

#[test]
fn batch_ingredients_multiply_the_recipe() {
    let c = catalog();
    let rabbit = c.feed_recipe(RABBIT).unwrap();
    assert_eq!(batch_ingredients(rabbit, 3), vec![("carrot".to_string(), 6), ("salad".to_string(), 3)]);
    assert!(batch_ingredients(rabbit, 0).iter().all(|(_, n)| *n == 0));
}
