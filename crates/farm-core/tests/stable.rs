use farm_core::{apply, ActionError, Catalog, Command, Event, GameState};

const LAYOUT: usize = 1;
const CHICKEN_FEED_RECIPE: u32 = 1; // 2x Weizen -> 1x Hühnerfutter, 120 s, Level 2

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn rich() -> GameState {
    let mut s = GameState::new(LAYOUT, 1_000_000_00);
    s.xp_centi = 100_000_00;
    s
}

fn block(c: &Catalog) -> (u8, u8) {
    let l = &c.garden_layouts()[LAYOUT];
    for y in 0..21usize {
        for x in 0..21usize {
            if l.is_buildable(x, y) && l.is_buildable(x + 1, y) && l.is_buildable(x, y + 1) && l.is_buildable(x + 1, y + 1) {
                return (x as u8, y as u8);
            }
        }
    }
    panic!("kein 2x2-Block");
}

fn queue(recipe: u32) -> Command {
    Command::MillQueue { recipe }
}

fn with_wheat(n: u32) -> GameState {
    let mut s = rich();
    s.inventory.insert("wheat".into(), n);
    s
}

// ---------- Daten ----------

#[test]
fn feed_recipes_are_loaded() {
    let c = catalog();
    assert!(c.feed_recipes().len() >= 10);
    let r = c.feed_recipe(CHICKEN_FEED_RECIPE).unwrap();
    assert_eq!((r.feed.as_str(), r.amount, r.seconds, r.min_level), ("chicken", 1, 120, 2));
    assert_eq!(r.ingredients, vec![("wheat".to_string(), 2)]);
    assert_eq!(c.mill_queue_size(), 12);
}

// ---------- Mühle ----------

#[test]
fn queueing_consumes_ingredients() {
    let c = catalog();
    let (s, events) = apply(&with_wheat(5), &c, 100, &queue(CHICKEN_FEED_RECIPE)).unwrap();
    assert_eq!(s.inventory.get("wheat"), Some(&3));
    assert_eq!(s.mill.queue, vec![CHICKEN_FEED_RECIPE]);
    assert!(matches!(events[0], Event::MillQueued { recipe: 1 }));
}

#[test]
fn queueing_validates_recipe_level_ingredients_and_capacity() {
    let c = catalog();
    assert_eq!(apply(&with_wheat(5), &c, 0, &queue(99_999)).unwrap_err(), ActionError::UnknownRecipe);
    assert_eq!(apply(&with_wheat(1), &c, 0, &queue(CHICKEN_FEED_RECIPE)).unwrap_err(), ActionError::NotEnoughIngredients);

    let mut novice = with_wheat(10);
    novice.xp_centi = 0;
    assert!(matches!(
        apply(&novice, &c, 0, &queue(CHICKEN_FEED_RECIPE)).unwrap_err(),
        ActionError::LevelTooLow { required: 2, current: 1 }
    ));

    let mut s = with_wheat(100);
    for _ in 0..c.mill_queue_size() {
        s = apply(&s, &c, 0, &queue(CHICKEN_FEED_RECIPE)).unwrap().0;
    }
    assert_eq!(apply(&s, &c, 0, &queue(CHICKEN_FEED_RECIPE)).unwrap_err(), ActionError::QueueFull);
}

#[test]
fn jobs_finish_one_after_another() {
    let c = catalog();
    let mut s = with_wheat(20);
    s = apply(&s, &c, 1_000, &queue(CHICKEN_FEED_RECIPE)).unwrap().0;
    s = apply(&s, &c, 1_000, &queue(CHICKEN_FEED_RECIPE)).unwrap().0;

    let (early, _) = s.settle(&c, 1_119);
    assert_eq!(early.feed.get("chicken"), None);

    let (one, events) = s.settle(&c, 1_120);
    assert_eq!(one.feed.get("chicken"), Some(&1));
    assert_eq!(one.mill.queue.len(), 1);
    assert!(events.iter().any(|e| matches!(e, Event::MillFinished { amount: 1, .. })));

    let (both, _) = s.settle(&c, 1_240);
    assert_eq!(both.feed.get("chicken"), Some(&2));
    assert!(both.mill.queue.is_empty());
}

#[test]
fn idle_mill_starts_the_clock_when_a_job_is_queued() {
    let c = catalog();
    let s = apply(&with_wheat(20), &c, 5_000, &queue(CHICKEN_FEED_RECIPE)).unwrap().0;
    // lange Pause, dann zweiter Auftrag: er beginnt erst jetzt, nicht rückwirkend
    let (s, _) = s.settle(&c, 90_000);
    assert_eq!(s.feed.get("chicken"), Some(&1));
    let s = apply(&s, &c, 90_000, &queue(CHICKEN_FEED_RECIPE)).unwrap().0;
    let (early, _) = s.settle(&c, 90_060);
    assert_eq!(early.feed.get("chicken"), Some(&1));
    let (done, _) = s.settle(&c, 90_120);
    assert_eq!(done.feed.get("chicken"), Some(&2));
}

#[test]
fn every_command_settles_the_mill_first() {
    let c = catalog();
    let mut s = with_wheat(5);
    s.inventory.insert("wheat".into(), 5);
    let s = apply(&s, &c, 0, &queue(CHICKEN_FEED_RECIPE)).unwrap().0;
    // ein beliebiges gültiges Kommando nach Ablauf der Zeit liefert das fertige Futter mit
    let (s, events) = apply(&s, &c, 500, &Command::Sell { item: "wheat".into(), quantity: 1 }).unwrap();
    assert_eq!(s.feed.get("chicken"), Some(&1));
    assert!(events.iter().any(|e| matches!(e, Event::MillFinished { .. })));
}

// ---------- Ställe ----------

fn with_stable(c: &Catalog) -> (GameState, u8, u8) {
    let (x, y) = block(c);
    let (s, _) = apply(&rich(), c, 0, &Command::Plant { item: "chicken_upgrade_0".into(), x, y }).unwrap();
    (s, x, y)
}

#[test]
fn a_new_stable_is_hungry_and_cannot_be_harvested() {
    let c = catalog();
    let (s, x, y) = with_stable(&c);
    assert_eq!(s.garden.plots[0].fed_at, None);
    assert_eq!(apply(&s, &c, 1_000_000, &Command::Harvest { x, y }).unwrap_err(), ActionError::NeedsFeeding);
}

#[test]
fn feeding_needs_feed_and_starts_production() {
    let c = catalog();
    let (s, x, y) = with_stable(&c);
    assert_eq!(apply(&s, &c, 0, &Command::Feed { x, y }).unwrap_err(), ActionError::NoFeed);

    let mut fed = s.clone();
    fed.feed.insert("chicken".into(), 2);
    let (fed, events) = apply(&fed, &c, 1_000, &Command::Feed { x, y }).unwrap();
    assert_eq!(fed.feed.get("chicken"), Some(&1));
    assert_eq!(fed.garden.plots[0].fed_at, Some(1_000));
    assert!(matches!(events[0], Event::Fed { .. }));
    assert_eq!(apply(&fed, &c, 1_001, &Command::Feed { x, y }).unwrap_err(), ActionError::AlreadyFed);
}

#[test]
fn fed_stable_produces_after_its_time_and_gets_hungry_again() {
    let c = catalog();
    let (mut s, x, y) = with_stable(&c);
    s.feed.insert("chicken".into(), 1);
    let (s, _) = apply(&s, &c, 1_000, &Command::Feed { x, y }).unwrap();
    assert_eq!(apply(&s, &c, 1_000 + 5_399, &Command::Harvest { x, y }).unwrap_err(), ActionError::NotReady);

    let (s, events) = apply(&s, &c, 1_000 + 5_400, &Command::Harvest { x, y }).unwrap();
    assert_eq!(s.inventory.get("chicken"), Some(&1), "Hühner-Produkt");
    assert!(events.iter().any(|e| matches!(e, Event::Harvested { xp_centi: 45_000, .. })));
    assert_eq!(s.garden.plots.len(), 1, "Stall bleibt stehen");
    assert_eq!(s.garden.plots[0].fed_at, None, "wieder hungrig");
}

#[test]
fn only_stables_can_be_fed() {
    let c = catalog();
    let l = &c.garden_layouts()[LAYOUT];
    let (x, y) = (0..22usize).flat_map(|y| (0..22usize).map(move |x| (x, y))).find(|&(x, y)| l.is_buildable(x, y)).unwrap();
    let (mut s, _) = apply(&rich(), &c, 0, &Command::Plant { item: "wheat".into(), x: x as u8, y: y as u8 }).unwrap();
    s.feed.insert("chicken".into(), 1);
    assert_eq!(apply(&s, &c, 0, &Command::Feed { x: x as u8, y: y as u8 }).unwrap_err(), ActionError::NotAStable);
    assert_eq!(apply(&s, &c, 0, &Command::Feed { x: 0, y: 0 }).unwrap_err(), ActionError::NothingThere);
}

// ---------- Speicherstände ----------

#[test]
fn saves_from_before_the_mill_still_load() {
    let old = r#"{"coins":1000,"xp_centi":0,"inventory":{},"garden":{"layout":5,"plots":[{"item":"wheat","x":3,"y":4,"planted_at":7}]}}"#;
    let s: GameState = serde_json::from_str(old).unwrap();
    assert!(s.feed.is_empty() && s.mill.queue.is_empty());
    assert_eq!(s.garden.plots[0].fed_at, None);
}
