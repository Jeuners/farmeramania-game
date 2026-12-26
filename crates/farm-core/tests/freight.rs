//! Frachtaufträge des Zugs: erzeugen, liefern, ablehnen.

use farm_core::{apply, ActionError, Catalog, Command, Event, GameState};

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn state_at_level(c: &Catalog, level: u32) -> GameState {
    let mut s = GameState::new(1, 1_000_00);
    // kleinste XP-Zahl, die genau dieses Level ergibt
    let xp = (0..2_000_000u64).step_by(50).find(|&xp| c.level_for_xp(xp) == level).expect("Level erreichbar");
    s.xp_centi = xp * 100;
    s
}

fn request(s: &GameState, c: &Catalog) -> Result<(GameState, Vec<Event>), ActionError> {
    apply(s, c, 10, &Command::FreightRequest)
}

fn offered(events: &[Event]) -> (Vec<(String, u32)>, u64, u64) {
    events
        .iter()
        .find_map(|e| match e {
            Event::FreightOffered { lines, reward_centi, xp_centi } => Some((lines.clone(), *reward_centi, *xp_centi)),
            _ => None,
        })
        .expect("FreightOffered")
}

#[test]
fn a_request_creates_a_small_deterministic_order() {
    let c = catalog();
    let s = state_at_level(&c, 5);
    let (a, ev_a) = request(&s, &c).unwrap();
    let (b, _) = request(&s, &c).unwrap();
    assert_eq!(a.freight, b.freight, "gleicher Stand → gleicher Auftrag");
    let (lines, reward, xp) = offered(&ev_a);
    assert!((1..=3).contains(&lines.len()));
    assert!(lines.iter().all(|(_, q)| (2..=6).contains(q)));
    assert!(reward > 0 && xp > 0);
    assert_eq!(a.freight.order.as_ref().unwrap().lines, lines);
}

#[test]
fn the_reward_is_a_bonus_over_the_plain_sell_value() {
    let c = catalog();
    let (_, ev) = request(&state_at_level(&c, 5), &c).unwrap();
    let (lines, reward, _) = offered(&ev);
    let plain: u64 = lines.iter().map(|(id, q)| c.item(id).unwrap().sell_value_centi() * u64::from(*q)).sum();
    assert!(reward > plain, "Bonus über dem Marktwert: {reward} > {plain}");
    assert!(reward <= plain * 2, "aber nicht übertrieben");
}

#[test]
fn only_goods_the_player_can_already_grow_are_requested() {
    let c = catalog();
    let s = state_at_level(&c, 1);
    for seq in 0..40 {
        let mut s = s.clone();
        s.freight.seq = seq;
        let (_, ev) = request(&s, &c).unwrap();
        for (id, _) in offered(&ev).0 {
            let growable = c.items().iter().any(|i| (i.id == id || i.revenue_item == id) && i.required_level <= 1);
            assert!(growable, "{id} ist auf Level 1 nicht anbaubar");
        }
    }
}

#[test]
fn different_counters_give_variety() {
    let c = catalog();
    let s = state_at_level(&c, 20);
    let mut seen = std::collections::BTreeSet::new();
    for seq in 0..30 {
        let mut s = s.clone();
        s.freight.seq = seq;
        seen.insert(request(&s, &c).unwrap().0.freight.order.unwrap().lines);
    }
    assert!(seen.len() >= 10, "nur {} verschiedene Aufträge", seen.len());
}

#[test]
fn a_second_request_while_one_is_open_is_refused() {
    let c = catalog();
    let (s, _) = request(&state_at_level(&c, 5), &c).unwrap();
    assert_eq!(request(&s, &c).unwrap_err(), ActionError::FreightPending);
}

#[test]
fn delivering_needs_all_goods_and_changes_nothing_otherwise() {
    let c = catalog();
    let (s, ev) = request(&state_at_level(&c, 5), &c).unwrap();
    let (lines, _, _) = offered(&ev);
    assert!(matches!(apply(&s, &c, 11, &Command::FreightDeliver), Err(ActionError::MissingGoods { .. })));
    let mut partial = s.clone();
    for (id, q) in &lines {
        partial.inventory.insert(id.clone(), q.saturating_sub(1));
    }
    assert!(matches!(apply(&partial, &c, 11, &Command::FreightDeliver), Err(ActionError::MissingGoods { .. })));
}

#[test]
fn delivering_consumes_goods_pays_and_clears_the_order() {
    let c = catalog();
    let (mut s, ev) = request(&state_at_level(&c, 5), &c).unwrap();
    let (lines, reward, xp) = offered(&ev);
    for (id, q) in &lines {
        s.inventory.insert(id.clone(), q + 1); // eins übrig
    }
    let (after, events) = apply(&s, &c, 11, &Command::FreightDeliver).unwrap();
    assert_eq!(after.coins, s.coins + reward);
    assert_eq!(after.xp_centi, s.xp_centi + xp);
    for (id, _) in &lines {
        assert_eq!(after.inventory.get(id), Some(&1), "genau die bestellte Menge abgezogen");
    }
    assert!(after.freight.order.is_none());
    assert_eq!(after.freight.seq, s.freight.seq + 1);
    assert_eq!(after.freight.delivered, 1);
    assert!(events.iter().any(|e| matches!(e, Event::FreightDelivered { .. })));
}

#[test]
fn used_up_goods_leave_no_zero_entries() {
    let c = catalog();
    let (mut s, ev) = request(&state_at_level(&c, 5), &c).unwrap();
    for (id, q) in offered(&ev).0 {
        s.inventory.insert(id, q);
    }
    let (after, _) = apply(&s, &c, 11, &Command::FreightDeliver).unwrap();
    assert!(after.inventory.values().all(|&n| n > 0));
}

#[test]
fn declining_is_free_and_moves_on() {
    let c = catalog();
    let (s, _) = request(&state_at_level(&c, 5), &c).unwrap();
    let (after, events) = apply(&s, &c, 12, &Command::FreightDecline).unwrap();
    assert!(after.freight.order.is_none());
    assert_eq!(after.coins, s.coins);
    assert_eq!(after.freight.seq, s.freight.seq + 1);
    assert_eq!(after.freight.delivered, 0);
    assert!(events.iter().any(|e| matches!(e, Event::FreightDeclined)));
}

#[test]
fn deliver_or_decline_without_an_order_is_an_error() {
    let c = catalog();
    let s = state_at_level(&c, 5);
    assert_eq!(apply(&s, &c, 1, &Command::FreightDeliver).unwrap_err(), ActionError::NoFreight);
    assert_eq!(apply(&s, &c, 1, &Command::FreightDecline).unwrap_err(), ActionError::NoFreight);
}

#[test]
fn old_saves_without_freight_still_load() {
    let c = catalog();
    let mut value = serde_json::to_value(state_at_level(&c, 3)).unwrap();
    value.as_object_mut().unwrap().remove("freight");
    let state: GameState = serde_json::from_value(value).unwrap();
    assert!(state.freight.order.is_none());
    assert_eq!(state.freight.seq, 0);
}
