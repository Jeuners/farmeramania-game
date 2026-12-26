//! Helfer: erfüllt den offenen Frachtauftrag nur mit normalen Kommandos (die `apply` ohnehin prüft).

use farm_core::{apply, next_step, Catalog, Command, GameState, Order, Plot};

const LAYOUT: usize = 1;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn with_order(lines: &[(&str, u32)]) -> GameState {
    let mut s = GameState::new(LAYOUT, 100_000_00);
    s.xp_centi = 100_000_00; // hohes Level: alles Nötige ist offen
    s.freight.order = Some(Order {
        lines: lines.iter().map(|(id, n)| ((*id).to_string(), *n)).collect(),
        reward_centi: 5_000,
        xp_centi: 500,
    });
    s
}

fn plot(item: &str, x: u8, y: u8, planted_at: u64) -> Plot {
    Plot { item: item.into(), x, y, planted_at, ..Plot::default() }
}

/// Spielt den Helfer, bis der Auftrag geliefert ist. Jeder Befehl muss gültig sein.
fn run_until_delivered(mut state: GameState, c: &Catalog) -> (GameState, u64, usize) {
    let mut now = 0u64;
    for steps in 0..2_000 {
        let step = next_step(&state, c, now);
        match step.command {
            Some(command) => {
                state = apply(&state, c, now, &command).unwrap_or_else(|e| panic!("{command:?} bei t={now} ({}): {e}", step.note)).0;
            }
            None if state.freight.order.is_none() => return (state, now, steps),
            None => {
                assert!(step.retry_after_secs >= 1, "wartet ohne neue Prüfzeit: {}", step.note);
                now += step.retry_after_secs;
            }
        }
        if state.freight.order.is_none() {
            return (state, now, steps);
        }
    }
    panic!("Helfer kommt nicht zum Ende");
}

#[test]
fn without_an_order_there_is_nothing_to_do() {
    let c = catalog();
    let step = next_step(&GameState::new(LAYOUT, 1_000), &c, 0);
    assert_eq!(step.command, None);
    assert_eq!(step.note, "kein Auftrag");
}

#[test]
fn an_order_with_all_goods_in_stock_is_delivered() {
    let c = catalog();
    let mut s = with_order(&[("wheat", 2), ("cress", 3)]);
    s.inventory.insert("wheat".into(), 2);
    s.inventory.insert("cress".into(), 3);
    assert_eq!(next_step(&s, &c, 0).command, Some(Command::FreightDeliver));
}

#[test]
fn an_empty_garden_starts_by_planting_the_wanted_ware() {
    let c = catalog();
    let step = next_step(&with_order(&[("wheat", 2)]), &c, 0);
    assert!(matches!(&step.command, Some(Command::Plant { item, .. }) if item == "wheat"), "{step:?}");
    assert!(step.note.starts_with("pflanzt"), "{}", step.note);
}

#[test]
fn ripe_objects_of_the_ware_are_harvested_first() {
    let c = catalog();
    let mut s = with_order(&[("wheat", 2)]);
    s.garden.plots.push(plot("wheat", 10, 1, 0));
    assert_eq!(next_step(&s, &c, 600).command, Some(Command::Harvest { x: 10, y: 1 }));
}

#[test]
fn a_growing_plant_that_covers_the_need_means_waiting() {
    let c = catalog();
    let mut s = with_order(&[("wheat", 2)]);
    s.garden.plots.push(plot("wheat", 10, 1, 0));
    let step = next_step(&s, &c, 500);
    assert_eq!(step.command, None);
    assert_eq!(step.retry_after_secs, 100);
    assert!(step.note.starts_with("wartet auf"), "{}", step.note);
}

#[test]
fn long_waits_are_checked_again_after_at_most_five_minutes() {
    let c = catalog();
    let mut s = with_order(&[("apple", 2)]);
    s.garden.plots.push(plot("apple", 10, 1, 0));
    assert_eq!(next_step(&s, &c, 10).retry_after_secs, 300);
}

#[test]
fn an_ordered_amount_larger_than_one_harvest_plants_more() {
    let c = catalog();
    let mut s = with_order(&[("wheat", 5)]);
    s.garden.plots.push(plot("wheat", 10, 1, 0)); // liefert nur 2
    let step = next_step(&s, &c, 10);
    assert!(matches!(step.command, Some(Command::Plant { .. })), "{step:?}");
}

#[test]
fn without_coins_the_helper_says_so() {
    let c = catalog();
    let mut s = with_order(&[("wheat", 2)]);
    s.coins = 0;
    let step = next_step(&s, &c, 0);
    assert_eq!(step.command, None);
    assert_eq!(step.note, "braucht Münzen");
}

#[test]
fn a_full_garden_means_no_room() {
    let c = catalog();
    let mut s = with_order(&[("wheat", 2)]);
    let l = &c.garden_layouts()[LAYOUT];
    s.garden.zones = 1;
    for y in 0..22usize {
        for x in 0..22usize {
            if l.is_buildable(x, y) && l.zone(x, y) <= 1 {
                s.garden.plots.push(plot("fountain", x as u8, y as u8, 0));
            }
        }
    }
    let step = next_step(&s, &c, 0);
    assert_eq!(step.command, None);
    assert_eq!(step.note, "kein Platz");
}

#[test]
fn a_ware_nobody_can_grow_is_reported_not_looped() {
    let c = catalog();
    let step = next_step(&with_order(&[("gibt_es_nicht", 1)]), &c, 0);
    assert_eq!(step.command, None);
    assert!(step.note.contains("gibt_es_nicht"), "{}", step.note);
}

#[test]
fn trees_can_fill_an_order() {
    let c = catalog();
    let step = next_step(&with_order(&[("apple", 3)]), &c, 0);
    assert!(matches!(&step.command, Some(Command::Plant { item, .. }) if item == "apple"), "{step:?}");
    let (done, _, _) = run_until_delivered(with_order(&[("apple", 3)]), &c);
    assert_eq!(done.stats.freight_done, 1);
}

#[test]
fn an_order_with_several_plant_wares_is_finished_without_a_single_failed_command() {
    let c = catalog();
    let (done, now, steps) = run_until_delivered(with_order(&[("wheat", 3), ("cress", 4), ("salad", 2)]), &c);
    assert_eq!(done.stats.freight_done, 1);
    assert!(done.freight.order.is_none());
    assert!(now > 0 && steps < 200, "t={now}, Schritte={steps}");
}

#[test]
fn a_low_level_helper_only_uses_what_the_level_allows() {
    let c = catalog();
    let mut s = with_order(&[("wheat", 2)]);
    s.xp_centi = 0;
    let (done, _, _) = run_until_delivered(s, &c);
    assert_eq!(done.stats.freight_done, 1);
}

// ---------- Ställe ----------

fn with_hungry_chicken(order_amount: u32) -> GameState {
    let mut s = with_order(&[("chicken", order_amount)]);
    s.garden.plots.push(plot("chicken_upgrade_0", 10, 1, 0));
    s
}

#[test]
fn a_hungry_stable_is_fed_when_feed_is_in_stock() {
    let c = catalog();
    let mut s = with_hungry_chicken(1);
    s.feed.insert("chicken".into(), 1);
    assert_eq!(next_step(&s, &c, 0).command, Some(Command::Feed { x: 10, y: 1 }));
}

#[test]
fn without_feed_the_helper_queues_it_in_the_mill() {
    let c = catalog();
    let mut s = with_hungry_chicken(1);
    s.inventory.insert("wheat".into(), 2);
    let recipe = c.feed_recipes().iter().find(|r| r.feed == "chicken").unwrap().id;
    assert_eq!(next_step(&s, &c, 0).command, Some(Command::MillQueue { recipe }));
}

#[test]
fn without_feed_and_ingredients_the_helper_names_the_missing_feed() {
    let c = catalog();
    let step = next_step(&with_hungry_chicken(1), &c, 0);
    assert_eq!(step.command, None);
    assert!(step.note.contains("Futter") && step.note.contains("chicken"), "{}", step.note);
}

#[test]
fn feed_that_is_still_in_the_mill_is_waited_for() {
    let c = catalog();
    let mut s = with_hungry_chicken(1);
    s.inventory.insert("wheat".into(), 2);
    let recipe = c.feed_recipes().iter().find(|r| r.feed == "chicken").unwrap().id;
    let (s, _) = apply(&s, &c, 0, &Command::MillQueue { recipe }).unwrap();
    let step = next_step(&s, &c, 10);
    assert_eq!(step.command, None);
    assert!(step.retry_after_secs >= 1 && step.retry_after_secs <= 300);
}

#[test]
fn a_fed_ripe_stable_is_harvested() {
    let c = catalog();
    let mut s = with_hungry_chicken(1);
    s.garden.plots[0].fed_at = Some(0);
    assert_eq!(next_step(&s, &c, 5_400).command, Some(Command::Harvest { x: 10, y: 1 }));
}

#[test]
fn the_helper_never_builds_new_stables() {
    let c = catalog();
    let mut s = with_order(&[("chicken", 1)]);
    s.feed.insert("chicken".into(), 5);
    let step = next_step(&s, &c, 0);
    assert!(!matches!(step.command, Some(Command::Plant { .. })), "{step:?}");
}

#[test]
fn a_stable_order_runs_through_with_feed_in_stock() {
    let c = catalog();
    let mut s = with_hungry_chicken(2);
    s.feed.insert("chicken".into(), 3);
    let (done, _, _) = run_until_delivered(s, &c);
    assert_eq!(done.stats.freight_done, 1);
}
