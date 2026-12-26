//! Saatstube: Kreuzen, Sortenbuch, Sorten pflanzen und ernten.

use farm_core::{
    apply, clean_name, cross, cross_slots, quote, ActionError, Catalog, Command, Event, GameState, Genome, Parent, Pattern, Rng, Size, BOOK_SIZE,
    FIELD_ID, SEEDLAB_LEVEL,
};

const LAYOUT: usize = 1;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

/// Spielstand auf genau diesem Level, mit viel Geld und je 100 Stück aller Pflanzenwaren.
fn at_level(c: &Catalog, level: u32) -> GameState {
    let mut s = GameState::new(LAYOUT, 1_000_000_00);
    // kleinste XP-Zahl mit diesem Level
    let mut xp = 0u64;
    while c.level_for_xp(xp) < level {
        xp = c.level_span(xp).1.expect("Level erreichbar");
    }
    s.xp_centi = xp * 100;
    for item in c.items().iter().filter(|i| farm_core::is_breedable(i)) {
        s.inventory.insert(item.id.clone(), 100);
    }
    s
}

fn plant(id: &str) -> Parent {
    Parent::Plant(id.into())
}

fn run(s: &GameState, c: &Catalog, now: u64, cmd: Command) -> (GameState, Vec<Event>) {
    apply(s, c, now, &cmd).unwrap_or_else(|e| panic!("{cmd:?}: {e}"))
}

fn cross_cmd(m: Parent, f: Parent) -> Command {
    Command::CrossStart { mother: m, father: f }
}

/// Startet eine Kreuzung und lässt sie fertig werden; liefert Stand und die neue Sorte.
fn bred(s: &GameState, c: &Catalog, now: u64, m: Parent, f: Parent) -> (GameState, Option<u32>) {
    let (s, _) = run(s, c, now, cross_cmd(m, f));
    let (s, events) = s.settle(c, now + 6 * 3600);
    let id = events.iter().find_map(|e| match e {
        Event::CrossFinished { variety, .. } => Some(*variety),
        _ => None,
    });
    (s, id.expect("Kreuzung fertig"))
}

fn first_tile(c: &Catalog) -> (u8, u8) {
    let layout = &c.garden_layouts()[LAYOUT];
    (0..22).flat_map(|y| (0..22).map(move |x| (x, y))).find(|&(x, y)| layout.is_buildable(x, y)).map(|(x, y)| (x as u8, y as u8)).unwrap()
}

#[test]
fn old_saves_without_a_seedlab_still_load_and_roundtrip() {
    let c = catalog();
    let s = at_level(&c, 10);
    let json = serde_json::to_string(&s).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value.as_object_mut().unwrap().remove("seedlab");
    let old: GameState = serde_json::from_value(value).unwrap();
    assert_eq!(old, s);
    // Beete ohne Sorte schreiben kein `variety`-Feld
    let (s, _) = run(&s, &c, 0, Command::Plant { item: "wheat".into(), x: first_tile(&c).0, y: first_tile(&c).1 });
    assert!(!serde_json::to_string(&s.garden.plots).unwrap().contains("variety"));
}

#[test]
fn the_seedlab_opens_at_level_50() {
    let c = catalog();
    let s = at_level(&c, SEEDLAB_LEVEL - 1);
    assert_eq!(
        apply(&s, &c, 0, &cross_cmd(plant("wheat"), plant("carrot"))).unwrap_err(),
        ActionError::LevelTooLow { required: SEEDLAB_LEVEL, current: SEEDLAB_LEVEL - 1 }
    );
    assert!(apply(&at_level(&c, SEEDLAB_LEVEL), &c, 0, &cross_cmd(plant("wheat"), plant("carrot"))).is_ok());
}

#[test]
fn reaching_level_50_announces_the_seedlab_once() {
    let c = catalog();
    let mut s = at_level(&c, SEEDLAB_LEVEL - 1);
    let (_, next) = c.level_span(s.xp_centi / 100);
    s.xp_centi = next.unwrap() * 100 - 1;
    s.inventory.insert("water".into(), 1);
    let (x, y) = first_tile(&c);
    let (s, _) = run(&s, &c, 0, Command::Plant { item: "wheat".into(), x, y });
    let (s, events) = run(&s, &c, 600, Command::Harvest { x, y });
    let unlocks: Vec<_> = events.iter().filter(|e| matches!(e, Event::Unlocked { level: 50, .. })).collect();
    assert!(!unlocks.is_empty(), "{events:?}");
    let (_, again) = run(&s, &c, 600, Command::Plant { item: "wheat".into(), x, y });
    assert!(!again.iter().any(|e| matches!(e, Event::Unlocked { .. })));
}

#[test]
fn the_first_cross_is_a_gift_then_wares_and_coins_are_charged() {
    let c = catalog();
    let s = at_level(&c, 50);
    let (s1, events) = run(&s, &c, 0, cross_cmd(plant("wheat"), plant("carrot")));
    assert!(matches!(events[0], Event::CrossStarted { gift: true, .. }));
    assert_eq!(s1.coins, s.coins, "geschenkt");
    assert_eq!(s1.inventory["wheat"], 99);
    assert_eq!(s1.inventory["carrot"], 99);
    let (s2, _) = s1.settle(&c, 6 * 3600);
    let q = quote(&s2, &c, &plant("melon"), &plant("lavender")).unwrap();
    assert!(!q.gift);
    assert_eq!(q.coins_centi, 200_00 + 10 * (c.item("melon").unwrap().price_centi() + c.item("lavender").unwrap().price_centi()) + 150_00);
    let (s3, _) = run(&s2, &c, 6 * 3600, cross_cmd(plant("melon"), plant("lavender")));
    assert_eq!(s2.coins - s3.coins, q.coins_centi);
    assert_eq!(s2.inventory["melon"] - s3.inventory["melon"], 5);
}

#[test]
fn missing_wares_leave_the_state_untouched() {
    let c = catalog();
    let mut s = at_level(&c, 50);
    s.seedlab.gift_used = true;
    s.inventory.insert("melon".into(), 4);
    let err = apply(&s, &c, 0, &cross_cmd(plant("melon"), plant("wheat"))).unwrap_err();
    assert_eq!(err, ActionError::MissingGoods { item: "melon".into() });
}

#[test]
fn same_ware_on_both_sides_needs_both_amounts() {
    let c = catalog();
    let mut s = at_level(&c, 50);
    s.seedlab.gift_used = true;
    s.inventory.insert("wheat".into(), 9);
    assert_eq!(apply(&s, &c, 0, &cross_cmd(plant("wheat"), plant("wheat"))).unwrap_err(), ActionError::MissingGoods { item: "wheat".into() });
    s.inventory.insert("wheat".into(), 10);
    assert!(apply(&s, &c, 0, &cross_cmd(plant("wheat"), plant("wheat"))).is_ok());
}

#[test]
fn slots_grow_with_the_level() {
    assert_eq!(cross_slots(49), 0);
    assert_eq!(cross_slots(50), 1);
    assert_eq!(cross_slots(65), 2);
    assert_eq!(cross_slots(80), 3);
    let c = catalog();
    let s = at_level(&c, 50);
    let (s, _) = run(&s, &c, 0, cross_cmd(plant("wheat"), plant("carrot")));
    assert_eq!(apply(&s, &c, 0, &cross_cmd(plant("wheat"), plant("carrot"))).unwrap_err(), ActionError::CrossSlotsFull);
}

#[test]
fn trees_and_unknown_items_cannot_be_crossed() {
    let c = catalog();
    let s = at_level(&c, 50);
    assert_eq!(apply(&s, &c, 0, &cross_cmd(plant("apple"), plant("wheat"))).unwrap_err(), ActionError::NotABreedablePlant);
    assert_eq!(apply(&s, &c, 0, &cross_cmd(plant(FIELD_ID), plant("wheat"))).unwrap_err(), ActionError::NotABreedablePlant);
    assert_eq!(apply(&s, &c, 0, &cross_cmd(Parent::Variety(7), plant("wheat"))).unwrap_err(), ActionError::UnknownVariety);
}

#[test]
fn a_cross_finishes_only_after_its_time() {
    let c = catalog();
    let s = at_level(&c, 50);
    let (s, _) = run(&s, &c, 1_000, cross_cmd(plant("wheat"), plant("carrot")));
    let ready = s.seedlab.jobs[0].ready_at();
    assert_eq!(ready, 1_000 + 3_600, "mindestens eine Stunde");
    let (early, _) = s.settle(&c, ready - 1);
    assert!(early.seedlab.varieties.is_empty());
    let (done, events) = s.settle(&c, ready);
    assert_eq!(done.seedlab.varieties.len(), 1);
    assert!(done.seedlab.jobs.is_empty());
    assert!(events.iter().any(|e| matches!(e, Event::CrossFinished { variety: Some(1), duplicate: false, .. })));
    let v = &done.seedlab.varieties[0];
    assert_eq!((v.base.as_str(), v.generation), ("wheat", 1), "die Mutter bestimmt die Pflanze");
    assert!(done.xp_centi > s.xp_centi, "Kreuzung bringt XP");
}

#[test]
fn several_slots_can_finish_in_one_settle() {
    let c = catalog();
    let s = at_level(&c, 80);
    let (s, _) = run(&s, &c, 0, cross_cmd(plant("wheat"), plant("carrot")));
    let (s, _) = run(&s, &c, 0, cross_cmd(plant("tomato"), plant("rose")));
    let (s, _) = run(&s, &c, 0, cross_cmd(plant("melon"), plant("lavender")));
    let (done, events) = s.settle(&c, 7 * 3600);
    assert_eq!(done.seedlab.varieties.len(), 3);
    assert_eq!(events.iter().filter(|e| matches!(e, Event::CrossFinished { .. })).count(), 3);
    assert_eq!(done.stats.crosses, 0, "Statistik zählt erst über `apply`");
}

#[test]
fn crossing_is_deterministic_and_depends_on_the_counter() {
    let (m, f) = (Genome::of_plant("tomato"), Genome::of_plant("lavender"));
    let a = cross(&m, &f, 1, 100, &mut Rng::new(42));
    let b = cross(&m, &f, 1, 100, &mut Rng::new(42));
    assert_eq!(a, b);
    let differ = (0..50u64).any(|seed| cross(&m, &f, 1, 100, &mut Rng::new(seed)) != a);
    assert!(differ, "andere Startwerte ergeben andere Sorten");
}

#[test]
fn locked_traits_never_appear_before_their_level() {
    let (m, f) = (Genome::of_plant("tomato"), Genome::of_plant("lavender"));
    for seed in 0..10_000u64 {
        let g = cross(&m, &f, 1, 50, &mut Rng::new(seed));
        assert_eq!(g.pattern, Pattern::Plain);
        assert_eq!(g.size, Size::Normal);
        assert!(!g.scent && !g.glow && !g.butterflies && !g.gold);
        assert!(g.hue < farm_core::HUES && g.hue2 < farm_core::HUES);
    }
}

#[test]
fn rare_traits_appear_about_as_often_as_planned() {
    let (m, f) = (Genome::of_plant("tomato"), Genome::of_plant("lavender"));
    let n = 10_000u64;
    let glow = (0..n).filter(|&s| cross(&m, &f, 1, 100, &mut Rng::new(s)).glow).count() as f64 / n as f64;
    let gold = (0..n).filter(|&s| cross(&m, &f, 1, 100, &mut Rng::new(s)).gold).count() as f64 / n as f64;
    assert!((0.02..=0.04).contains(&glow), "Nachtglanz {glow}");
    assert!((0.005..=0.015).contains(&gold), "Goldschimmer {gold}");
    // Träger geben es weiter, gefestigte Linien sicherer
    let carrier = Genome { glow: true, ..m };
    let young = (0..n).filter(|&s| cross(&carrier, &f, 1, 100, &mut Rng::new(s)).glow).count();
    let stable = (0..n).filter(|&s| cross(&carrier, &f, 3, 100, &mut Rng::new(s)).glow).count();
    assert!(stable > young + n as usize / 10, "ab Generation 3 sicherer: {young} gegen {stable}");
}

/// Alle Ergebnisse, die eine Kreuzung mit diesen Neuwürfen haben kann (erster Wurf + 8 Wiederholungen).
fn all_rolls(job: &farm_core::CrossJob) -> Vec<Genome> {
    let mut rng = Rng::new(job.seed);
    (0..9).map(|_| cross(&job.mother_genome, &job.father_genome, job.generation, job.level, &mut rng)).collect()
}

fn known(template: &farm_core::Variety, id: u32, genome: Genome) -> farm_core::Variety {
    farm_core::Variety { id, genome, ..template.clone() }
}

#[test]
fn a_known_result_is_rolled_again() {
    let c = catalog();
    let (after, first) = bred(&at_level(&c, 50), &c, 0, plant("wheat"), plant("carrot"));
    let template = after.seedlab.variety(first.unwrap()).unwrap().clone();
    let (started, _) = run(&after, &c, 10, cross_cmd(plant("wheat"), plant("carrot")));
    let rolls = all_rolls(&started.seedlab.jobs[0]);
    // Der erste Wurf ist schon im Buch: es kommt trotzdem eine neue Sorte heraus
    let mut s = started.clone();
    s.seedlab.varieties.push(known(&template, 90, rolls[0]));
    let (done, events) = s.settle(&c, 10 + 6 * 3600);
    assert!(events.iter().any(|e| matches!(e, Event::CrossFinished { duplicate: false, variety: Some(_), .. })));
    assert_ne!(done.seedlab.varieties.last().unwrap().genome, rolls[0]);
}

#[test]
fn only_when_every_roll_is_known_half_the_coins_come_back() {
    let c = catalog();
    let mut s = at_level(&c, 50);
    s.seedlab.gift_used = true;
    let (after, first) = bred(&s, &c, 0, plant("wheat"), plant("carrot"));
    let template = after.seedlab.variety(first.unwrap()).unwrap().clone();
    let (mut started, _) = run(&after, &c, 10, cross_cmd(plant("wheat"), plant("carrot")));
    for (i, g) in all_rolls(&started.seedlab.jobs[0]).into_iter().enumerate() {
        started.seedlab.varieties.push(known(&template, 100 + i as u32, g));
    }
    let cost = started.seedlab.jobs[0].cost_centi;
    let (done, events) = started.settle(&c, 10 + 6 * 3600);
    assert!(events.iter().any(|e| matches!(e, Event::CrossFinished { duplicate: true, variety: None, .. })));
    assert_eq!(done.coins - started.coins, cost / 2);
    assert_eq!(done.seedlab.varieties.len(), started.seedlab.varieties.len());
}

#[test]
fn the_book_has_a_limit() {
    let c = catalog();
    let mut s = at_level(&c, 50);
    let (with_one, id) = bred(&s, &c, 0, plant("wheat"), plant("carrot"));
    let template = with_one.seedlab.variety(id.unwrap()).unwrap().clone();
    s = with_one;
    for i in 0..BOOK_SIZE as u32 {
        s.seedlab.varieties.push(farm_core::Variety { id: 100 + i, ..template.clone() });
    }
    assert_eq!(apply(&s, &c, 0, &cross_cmd(plant("wheat"), plant("carrot"))).unwrap_err(), ActionError::BookFull);
}

#[test]
fn varieties_can_be_crossed_again_and_count_generations() {
    let c = catalog();
    let s = at_level(&c, 50);
    let (s, a) = bred(&s, &c, 0, plant("wheat"), plant("carrot"));
    let (s, b) = bred(&s, &c, 7 * 3600, Parent::Variety(a.unwrap()), plant("tomato"));
    let v = s.seedlab.variety(b.unwrap()).unwrap();
    assert_eq!(v.generation, 2);
    assert_eq!(v.base, "wheat");
    assert_eq!(v.parents.0, Parent::Variety(a.unwrap()));
}

#[test]
fn a_variety_grows_like_its_mother_and_counts_harvests_and_showpieces() {
    let c = catalog();
    let s = at_level(&c, 50);
    let (mut s, id) = bred(&s, &c, 0, plant("wheat"), plant("carrot"));
    let id = id.unwrap();
    let (x, y) = first_tile(&c);
    let mut now = 7 * 3600;
    let mut showpieces = 0;
    for round in 1..=3 {
        let (next, _) = run(&s, &c, now, Command::PlantVariety { variety: id, x, y });
        assert_eq!(next.garden.plots[0].item, "wheat");
        assert_eq!(next.garden.plots[0].variety, Some(id));
        assert_eq!(apply(&next, &c, now + 599, &Command::Harvest { x, y }).unwrap_err(), ActionError::NotReady, "gleiche Wachstumszeit wie Weizen");
        let xp_before = next.xp_centi;
        let (after, events) = run(&next, &c, now + 600, Command::Harvest { x, y });
        assert_eq!(after.inventory["wheat"], next.inventory["wheat"] + 2, "trägt wie Weizen");
        assert_eq!(after.garden.plots[0].variety, None, "der leere Acker vergisst die Sorte");
        let first = events.iter().any(|e| matches!(e, Event::VarietyFirstHarvest { .. }));
        assert_eq!(first, round == 1, "erste Ernte nur einmal");
        if round == 1 {
            assert!(after.xp_centi > xp_before + farm_core::harvest_xp_centi(c.item("wheat").unwrap(), 50));
        }
        showpieces += events.iter().filter(|e| matches!(e, Event::Showpiece { .. })).count();
        s = after;
        now += 700;
    }
    let v = s.seedlab.variety(id).unwrap();
    assert_eq!(v.harvested, 3);
    assert_eq!((v.showpieces, showpieces), (1, 1), "jede dritte Ernte ein Prachtexemplar");
}

#[test]
fn a_discarded_variety_keeps_growing_as_its_mother() {
    let c = catalog();
    let s = at_level(&c, 50);
    let (s, id) = bred(&s, &c, 0, plant("wheat"), plant("carrot"));
    let id = id.unwrap();
    let (x, y) = first_tile(&c);
    let (s, _) = run(&s, &c, 7 * 3600, Command::PlantVariety { variety: id, x, y });
    let (s, _) = run(&s, &c, 7 * 3600, Command::VarietyDiscard { variety: id });
    assert!(s.seedlab.variety(id).is_none());
    let (s, _) = run(&s, &c, 7 * 3600 + 600, Command::Harvest { x, y });
    assert_eq!(s.garden.plots[0].item, FIELD_ID);
    assert_eq!(apply(&s, &c, 0, &Command::PlantVariety { variety: id, x, y }).unwrap_err(), ActionError::UnknownVariety);
}

#[test]
fn names_are_cleaned_and_checked() {
    assert_eq!(clean_name("  Rote   Riesin  ").unwrap().as_deref(), Some("Rote Riesin"));
    assert_eq!(clean_name("Größte Möhre Nr. 3").unwrap().as_deref(), Some("Größte Möhre Nr. 3"));
    assert_eq!(clean_name("O'Hara-Tomate").unwrap().as_deref(), Some("O'Hara-Tomate"));
    assert_eq!(clean_name("   ").unwrap(), None, "leer = automatischer Name");
    for bad in ["<b>Fett</b>", "a{b}", "Zeile\u{7}", "x".repeat(25).as_str()] {
        assert_eq!(clean_name(bad).unwrap_err(), ActionError::InvalidName, "{bad:?}");
    }
    let c = catalog();
    let (s, id) = bred(&at_level(&c, 50), &c, 0, plant("wheat"), plant("carrot"));
    let (s, _) = run(&s, &c, 0, Command::VarietyRename { variety: id.unwrap(), name: "Sonnenkind".into() });
    assert_eq!(s.seedlab.variety(id.unwrap()).unwrap().name.as_deref(), Some("Sonnenkind"));
}

#[test]
fn statistics_count_crosses_and_finds() {
    let c = catalog();
    let s = at_level(&c, 50);
    let (s, _) = run(&s, &c, 0, cross_cmd(plant("wheat"), plant("carrot")));
    // Die Kreuzung wird beim nächsten Kommando fertig gerechnet und gezählt
    let (s, _) = run(&s, &c, 6 * 3600, Command::Sell { item: "wheat".into(), quantity: 1 });
    assert_eq!(s.stats.crosses, 1);
    assert_eq!(s.stats.varieties_found, 1);
}

#[test]
fn from_level_95_the_train_sometimes_wants_a_showpiece_for_double_pay() {
    let c = catalog();
    let mut s = at_level(&c, 95);
    let (with, id) = bred(&s, &c, 0, plant("wheat"), plant("carrot"));
    s = with;
    let id = id.unwrap();
    // Aufträge durchprobieren, bis einer eine Sorten-Zeile hat
    let mut found = None;
    for seq in 0..40 {
        let mut probe = s.clone();
        probe.freight.seq = seq;
        let (next, _) = run(&probe, &c, 7 * 3600, Command::FreightRequest);
        if next.freight.order.as_ref().unwrap().lines.iter().any(|(l, _)| farm_core::variety_line(l) == Some(id)) {
            found = Some(next);
            break;
        }
    }
    let mut s = found.expect("in 40 Aufträgen kommt eine Sorten-Zeile vor");
    for (ware, need) in s.freight.order.clone().unwrap().lines {
        if farm_core::variety_line(&ware).is_none() {
            s.inventory.insert(ware, need);
        }
    }
    assert_eq!(apply(&s, &c, 7 * 3600, &Command::FreightDeliver).unwrap_err(), ActionError::MissingGoods { item: format!("sorte:{id}") });
    let helper = farm_core::next_step(&s, &c, 7 * 3600);
    assert!(helper.command.is_none() && helper.note.contains("Prachtexemplar"), "{}", helper.note);
    s.seedlab.varieties.iter_mut().find(|v| v.id == id).unwrap().showpieces = 2;
    let (after, _) = run(&s, &c, 7 * 3600, Command::FreightDeliver);
    assert_eq!(after.seedlab.variety(id).unwrap().showpieces, 1, "ein Prachtexemplar geliefert");
}

#[test]
fn below_level_95_orders_never_ask_for_varieties() {
    let c = catalog();
    let (s, _) = bred(&at_level(&c, 94), &c, 0, plant("wheat"), plant("carrot"));
    for seq in 0..60 {
        let mut probe = s.clone();
        probe.freight.seq = seq;
        let (next, _) = run(&probe, &c, 7 * 3600, Command::FreightRequest);
        assert!(next.freight.order.unwrap().lines.iter().all(|(l, _)| farm_core::variety_line(l).is_none()));
    }
}
