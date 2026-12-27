//! Entwickler-Hilfe: `FARM_DEMO=1` füllt den Garten, `FARM_AUTOSHOT=<datei.png>` speichert
//! nach kurzer Zeit einen Screenshot und beendet den Client (zum Prüfen ohne Mausklicks).

use farm_core::{Catalog, Command, GameState, Timestamp};
use farm_session::GameBackend;

pub fn enabled() -> bool {
    std::env::var_os("FARM_DEMO").is_some()
}

/// `FARM_CLEAN=1` zeichnet nur den Garten, ohne Leisten und Fenster (für Bilder der Website).
pub fn clean_shot() -> bool {
    std::env::var_os("FARM_CLEAN").is_some()
}

/// `FARM_TAB=1` startet mit dem zweiten Reiter (nur für Screenshots).
pub fn tab_override() -> Option<usize> {
    std::env::var("FARM_TAB").ok()?.parse().ok()
}

/// `FARM_HOVER=x,y` setzt die Mausposition in Pixeln (nur für Screenshots).
pub fn hover_override() -> Option<(f32, f32)> {
    let value = std::env::var("FARM_HOVER").ok()?;
    let (x, y) = value.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// `FARM_SELECT=<item-id>` wählt ein Item vor (nur für Screenshots).
pub fn select_override() -> Option<String> {
    std::env::var("FARM_SELECT").ok()
}

/// `FARM_ZONES=<n>` startet mit n freigeschalteten Zonen (nur für Screenshots).
pub fn zones_override() -> Option<u8> {
    std::env::var("FARM_ZONES").ok()?.parse().ok()
}

/// `FARM_LAYOUT=<n>` startet im Demo-Modus in Garten-Layout n (nur für Screenshots).
pub fn layout_override() -> Option<usize> {
    std::env::var("FARM_LAYOUT").ok()?.parse().ok()
}

/// `FARM_MENU_SCREEN=saves|online` öffnet direkt diesen Menü-Bildschirm (nur für Screenshots).
pub fn menu_screen() -> Option<crate::menu::Screen> {
    match std::env::var("FARM_MENU_SCREEN").ok()?.as_str() {
        "saves" => Some(crate::menu::Screen::Saves),
        "online" => Some(crate::menu::Screen::Online),
        "updates" => Some(crate::menu::Screen::Updates),
        _ => None,
    }
}

/// `FARM_ANGLE=<grad>` dreht die Platte beim Start (nur für Screenshots).
pub fn angle_override() -> Option<f32> {
    std::env::var("FARM_ANGLE").ok()?.parse::<f32>().ok().map(f32::to_radians)
}

// ---------- Bildfolge für Videos ----------
//
// `FARM_RECORD=<ordner>` speichert nach dem Vorlauf (`FARM_AUTOSHOT_FRAMES`) `FARM_RECORD_FRAMES` Bilder
// (Standard 240) als `frame_0000.png` … und beendet dann das Spiel. Währenddessen laufen gleichmäßig
// (sanft ein- und ausgeblendet) die Uhrzeit `FARM_HOUR` → `FARM_HOUR_END`, die Drehung `FARM_ANGLE` → `FARM_ANGLE_END`
// (Grad).

static RECORD_T: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn record_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("FARM_RECORD").map(std::path::PathBuf::from)
}

pub fn record_frames() -> u32 {
    std::env::var("FARM_RECORD_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(240)
}

/// Fortschritt der Aufnahme setzen (0..1), aus der Bildnummer seit Start.
pub fn set_record_frame(frame: u32) {
    let warm = autoshot_frames();
    let t = if frame <= warm { 0.0 } else { ((frame - warm) as f32 / (record_frames().max(2) - 1) as f32).clamp(0.0, 1.0) };
    RECORD_T.store(t.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Weicher Verlauf 0..1 (smoothstep), nur während einer Aufnahme.
fn record_ease() -> Option<f32> {
    record_dir()?;
    let t = f32::from_bits(RECORD_T.load(std::sync::atomic::Ordering::Relaxed));
    Some(t * t * (3.0 - 2.0 * t))
}

fn env_f32(name: &str) -> Option<f32> {
    std::env::var(name).ok()?.parse().ok()
}

fn lerp_env(start: &str, end: &str) -> Option<f32> {
    let a = env_f32(start)?;
    match (record_ease(), env_f32(end)) {
        (Some(t), Some(b)) => Some(a + (b - a) * t),
        _ => Some(a),
    }
}

/// Drehwinkel während einer Aufnahme (Bogenmaß), sonst `None`.
pub fn record_angle() -> Option<f32> {
    record_ease()?;
    env_f32("FARM_ANGLE_END")?;
    lerp_env("FARM_ANGLE", "FARM_ANGLE_END").map(f32::to_radians)
}

/// `FARM_ZOOM=<faktor>` vergrößert die eingepasste Ansicht um die Mitte (nur für Screenshots).
pub fn zoom_override() -> Option<f32> {
    std::env::var("FARM_ZOOM").ok()?.parse().ok()
}

/// Nach wie vielen Bildern der Screenshot entsteht (Standard 30; länger für Abläufe wie den Zughalt).
pub fn autoshot_frames() -> u32 {
    std::env::var("FARM_AUTOSHOT_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(30)
}

/// Feste Uhrzeit für Screenshots (`FARM_HOUR=21.5`); sonst läuft der Tag.
pub fn hour_override() -> Option<f32> {
    lerp_env("FARM_HOUR", "FARM_HOUR_END")
}

/// Entwickler: `FARM_TALK=bauer` öffnet ein Gespräch mit dieser Rolle (bauer, pfleger, gaertner, vorsteher, reisender,
/// dorfbewohner, kind); `FARM_TALK_SAY=…` schaltet die KI ein und sagt danach etwas.
pub fn talk_request() -> Option<(farm_folk::agent::Role, Option<String>)> {
    use farm_folk::agent::Role;
    let role = match std::env::var("FARM_TALK").ok()?.to_lowercase().as_str() {
        "bauer" => Role::Farmer,
        "pfleger" => Role::Keeper,
        "gaertner" => Role::Gardener,
        "vorsteher" => Role::StationMaster,
        "reisender" => Role::Passenger,
        "dorfbewohner" => Role::Villager,
        "kind" => Role::Child,
        _ => return None,
    };
    Some((role, std::env::var("FARM_TALK_SAY").ok().filter(|s| !s.is_empty())))
}

/// `FARM_FOLLOW=Jeuner` hält die Kamera auf dieser Figur, mit `FARM_ZOOM` als Vergrößerung (für Bilder und Videos).
pub fn follow() -> Option<String> {
    std::env::var("FARM_FOLLOW").ok().filter(|s| !s.is_empty())
}

/// `FARM_WINDOW=1000x700` startet mit dieser Fenstergröße (zum Prüfen schmaler Layouts).
pub fn window_override() -> Option<(i32, i32)> {
    parse_window(&std::env::var("FARM_WINDOW").ok()?)
}

fn parse_window(value: &str) -> Option<(i32, i32)> {
    let (w, h) = value.trim().split_once(['x', 'X'])?;
    let (w, h) = (w.trim().parse::<i32>().ok()?, h.trim().parse::<i32>().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

pub fn autoshot_path() -> Option<String> {
    std::env::var("FARM_AUTOSHOT").ok()
}

/// `FARM_MODAL=breed|mill|orders|stats` öffnet ein großes Fenster (nur für Screenshots).
pub fn modal_override() -> Option<crate::modal::Modal> {
    match std::env::var("FARM_MODAL").ok()?.as_str() {
        "breed" => Some(crate::modal::Modal::Breed),
        "mill" => Some(crate::modal::Modal::Mill),
        "orders" => Some(crate::modal::Modal::Orders),
        "stats" => Some(crate::modal::Modal::Stats),
        "seedlab" => Some(crate::modal::Modal::Seedlab),
        _ => None,
    }
}

// ---------- Saatstube ----------

/// `FARM_DEMO_SEEDLAB=1`: Sortenbuch mit Beispielsorten, eine laufende Kreuzung und eine vergangene Schau.
fn seedlab_demo() -> bool {
    std::env::var_os("FARM_DEMO_SEEDLAB").is_some()
}

fn demo_genome(i: u32) -> farm_core::Genome {
    use farm_core::{Genome, Pattern, Size};
    let patterns = [Pattern::Plain, Pattern::Striped, Pattern::Speckled, Pattern::TwoTone];
    let sizes = [Size::Normal, Size::Large, Size::Giant, Size::Small];
    Genome {
        hue: (i * 5 % 16) as u8,
        hue2: (i * 11 % 16) as u8,
        pattern: patterns[i as usize % 4],
        size: sizes[(i as usize / 2) % 4],
        scent: i.is_multiple_of(3),
        glow: i % 4 == 1,
        butterflies: i % 5 == 2,
        gold: i == 7,
    }
}

/// Kreuzbare Pflanzen der Demo-Sorten (Mutterlinie).
const SEEDLAB_BASES: [&str; 6] = ["tomato", "sunflower", "rose", "melon", "tulip", "strawberry"];

pub fn stock_seedlab(state: &mut GameState) {
    if !seedlab_demo() {
        return;
    }
    use farm_core::{Parent, Variety};
    for i in 0..10u32 {
        let base = SEEDLAB_BASES[i as usize % SEEDLAB_BASES.len()];
        state.seedlab.varieties.push(Variety {
            id: i + 1,
            base: base.into(),
            name: (i == 3).then(|| "Omas Liebling".to_string()),
            genome: demo_genome(i),
            generation: 1 + (i % 4) as u8,
            parents: (Parent::Plant(base.into()), Parent::Plant("lavender".into())),
            bred_at: 0,
            harvested: 3 + i,
            showpieces: i % 3,
            medals: [i % 2, u32::from(i == 4), u32::from(i == 7)],
        });
    }
    state.seedlab.next_id = 10;
    state.seedlab.gift_used = true;
    state.seedlab.show.medals = [6, 2, 1];
    for (id, n) in [("tomato", 40), ("lavender", 30), ("melon", 12), ("rose", 25), ("sunflower", 20)] {
        state.inventory.insert(id.into(), n);
    }
}

/// Fenster-Zustand für Screenshots: `FARM_SEEDLAB_TAB=0|1|2`, gewählte Eltern und Sorte.
pub fn seedlab_window(w: &mut crate::seedlab_ui::SeedlabWindow, state: &GameState) {
    if !seedlab_demo() {
        return;
    }
    let tab = std::env::var("FARM_SEEDLAB_TAB").ok().and_then(|t| t.parse::<usize>().ok()).unwrap_or(0);
    w.tab = crate::seedlab_ui::TABS[tab.min(2)].0;
    w.mother = Some(farm_core::Parent::Variety(2));
    w.father = Some(farm_core::Parent::Plant("lavender".into()));
    w.book_pick = state.seedlab.varieties.get(7).map(|v| v.id);
    w.show_pick = crate::seedlab_ui::showable(state).iter().take(2).map(|v| v.id).collect();
}

/// Lager für Mühlen-Screenshots: reicht für grüne Plaketten bei den ersten Rezepten, nicht für alle.
const MILL_STOCK: [(&str, u32); 9] =
    [("wheat", 40), ("carrot", 14), ("salad", 6), ("hay", 20), ("oats", 9), ("maize", 4), ("pumpkin", 1), ("spinach", 4), ("potato", 2)];
/// Schon gemahlenes Futter (Futterleiste im Fenster).
const MILL_FEED: [(&str, u32); 3] = [("chicken", 4), ("cow", 2), ("superfutter", 1)];
/// Gemischter Stapel: Huhn läuft seit `MILL_RUNNING_SECS`, dahinter Kaninchen, Huhn, Schaf.
const MILL_STACK: [u32; 4] = [1, 2, 1, 3];
const MILL_RUNNING_SECS: u64 = 50;

/// `FARM_XP=<punkte>` setzt im Demo-Modus die Erfahrung (z. B. für gesperrte Rezepte im Bild).
pub fn xp_override() -> Option<u64> {
    std::env::var("FARM_XP").ok()?.parse().ok()
}

/// Mühlen-Screenshot (`FARM_MODAL=mill`): gefülltes Lager; `FARM_MILL_STACK=0` lässt die Mühle leer.
fn mill_demo() -> bool {
    modal_override() == Some(crate::modal::Modal::Mill)
}

fn mill_stack_wanted() -> bool {
    mill_demo() && std::env::var("FARM_MILL_STACK").map_or(true, |v| v != "0")
}

/// Dichter Vorführgarten: Futter für alle Ställe, damit sie gefüttert (zufrieden) im Bild stehen.
pub fn stock_feed(state: &mut GameState, catalog: &Catalog) {
    if std::env::var_os("FARM_DEMO_DENSE").is_none() {
        return;
    }
    for item in catalog.items() {
        if item.needs_feed() {
            state.feed.insert(item.feed.clone(), 99);
        }
    }
}

/// Füllt Lager und Futter für Mühlen-Screenshots (nur neuer Demo-Spielstand).
pub fn stock_mill(state: &mut GameState) {
    if !mill_demo() {
        return;
    }
    MILL_STOCK.iter().for_each(|(ware, n)| {
        state.inventory.insert((*ware).to_string(), *n);
    });
    MILL_FEED.iter().for_each(|(feed, n)| {
        state.feed.insert((*feed).to_string(), *n);
    });
}

/// Wirft einen gemischten Stapel an; der erste Auftrag läuft schon eine Weile.
pub fn queue_mill_stack(backend: &mut dyn GameBackend, now: Timestamp) {
    if !mill_stack_wanted() {
        return;
    }
    for (i, recipe) in MILL_STACK.iter().enumerate() {
        let at = if i == 0 { now.saturating_sub(MILL_RUNNING_SECS) } else { now };
        let _ = backend.submit(at, Command::MillQueue { recipe: *recipe });
    }
}

/// Pflanzt Items in ein Raster; das Alter wird gestaffelt, damit alle Wachstumsstufen sichtbar sind.
pub fn populate(backend: &mut dyn GameBackend, catalog: &Catalog, now: Timestamp) {
    let default = [
        "wheat", "carrot", "rabbit_upgrade_0", "sunflower", "acker", "apple", "firtree", "plum", "sheep_upgrade_0", "igloo", "maize", "acker",
    ];
    // `FARM_DEMO_ITEMS=cow,horse_upgrade_0,…` legt die Items fest (nur für Screenshots).
    let custom = std::env::var("FARM_DEMO_ITEMS").ok();
    let items: Vec<&str> = match custom.as_deref() {
        Some(list) => list.split(',').map(str::trim).filter(|s| !s.is_empty()).collect(),
        None => default.to_vec(),
    };
    if items.is_empty() {
        return;
    }
    let layout = &catalog.garden_layouts()[backend.state().garden.layout];
    if std::env::var_os("FARM_DEMO_DENSE").is_some() {
        populate_dense(backend, catalog, now, &items, layout);
        return;
    }
    let mut cells = Vec::new();
    for (y, row) in layout.rows().iter().enumerate() {
        for x in 0..row.len() {
            if layout.is_buildable(x, y) && x % 2 == 0 && y % 2 == 0 {
                cells.push((x as u8, y as u8));
            }
        }
    }
    for (i, (x, y)) in cells.into_iter().enumerate().take(40) {
        let id = items[i % items.len()];
        let Some(item) = catalog.item(id) else { continue };
        // Alter von 0 % bis über 100 % der Wachstumszeit.
        let age = (item.growth_secs * (i % 5) as f64 * 0.3) as u64;
        let planted_at = now.saturating_sub(age);
        let _ = backend.submit(planted_at, Command::Plant { item: id.into(), x, y });
    }
    if seedlab_demo() {
        // Sortenbeete in die freien Ecken: reif, damit Farben und Muster zu sehen sind
        let ids: Vec<(u32, String)> = backend.state().seedlab.varieties.iter().map(|v| (v.id, v.base.clone())).collect();
        let free: Vec<(u8, u8)> = (0..22u8).flat_map(|y| (0..22u8).map(move |x| (x, y))).filter(|&(x, y)| x % 2 == 1 && y % 2 == 0 && layout.is_buildable(x as usize, y as usize)).collect();
        for ((id, base), (x, y)) in ids.iter().cycle().zip(free).take(30) {
            let grow = catalog.item(base).map_or(0, |i| i.growth_secs as u64);
            let _ = backend.submit(now.saturating_sub(grow + 1), Command::PlantVariety { variety: *id, x, y });
        }
        let _ = backend.submit(now.saturating_sub(1_800), Command::CrossStart { mother: farm_core::Parent::Variety(2), father: farm_core::Parent::Plant("lavender".into()) });
    }
}

/// `FARM_DEMO_DENSE=1`: bepflanzt den Garten in 3×3-Flecken (je Fleck ein Item, jeder vierte bleibt Wiese),
/// fast alles nahe der Reife – für Bilder der Website. Größere Items (Gehege) nur an der Fleck-Ecke.
fn populate_dense(backend: &mut dyn GameBackend, catalog: &Catalog, now: Timestamp, items: &[&str], layout: &farm_core::GardenLayout) {
    const PATCH: usize = 3;
    let mix = |a: usize, b: usize| (a.wrapping_mul(73_856_093) ^ b.wrapping_mul(19_349_663)).wrapping_mul(2_654_435_761) >> 7;
    for (y, row) in layout.rows().iter().enumerate() {
        for x in 0..row.len() {
            if !layout.is_buildable(x, y) {
                continue;
            }
            let (px, py) = (x / PATCH, y / PATCH);
            let h = mix(px, py);
            if h % 4 == 0 {
                continue; // Wiese
            }
            let id = items[h % items.len()];
            let Some(item) = catalog.item(id) else { continue };
            let (w, d) = item.footprint();
            if (w > 1 || d > 1) && (x % PATCH != 0 || y % PATCH != 0) {
                continue;
            }
            // 70–125 % der Wachstumszeit: meist reif, einige kurz davor
            let share = 0.7 + (h / 7 % 12) as f64 * 0.05;
            let planted_at = now.saturating_sub((item.growth_secs * share) as u64);
            let (x, y) = (x as u8, y as u8);
            if backend.submit(planted_at, Command::Plant { item: id.into(), x, y }).is_ok() && item.needs_feed() {
                let _ = backend.submit(planted_at + 1, Command::Feed { x, y });
            }
        }
    }
}

/// `FARM_DEMO_VILLAGE=1`: Dorfplatz mit Beispielverlauf, ohne Netz (Screenshots). `=members` zeigt die Mitglieder.
pub fn village() -> Option<crate::social::Social> {
    use farm_chat::{Line, LineKind, MemberInfo, Phase};
    use farm_session::village::Person;
    std::env::var_os("FARM_DEMO_VILLAGE")?;
    let now = 1_800_000_000;
    let line = |seq: u64, ago: u64, kind: LineKind, name: &str, text: &str, mine: bool| Line {
        seq,
        at: now - ago,
        kind,
        player: name.to_lowercase(),
        name: name.into(),
        device: String::new(),
        text: text.into(),
        mine,
        cid: String::new(),
        signature: String::new(),
    };
    let person = |name: &str, online: bool| Person { player: name.to_lowercase(), name: name.into(), online, devices: vec![] };
    let member = |name: &str, devices: usize, number: &str, online: bool, me: bool| MemberInfo { player: name.to_lowercase(), name: name.into(), devices, safety_number: number.into(), online, me };
    let snap = crate::social::Snapshot {
        phase: Phase::Ready,
        lines: vec![
            line(0, 3_000, LineKind::System, "", "Du bist im Dorfplatz. Nachrichten sind Ende-zu-Ende verschlüsselt.", false),
            line(4, 2_400, LineKind::Chat, "Frieda", "Moin zusammen! Wer hat noch Saatgut von der Rubinriese übrig?", false),
            line(5, 2_100, LineKind::Chat, "Ida", "Ich! Hab gerade drei Prachtexemplare geerntet.", false),
            line(6, 1_500, LineKind::Notice, "", "Ida hat Level 75 erreicht.", false),
            line(7, 900, LineKind::Chat, "Erna", "Glückwunsch, Ida! Diese Woche ist das Thema der Dorfschau „Leuchtende Nächte“.", true),
            line(8, 120, LineKind::Chat, "Frieda", "Dann kreuze ich heute Abend noch Nachtglanz rein 🌙", false),
        ],
        members: vec![
            member("Erna", 2, "48213 09174 66520 31847", true, true),
            member("Frieda", 1, "70452 18836 92017 44301", true, false),
            member("Ida", 1, "13398 57621 08844 29165", false, false),
        ],
        people: vec![person("Erna", true), person("Frieda", true), person("Ida", false)],
        outbox: vec![],
        accepted: true,
        muted_until: None,
        server_time: now,
        error: None,
        note: None,
    };
    Some(crate::social::Social::fixed(snap))
}

/// Reiter des Dorfplatzes für Screenshots.
pub fn village_members() -> bool {
    std::env::var("FARM_DEMO_VILLAGE").is_ok_and(|v| v == "members")
}

/// `FARM_CHAT_SAY=Text`: Dorfplatz bestätigt den Hinweis und schickt den Text, sobald er bereit ist (Test mit echten Clients).
pub fn chat_say() -> Option<String> {
    std::env::var("FARM_CHAT_SAY").ok().filter(|t| !t.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_size_is_parsed_from_width_x_height() {
        assert_eq!(parse_window("1000x700"), Some((1000, 700)));
        assert_eq!(parse_window(" 1280 X 800 "), Some((1280, 800)));
        assert_eq!(parse_window("1000"), None);
        assert_eq!(parse_window("0x700"), None, "keine leeren Fenster");
        assert_eq!(parse_window("axb"), None);
    }
}
