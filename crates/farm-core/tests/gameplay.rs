//! Komplette Spielschleifen: Blume, Baum und Tier müssen von Kauf bis Verkauf funktionieren.

use farm_core::{apply, can_place, ActionError, Catalog, Command, GameState};

const LAYOUT: usize = 1;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn state(level_xp: u64, coins: u64) -> GameState {
    let mut s = GameState::new(LAYOUT, coins * 100);
    s.xp_centi = level_xp * 100;
    s
}

fn first_tile(c: &Catalog, w: usize, h: usize) -> (u8, u8) {
    let l = &c.garden_layouts()[LAYOUT];
    for y in 0..22 - h {
        for x in 0..22 - w {
            if (0..h).all(|dy| (0..w).all(|dx| l.is_buildable(x + dx, y + dy))) {
                return (x as u8, y as u8);
            }
        }
    }
    panic!("keine freie Fläche {w}x{h}");
}

fn run(s: &GameState, c: &Catalog, now: u64, cmd: Command) -> GameState {
    apply(s, c, now, &cmd).unwrap_or_else(|e| panic!("{cmd:?} bei t={now}: {e}")).0
}

fn sell_all(s: &GameState, c: &Catalog, now: u64, item: &str) -> GameState {
    let qty = *s.inventory.get(item).unwrap_or_else(|| panic!("kein {item} im Lager"));
    run(s, c, now, Command::Sell { item: item.into(), quantity: qty })
}

fn sell_value(c: &Catalog, item: &str) -> u64 {
    c.item(item).unwrap().sell_value_centi()
}

#[test]
fn flower_from_seed_to_money() {
    let c = catalog();
    let (x, y) = first_tile(&c, 1, 1);
    let s = state(9_000, 1_000); // Level 15 erreicht (Rose ab Level 15)
    assert!(s.level(&c) >= 15);
    let s = run(&s, &c, 0, Command::Plant { item: "rose".into(), x, y });
    let s = run(&s, &c, 12_000, Command::Harvest { x, y });
    assert_eq!(s.inventory.get("rose"), Some(&3));
    let coins_before = s.coins;
    let s = sell_all(&s, &c, 12_000, "rose");
    assert_eq!(s.coins - coins_before, 3 * sell_value(&c, "rose"));
}

#[test]
fn flower_is_locked_below_its_level() {
    let c = catalog();
    let (x, y) = first_tile(&c, 1, 1);
    let err = apply(&state(0, 1_000), &c, 0, &Command::Plant { item: "rose".into(), x, y }).unwrap_err();
    assert!(matches!(err, ActionError::LevelTooLow { required: 15, .. }));
}

#[test]
fn tree_bears_fruit_again_and_again() {
    let c = catalog();
    let (x, y) = first_tile(&c, 1, 1);
    let s = state(700, 1_000); // Level 5, Apfelbaum ab Level 3
    let s = run(&s, &c, 0, Command::Plant { item: "apple".into(), x, y });
    let s = run(&s, &c, 43_200, Command::Harvest { x, y });
    let s = run(&s, &c, 86_400, Command::Harvest { x, y });
    assert_eq!(s.inventory.get("apple"), Some(&8));
    assert_eq!(s.garden.plots.len(), 1, "Baum steht noch");
    let s = sell_all(&s, &c, 86_400, "apple");
    assert_eq!(s.coins, (1_000 - 240) * 100 + 8 * sell_value(&c, "apple"));
}

#[test]
fn animal_needs_wheat_feed_and_time_then_pays() {
    let c = catalog();
    let (fx, fy) = first_tile(&c, 1, 1);
    let (sx, sy) = first_tile(&c, 2, 2);
    // 1) Weizen anbauen und ernten (liefert 2 Stück) ...
    let s = state(700, 1_000);
    let s = run(&s, &c, 0, Command::Plant { item: "wheat".into(), x: fx, y: fy });
    let s = run(&s, &c, 600, Command::Harvest { x: fx, y: fy });
    assert_eq!(s.inventory.get("wheat"), Some(&2));
    // 2) ... Hühnerfutter in der Mühle herstellen (2x Weizen, 120 s) ...
    let s = run(&s, &c, 600, Command::MillQueue { recipe: 1 });
    // Der Acker bleibt nach der Ernte liegen; er wird geräumt, weil der Stall dort stehen soll.
    let s = run(&s, &c, 600, Command::Remove { x: fx, y: fy });
    assert!(s.garden.plots.is_empty());
    // 3) ... Stall bauen (Huhn ab Level 2) und füttern (Mühle liefert beim Aufruf mit) ...
    let s = run(&s, &c, 780, Command::Plant { item: "chicken_upgrade_0".into(), x: sx, y: sy });
    let s = run(&s, &c, 780, Command::Feed { x: sx, y: sy });
    assert!(s.feed.is_empty(), "Futter verbraucht");
    // 4) ... nach 5400 s ernten und verkaufen.
    let s = run(&s, &c, 780 + 5_400, Command::Harvest { x: sx, y: sy });
    assert_eq!(s.inventory.get("chicken"), Some(&1));
    let before = s.coins;
    let s = sell_all(&s, &c, 780 + 5_400, "chicken");
    assert_eq!(s.coins - before, sell_value(&c, "chicken"));
}

#[test]
fn harvest_xp_is_scaled_for_the_prototype() {
    let c = catalog();
    let (x, y) = first_tile(&c, 1, 1);
    let s = run(&state(0, 100), &c, 0, Command::Plant { item: "wheat".into(), x, y });
    let s = run(&s, &c, 600, Command::Harvest { x, y });
    assert_eq!(s.xp_centi, 1_650, "0,33 EP x 50 = 16,5 XP");
}

#[test]
fn can_place_explains_why_a_spot_is_invalid() {
    let c = catalog();
    let (x, y) = first_tile(&c, 2, 2);
    let s = state(700, 1_000);
    assert_eq!(can_place(&s, &c, "chicken_upgrade_0", x, y), Ok(()));
    assert_eq!(can_place(&s, &c, "chicken_upgrade_0", 0, 0), Err(ActionError::NotBuildable));
    let s = run(&s, &c, 0, Command::Plant { item: "wheat".into(), x, y });
    assert_eq!(can_place(&s, &c, "chicken_upgrade_0", x, y), Err(ActionError::Occupied));
}
