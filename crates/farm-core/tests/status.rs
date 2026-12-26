//! Abfragen für Anzeigen: welches Objekt steht wo, wie lange dauert es noch.

use farm_core::{apply, Catalog, Command, GameState, PlotStatus};

const LAYOUT: usize = 1;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn rich() -> GameState {
    let mut s = GameState::new(LAYOUT, 1_000_000_00);
    s.xp_centi = 100_000_00;
    s
}

fn spot(c: &Catalog, w: usize) -> (u8, u8) {
    let l = &c.garden_layouts()[LAYOUT];
    for y in 0..22 - w {
        for x in 0..22 - w {
            if (0..w).all(|dy| (0..w).all(|dx| l.is_buildable(x + dx, y + dy))) {
                return (x as u8, y as u8);
            }
        }
    }
    panic!("keine Fläche");
}

#[test]
fn plot_at_finds_objects_by_any_covered_tile() {
    let c = catalog();
    let (x, y) = spot(&c, 2);
    let (s, _) = apply(&rich(), &c, 0, &Command::Plant { item: "chicken_upgrade_0".into(), x, y }).unwrap();
    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        assert_eq!(s.plot_at(&c, x + dx, y + dy).map(|p| p.item.as_str()), Some("chicken_upgrade_0"));
    }
    assert!(s.plot_at(&c, x + 2, y).is_none());
}

#[test]
fn remaining_time_counts_down_and_respects_fertilizer() {
    let c = catalog();
    let (x, y) = spot(&c, 1);
    let (mut s, _) = apply(&rich(), &c, 100, &Command::Plant { item: "wheat".into(), x, y }).unwrap();
    let plot = s.plot_at(&c, x, y).unwrap().clone();
    let item = c.item("wheat").unwrap();
    assert_eq!(PlotStatus::remaining_secs(&plot, item, 100), Some(600));
    assert_eq!(PlotStatus::remaining_secs(&plot, item, 400), Some(300));
    assert_eq!(PlotStatus::remaining_secs(&plot, item, 700), None, "fertig");

    s.inventory.insert("dung".into(), 1);
    let (s, _) = apply(&s, &c, 100, &Command::Fertilize { x, y }).unwrap();
    let plot = s.plot_at(&c, x, y).unwrap();
    assert_eq!(PlotStatus::remaining_secs(plot, item, 100), Some(570));
}

#[test]
fn hungry_stables_have_no_countdown() {
    let c = catalog();
    let (x, y) = spot(&c, 2);
    let (s, _) = apply(&rich(), &c, 0, &Command::Plant { item: "chicken_upgrade_0".into(), x, y }).unwrap();
    let plot = s.plot_at(&c, x, y).unwrap();
    let item = c.item("chicken_upgrade_0").unwrap();
    assert_eq!(PlotStatus::of(plot, item, 0), PlotStatus::Hungry);
    assert_eq!(PlotStatus::remaining_secs(plot, item, 0), None);
}
