//! Balance: ein Skript-Spieler mit festen Gewohnheiten spielt von Level 50 bis 100.
//! Zwei Sitzungen am Tag: alles Reife ernten, Äcker neu besäen (einige mit eigenen Sorten), Kreuzungsplätze füllen,
//! bei Gelegenheit eine Sortenschau. Geprüft wird der XP-Anteil der Saatstube und die Dauer.

use farm_core::{apply, Catalog, Command, Event, GameState, Parent, Plot, FIELD_ID};

const LAYOUT: usize = 1;
const TREES: usize = 20;
const FIELDS: usize = 40;
/// Äcker, auf denen eigene Sorten wachsen (für Prachtexemplare).
const VARIETY_FIELDS: usize = 10;

#[derive(Default, Debug)]
struct Tally {
    harvest_xp: u64,
    seedlab_xp: u64,
    freight_xp: u64,
    seedlab_coins_in: u64,
    seedlab_coins_out: u64,
    days: u32,
    medals: [u32; 3],
    crosses: u32,
    duplicates: u32,
    shows: u32,
}

fn tiles(c: &Catalog) -> Vec<(u8, u8)> {
    let layout = &c.garden_layouts()[LAYOUT];
    (0..22).flat_map(|y| (0..22).map(move |x| (x, y))).filter(|&(x, y)| layout.is_buildable(x, y)).map(|(x, y)| (x as u8, y as u8)).collect()
}

fn book(tally: &mut Tally, events: &[Event]) {
    for e in events {
        match e {
            Event::Harvested { xp_centi, .. } => tally.harvest_xp += xp_centi,
            Event::CrossFinished { xp_centi, refund_centi, duplicate, .. } => {
                tally.crosses += 1;
                tally.duplicates += u32::from(*duplicate);
                tally.seedlab_xp += xp_centi;
                tally.seedlab_coins_in += refund_centi;
            }
            Event::VarietyFirstHarvest { xp_centi, .. } => tally.seedlab_xp += xp_centi,
            Event::ShowJudged { xp_centi, reward_centi, medal, .. } => {
                tally.shows += 1;
                tally.seedlab_xp += xp_centi;
                tally.seedlab_coins_in += reward_centi;
                if let Some(m) = medal {
                    tally.medals[*m as usize] += 1;
                }
            }
            Event::FreightDelivered { xp_centi, .. } => tally.freight_xp += xp_centi,
            _ => {}
        }
    }
}

fn try_apply(s: &mut GameState, c: &Catalog, now: u64, cmd: Command, tally: &mut Tally) -> bool {
    match apply(s, c, now, &cmd) {
        Ok((next, events)) => {
            let spent = s.coins.saturating_sub(next.coins);
            if matches!(cmd, Command::CrossStart { .. } | Command::ShowEnter { .. }) {
                tally.seedlab_coins_out += spent;
            }
            book(tally, &events);
            *s = next;
            true
        }
        Err(_) => false,
    }
}

/// Wie ein aufmerksamer Spieler: alle Kombinationen aus bis zu drei Sorten durchrechnen, die beste nehmen.
fn best_entries(s: &GameState, c: &Catalog) -> Option<Vec<u32>> {
    let theme = farm_core::next_theme(&s.seedlab.show, s.level(c));
    let pool: Vec<(u32, farm_core::Genome, u8, String)> =
        s.seedlab.varieties.iter().filter(|v| v.showpieces > 0).map(|v| (v.id, v.genome, v.generation, v.base.clone())).collect();
    let mut best: Option<(u8, Vec<u32>)> = None;
    let n = pool.len();
    for a in 0..n {
        for b in a..n {
            for d in b..n {
                let mut pick = vec![pool[a].clone()];
                if b > a {
                    pick.push(pool[b].clone());
                }
                if d > b {
                    pick.push(pool[d].clone());
                }
                let (points, _) = farm_core::score(theme, &pick);
                if best.as_ref().is_none_or(|(p, _)| points > *p) {
                    best = Some((points, pick.iter().map(|e| e.0).collect()));
                }
            }
        }
    }
    best.map(|(_, ids)| ids)
}

fn session(s: &mut GameState, c: &Catalog, now: u64, fields: &[(u8, u8)], tally: &mut Tally) {
    // 1) alles Reife ernten
    let ready: Vec<(u8, u8)> = s.garden.plots.iter().map(|p| (p.x, p.y)).collect();
    for (x, y) in ready {
        try_apply(s, c, now, Command::Harvest { x, y }, tally);
    }
    // 2) Äcker besäen: die ersten mit Sorten (wenigste Prachtexemplare zuerst), Rest Lavendel
    let mut varieties: Vec<(u32, u32)> = s.seedlab.varieties.iter().map(|v| (v.showpieces, v.id)).collect();
    varieties.sort_unstable();
    for (i, &(x, y)) in fields.iter().enumerate() {
        let command = match varieties.get(i % VARIETY_FIELDS.max(1)) {
            Some(&(_, id)) if i < VARIETY_FIELDS => Command::PlantVariety { variety: id, x, y },
            _ => Command::Plant { item: "lavender".into(), x, y },
        };
        try_apply(s, c, now, command, tally);
    }
    // 3) Kreuzungsplätze füllen: neueste Sorte mit wechselnden Pflanzen, sonst zwei Pflanzen
    let partners = ["tomato", "melon", "blueberry", "sunflower", "lavender", "iris", "rose", "pumpkin"];
    for k in 0..3 {
        let partner = partners[(s.seedlab.seq as usize + k) % partners.len()];
        let mother = match s.seedlab.varieties.iter().max_by_key(|v| (v.generation, v.id)) {
            Some(v) if s.seedlab.seq.is_multiple_of(2) => Parent::Variety(v.id),
            _ => Parent::Plant("lavender".into()),
        };
        try_apply(s, c, now, Command::CrossStart { mother, father: Parent::Plant(partner.into()) }, tally);
    }
    // 4) Sortenschau, wenn möglich: die beste Auswahl (bis zu drei Sorten mit Prachtexemplar) zum aktuellen Thema
    if farm_core::wait_secs(&s.seedlab.show, now) == 0 {
        if let Some(entries) = best_entries(s, c) {
            try_apply(s, c, now, Command::ShowEnter { entries }, tally);
        }
    }
    // 5) Lager über 30 Stück verkaufen (hält Münzen im Fluss, behält Waren fürs Kreuzen)
    let surplus: Vec<(String, u32)> = s.inventory.iter().filter(|(_, n)| **n > 30).map(|(id, n)| (id.clone(), n - 30)).collect();
    for (item, quantity) in surplus {
        try_apply(s, c, now, Command::Sell { item, quantity }, tally);
    }
}

fn simulate() -> (Tally, GameState) {
    let c = Catalog::embedded().unwrap();
    let mut s = GameState::new(LAYOUT, 50_000_00);
    let mut xp = 0u64;
    while c.level_for_xp(xp) < 50 {
        xp = c.level_span(xp).1.unwrap();
    }
    s.xp_centi = xp * 100;
    for item in ["lavender", "tomato", "melon", "blueberry", "sunflower", "iris", "rose", "pumpkin"] {
        s.inventory.insert(item.into(), 30);
    }
    let spots = tiles(&c);
    for &(x, y) in spots.iter().take(TREES) {
        s.garden.plots.push(Plot { item: "orange_2".into(), x, y, planted_at: 0, ..Plot::default() });
    }
    let fields: Vec<(u8, u8)> = spots.iter().skip(TREES).take(FIELDS).copied().collect();
    for &(x, y) in &fields {
        s.garden.plots.push(Plot { item: FIELD_ID.into(), x, y, planted_at: 0, ..Plot::default() });
    }
    let mut tally = Tally::default();
    for day in 0..120u64 {
        tally.days = day as u32 + 1;
        for hour in [9, 19] {
            session(&mut s, &c, day * 86_400 + hour * 3_600, &fields, &mut tally);
        }
        if s.level(&c) >= 100 {
            break;
        }
    }
    (tally, s)
}

#[test]
fn the_seedlab_carries_a_fair_share_of_the_xp_from_50_to_100() {
    let (t, s) = simulate();
    let total = (t.harvest_xp + t.seedlab_xp + t.freight_xp) as f64;
    let share = t.seedlab_xp as f64 / total;
    let c = Catalog::embedded().unwrap();
    println!("{t:?}, Level {}, Anteil Saatstube {:.1} %, Sorten {}", s.level(&c), share * 100.0, s.seedlab.varieties.len());
    assert_eq!(s.level(&c), 100, "Level 100 in {} Tagen erreicht", t.days);
    assert!((0.15..=0.40).contains(&share), "Anteil der Saatstube an den XP: {:.1} %", share * 100.0);
    assert!((14..=60).contains(&t.days), "Dauer 50 → 100: {} Tage", t.days);
    assert!(t.seedlab_coins_out > t.seedlab_coins_in, "die Saatstube kostet unterm Strich Münzen");
    assert!(t.medals.iter().sum::<u32>() > 0, "es gibt Schleifen");
}
