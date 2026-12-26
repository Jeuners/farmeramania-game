//! Sortenschau: Takt, Prachtexemplare, Punkte, Schleifen.

use farm_core::{apply, medal_for, next_theme, score, ActionError, Catalog, Command, Event, GameState, Genome, Pattern, Show, Size, Theme, Variety, SHOW_COOLDOWN_SECS, SHOW_FEE_CENTI};

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn state_at(c: &Catalog, level: u32) -> GameState {
    let mut s = GameState::new(1, 100_000_00);
    let mut xp = 0u64;
    while c.level_for_xp(xp) < level {
        xp = c.level_span(xp).1.unwrap();
    }
    s.xp_centi = xp * 100;
    s
}

fn variety(id: u32, genome: Genome, showpieces: u32) -> Variety {
    Variety {
        id,
        base: "wheat".into(),
        name: None,
        genome,
        generation: 1,
        parents: (farm_core::Parent::Plant("wheat".into()), farm_core::Parent::Plant("carrot".into())),
        bred_at: 0,
        harvested: 3,
        showpieces,
        medals: [0; 3],
    }
}

fn plain(hue: u8) -> Genome {
    Genome { hue, hue2: hue, pattern: Pattern::Plain, size: Size::Normal, scent: false, glow: false, butterflies: false, gold: false }
}

#[test]
fn a_show_needs_showpieces_and_consumes_them() {
    let c = catalog();
    let mut s = state_at(&c, 50);
    s.seedlab.varieties.push(variety(1, plain(0), 0));
    assert_eq!(apply(&s, &c, 0, &Command::ShowEnter { entries: vec![1] }).unwrap_err(), ActionError::NoShowpiece);
    s.seedlab.varieties[0].showpieces = 2;
    let (after, events) = apply(&s, &c, 0, &Command::ShowEnter { entries: vec![1] }).unwrap();
    assert_eq!(after.seedlab.varieties[0].showpieces, 1);
    assert!(events.iter().any(|e| matches!(e, Event::ShowJudged { .. })));
    assert!(after.seedlab.show.last.is_some());
    let fee_paid = s.coins + after.seedlab.show.last.as_ref().unwrap().reward_centi - after.coins;
    assert_eq!(fee_paid, SHOW_FEE_CENTI);
}

#[test]
fn shows_are_twenty_hours_apart() {
    let c = catalog();
    let mut s = state_at(&c, 50);
    s.seedlab.varieties.push(variety(1, plain(0), 5));
    let (s, _) = apply(&s, &c, 1_000, &Command::ShowEnter { entries: vec![1] }).unwrap();
    let err = apply(&s, &c, 1_000 + SHOW_COOLDOWN_SECS - 60, &Command::ShowEnter { entries: vec![1] }).unwrap_err();
    assert_eq!(err, ActionError::ShowCooldown { secs: 60 });
    assert!(err.to_string().contains("1 min"));
    assert!(apply(&s, &c, 1_000 + SHOW_COOLDOWN_SECS, &Command::ShowEnter { entries: vec![1] }).is_ok());
}

#[test]
fn entries_must_be_one_to_three_different_varieties() {
    let c = catalog();
    let mut s = state_at(&c, 50);
    for id in 1..=4 {
        s.seedlab.varieties.push(variety(id, plain(id as u8), 1));
    }
    for bad in [vec![], vec![1, 1], vec![1, 2, 3, 4]] {
        assert_eq!(apply(&s, &c, 0, &Command::ShowEnter { entries: bad.clone() }).unwrap_err(), ActionError::InvalidEntries, "{bad:?}");
    }
    assert_eq!(apply(&s, &c, 0, &Command::ShowEnter { entries: vec![9] }).unwrap_err(), ActionError::UnknownVariety);
    assert!(apply(&s, &c, 0, &Command::ShowEnter { entries: vec![1, 2, 3] }).is_ok());
}

#[test]
fn below_level_50_there_is_no_show() {
    let c = catalog();
    let mut s = state_at(&c, 49);
    s.seedlab.varieties.push(variety(1, plain(0), 1));
    assert!(matches!(apply(&s, &c, 0, &Command::ShowEnter { entries: vec![1] }).unwrap_err(), ActionError::LevelTooLow { .. }));
}

#[test]
fn scores_follow_the_formula() {
    let entry = |id, g: Genome, gen: u8, base: &str| (id, g, gen, base.to_string());
    // Rote, schlichte Sorte zum Thema „Rot und rund“: 0 Seltenheit + 45 Thema + 2 Generation → Bronze
    let (points, per) = score(Theme::RedAndRound, &[entry(1, plain(0), 1, "wheat")]);
    assert_eq!(points, 47);
    assert_eq!(per, vec![(1, 45)]);
    assert_eq!(medal_for(points), Some(0), "eine passende Sorte reicht für Bronze");
    // Prachtsorte: gestreift zweifarbig (10), Riese (10), Nachtglanz (10), Gold (14) → gedeckelt 35
    let star = Genome { hue: 0, hue2: 6, pattern: Pattern::Striped, size: Size::Giant, glow: true, gold: true, ..plain(0) };
    let (points, _) = score(Theme::Giants, &[entry(1, star, 5, "wheat")]);
    assert_eq!(points, 35 + 45 + 10);
    // Dreiklang: drei Farben, drei Pflanzen → volle Themenpunkte und Vielfalt
    let three = [entry(1, plain(0), 1, "wheat"), entry(2, plain(6), 1, "carrot"), entry(3, plain(11), 1, "tomato")];
    let (points, _) = score(Theme::Triad, &three);
    assert_eq!(points, 45 + 2 + 10);
    // Unpassend und schlicht: keine Schleife
    assert_eq!(medal_for(score(Theme::SkyBlue, &[entry(1, plain(0), 1, "wheat")]).0), None);
}

#[test]
fn medals_pay_out_and_are_counted() {
    let c = catalog();
    let mut s = state_at(&c, 90);
    let star = Genome { hue: 0, hue2: 6, pattern: Pattern::Striped, size: Size::Giant, glow: true, gold: true, scent: true, butterflies: true };
    s.seedlab.varieties.push(Variety { generation: 6, ..variety(1, star, 1) });
    let theme = next_theme(&s.seedlab.show, s.level(&c));
    let (after, events) = apply(&s, &c, 0, &Command::ShowEnter { entries: vec![1] }).unwrap();
    let Some(Event::ShowJudged { score, medal, reward_centi, .. }) = events.iter().find(|e| matches!(e, Event::ShowJudged { .. })) else { panic!() };
    assert_eq!(*medal, medal_for(*score));
    assert!(score >= &40, "{theme:?}: {score}");
    let m = medal.unwrap() as usize;
    assert_eq!(after.seedlab.show.medals[m], 1);
    assert_eq!(after.seedlab.varieties[0].medals[m], 1);
    assert_eq!(after.stats.medals[m], 1);
    assert!(*reward_centi > SHOW_FEE_CENTI);
}

#[test]
fn themes_are_deterministic_and_respect_the_level() {
    let show = Show::default();
    assert_eq!(next_theme(&show, 50), next_theme(&show, 50));
    for seq in 0..200 {
        let show = Show { seq, ..Show::default() };
        assert!(next_theme(&show, 50).min_level() <= 50);
        assert!(next_theme(&show, 74) != Theme::NightShow);
    }
    let seen: std::collections::BTreeSet<String> = (0..500).map(|seq| format!("{:?}", next_theme(&Show { seq, ..Show::default() }, 100))).collect();
    assert_eq!(seen.len(), Theme::ALL.len(), "auf Level 100 kommen alle Themen vor");
}
