use farm_core::{Catalog, GrowthStage, ItemKind};

fn catalog() -> Catalog {
    Catalog::embedded().expect("eingebettete Daten müssen laden")
}

#[test]
fn loads_all_items_with_unique_ids() {
    let c = catalog();
    let ids: std::collections::HashSet<&str> = c.items().iter().map(|i| i.id.as_str()).collect();
    let uids: std::collections::HashSet<u32> = c.items().iter().map(|i| i.uid).collect();
    assert!(c.items().len() >= 120);
    assert_eq!(ids.len(), c.items().len(), "Kennungen sind eindeutig");
    assert_eq!(uids.len(), c.items().len(), "Nummern sind eindeutig");
}

#[test]
fn finds_item_by_id_and_uid() {
    let c = catalog();
    let apple = c.item("apple").expect("apple existiert");
    assert_eq!(apple.kind, ItemKind::Tree);
    assert!(apple.required_level >= 1);
    assert_eq!(c.item_by_uid(apple.uid).map(|i| i.id.as_str()), Some("apple"));
}

#[test]
fn returns_none_for_unknown_item() {
    assert!(catalog().item("gibt-es-nicht").is_none());
    assert!(catalog().item_by_uid(u32::MAX).is_none());
}

#[test]
fn maps_unknown_item_type_to_other_instead_of_failing() {
    assert_eq!(ItemKind::from_raw("tree"), ItemKind::Tree);
    assert_eq!(ItemKind::from_raw("zzz"), ItemKind::Other("zzz".to_string()));
}

#[test]
fn level_for_xp_uses_thresholds() {
    let c = catalog();
    let (_, second) = c.level_span(0);
    let second = second.expect("es gibt ein Level 2");
    assert_eq!(c.level_for_xp(0), 1);
    assert_eq!(c.level_for_xp(second - 1), 1);
    assert_eq!(c.level_for_xp(second), 2);
    let (_, third) = c.level_span(second);
    assert_eq!(c.level_for_xp(third.expect("es gibt ein Level 3") - 1), 2);
}

#[test]
fn level_is_capped_at_max_level() {
    let c = catalog();
    assert_eq!(c.level_for_xp(u64::MAX), c.max_level());
    assert!(c.max_level() >= 60);
}

#[test]
fn garden_layouts_are_22x22() {
    let c = catalog();
    assert!(c.garden_layouts().len() >= 15, "die Gartenleiste kennt 15 Gärten");
    for layout in c.garden_layouts() {
        assert_eq!(layout.rows().len(), 22);
        assert!(layout.rows().iter().all(|r| r.len() == 22));
    }
    let layout = &c.garden_layouts()[2];
    assert!(!layout.is_buildable(0, 0), "die Ecke liegt außerhalb");
    assert!((0..22).any(|y| (0..22).any(|x| layout.is_buildable(x, y))), "irgendwo kann man bauen");
    assert!(!layout.is_buildable(99, 99));
}

#[test]
fn growth_is_computed_from_timestamps() {
    let apple_growth = 43_200.0; // 12 h
    assert_eq!(GrowthStage::at(1_000, 1_000, apple_growth), GrowthStage::Growing { percent: 0 });
    assert_eq!(GrowthStage::at(1_000, 1_000 + 21_600, apple_growth), GrowthStage::Growing { percent: 50 });
    assert_eq!(GrowthStage::at(1_000, 1_000 + 43_200, apple_growth), GrowthStage::Ready);
    assert_eq!(GrowthStage::at(1_000, 999_999, apple_growth), GrowthStage::Ready);
}

#[test]
fn growth_handles_clock_skew_and_instant_items() {
    assert_eq!(GrowthStage::at(5_000, 4_000, 100.0), GrowthStage::Growing { percent: 0 });
    assert_eq!(GrowthStage::at(0, 0, 0.0), GrowthStage::Ready);
}

#[test]
fn level_span_gives_the_xp_range_of_the_current_level() {
    let c = catalog();
    let (_, second) = c.level_span(0);
    let second = second.unwrap();
    assert_eq!(c.level_span(second - 1), (0, Some(second)));
    let (low, third) = c.level_span(second);
    assert_eq!(low, second);
    assert!(third.unwrap() > second);
    let (low, high) = c.level_span(u64::MAX);
    assert!(low > 0 && high.is_none(), "höchstes Level hat keine nächste Schwelle");
}

#[test]
fn the_cheapest_seed_is_the_cheapest_buyable_coin_plant() {
    let c = catalog();
    let expected = c.items().iter().filter(|i| i.kind == ItemKind::Plant && i.is_buyable && !i.is_event_item && i.currency == farm_core::Currency::Coins).map(|i| i.price_centi()).min().unwrap();
    assert_eq!(c.cheapest_seed_centi(), expected);
    assert!(expected > 0);
}
