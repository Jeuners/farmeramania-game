//! Farmeramania-Prototyp. Der Client kennt nur die `GameBackend`-Schnittstelle:
//! offline läuft `LocalBackend`, online käme später ein Netzwerk-Backend an dieselbe Stelle.

// Unter Windows kein Konsolenfenster hinter dem Spiel
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ai_config;
mod bar_layout;
mod camera;
mod chat_style;
mod demo;
mod breed_ui;
mod folk_store;
mod helper_run;
mod input_gate;
mod freight_ui;
mod fx;
mod game_draw;
mod garden_bar;
mod game_input;
mod footer_actions;
mod game_talk;
mod game_village;
mod hud;
mod iso;
mod menu;
mod mill_draw;
mod mill_view;
mod mill_scene;
mod mill_ui;
mod mill_window;
mod modal;
mod modal_draw;
mod modal_ui;
mod names;
mod online;
mod pan;
mod platform;
mod radio;
mod orders_ui;
mod pause;
mod particles;
mod people;
mod people_ui;
mod plot_marks;
mod scene;
mod shop;
mod social;
mod seedlab_ui;
mod seedlab_window;
mod shop_draw;
mod shop_grid;
mod stats_ui;
mod talk_ui;
mod tips;
mod ui;
mod updates;
mod varieties;
mod village_ui;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use farm_core::{can_place, garden_price_centi, harvest_xp_centi, zone_price_centi, ActionError, Catalog, Command, Event, GameState, ItemKind, PlotStatus};
use farm_session::{GameBackend, LocalBackend, RemoteBackend};
use macroquad::prelude::*;

use scene::Scenery;
use hud::{FOOTER_H, HUD_H};
use iso::Iso;
use footer_actions::Tool;
use shop::{ShopItem, Tab, TABS};

/// Freiwillige Unterstützung, öffnet nur den Browser.
const SUPPORT_URL: &str = "https://paypal.me/jeuner";
const BAR_H: f32 = 32.0;
/// Reihenfolge, in der neue Gärten angeboten werden (Feld-Gärten zuerst, dann die anderen Typen).
const GARDEN_ORDER: [usize; 14] = [4, 0, 3, 6, 9, 2, 5, 7, 8, 10, 11, 12, 13, 14];
const TILE_W: f32 = 80.0;
const TILE_H: f32 = 40.0;
const TIME_WARP_SECS: u64 = 600;
const MESSAGE_SECS: f64 = 5.0;
const BANNER_SECS: f64 = 3.0;
/// Eine Packung im Markt (Wasser).
const BUY_BATCH: u32 = 10;
/// Drehung der Platte: ein Tastendruck dreht um eine Viertelumdrehung, die Bewegung ist weich.
const ROTATE_STEP: f32 = std::f32::consts::FRAC_PI_2;
const ROTATE_SPEED: f32 = 4.0;
/// Drehung beim Ziehen mit der Maus (Bogenmaß je Pixel).
const DRAG_ROTATE: f32 = 0.008;
const PANEL_W: f32 = 330.0;
const PANEL_HEADER: f32 = 30.0;

fn window_conf() -> Conf {
    let (window_width, window_height) = demo::window_override().unwrap_or((1400, 860));
    Conf { window_title: "Farmeramania".into(), window_width, window_height, high_dpi: true, ..Default::default() }
}

fn unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn save_path() -> PathBuf {
    if let Some(p) = std::env::var_os("FARM_SAVE") {
        return PathBuf::from(p);
    }
    let base = platform::data_dir(platform::current_os(), &|k| std::env::var_os(k));
    let _ = std::fs::create_dir_all(&base);
    base.join("save.json")
}

fn money(centi: u64) -> String {
    hud::format_money(centi)
}

fn describe(event: &Event) -> String {
    let n = shop::display_name;
    match event {
        Event::Planted { item, cost_centi, .. } => format!("{} gepflanzt (-{})", n(item), money(*cost_centi)),
        Event::Harvested { yield_item, yield_count, xp_centi, .. } => {
            format!("geerntet: {yield_count}x {}, +{} XP", names::ware_name(yield_item), money(*xp_centi))
        }
        Event::Sold { item, quantity, coins_centi } => format!("{quantity}x {} verkauft (+{})", names::ware_name(item), money(*coins_centi)),
        Event::LevelUp { level } => format!("Level {level} erreicht!"),
        Event::Removed { item, .. } => format!("{} entfernt", n(item)),
        Event::GardenBought { cost_centi, .. } => format!("Neuer Garten gekauft (-{})", money(*cost_centi)),
        Event::Upgraded { from, to } => format!("{} -> {}", n(from), n(to)),
        Event::Cleaned { dung, .. } => format!("ausgemistet: +{dung} Dünger"),
        Event::Fertilized { item, .. } => format!("{} gedüngt", n(item)),
        Event::GardenSwitched { .. } => "Garten gewechselt".to_string(),
        Event::ZoneUnlocked { zone, cost_centi } => format!("Zone {zone} gekauft (-{})", money(*cost_centi)),
        Event::Fed { item, .. } => format!("{} gefüttert", n(item)),
        Event::Watered { item, .. } => format!("{} gegossen", n(item)),
        Event::GoodsBought { item, quantity, cost_centi } => format!("{quantity}x {} gekauft (-{})", n(item), money(*cost_centi)),
        Event::BreedStarted { parent } => format!("Zucht gestartet: 4x {}", n(parent)),
        Event::BreedFinished { child } => format!("Zucht fertig: {}", n(child)),
        Event::MillQueued { .. } => "Futter in der Mühle eingeplant".to_string(),
        Event::MillFinished { feed, amount } => format!("Mühle fertig: {amount}x {}-Futter", n(feed)),
        Event::MillCancelled { .. } => "Auftrag aus dem Stapel genommen, Zutaten zurück im Lager".to_string(),
        Event::FreightOffered { lines, reward_centi, .. } => {
            let wares: Vec<String> = lines.iter().map(|(id, q)| format!("{q}x {}", names::ware_name(id))).collect();
            format!("Fracht am Bahnhof: {} (+{})", wares.join(", "), money(*reward_centi))
        }
        Event::FreightDelivered { reward_centi, xp_centi } => format!("Geliefert: +{} Münzen, +{} XP", money(*reward_centi), money(*xp_centi)),
        Event::FreightDeclined => "Fracht abgelehnt".to_string(),
        Event::RescueGrant { coins_centi } => format!("Starthilfe: +{} Münzen", money(*coins_centi)),
        Event::Unlocked { level, what } => format!("Neu ab Level {level}: {what}"),
        Event::CrossStarted { gift: true, .. } => "Kreuzung gestartet (die erste ist geschenkt)".to_string(),
        Event::CrossStarted { .. } => "Kreuzung gestartet".to_string(),
        Event::CrossFinished { duplicate: true, refund_centi, .. } => format!("Kreuzung fertig: diese Sorte gibt es schon (+{} zurück)", money(*refund_centi)),
        Event::CrossFinished { new_traits, xp_centi, .. } if !new_traits.is_empty() => {
            let found: Vec<String> = new_traits.iter().map(|k| farm_core::trait_label(k)).collect();
            format!("Neue Sorte! Erstmals: {} (+{} XP)", found.join(", "), money(*xp_centi))
        }
        Event::CrossFinished { xp_centi, .. } => format!("Neue Sorte im Sortenbuch (+{} XP)", money(*xp_centi)),
        Event::VarietyFirstHarvest { xp_centi, .. } => format!("Erste Ernte einer neuen Sorte (+{} XP)", money(*xp_centi)),
        Event::Showpiece { .. } => "Ein Prachtexemplar für die Sortenschau!".to_string(),
        Event::VarietyRenamed { .. } => "Sorte umbenannt".to_string(),
        Event::VarietyDiscarded { .. } => "Sorte aus dem Sortenbuch gestrichen".to_string(),
        Event::VillageNewsSet { on: true } => "Deine Erfolge erscheinen als Dorf-Anzeige".to_string(),
        Event::VillageNewsSet { on: false } => "Deine Erfolge erscheinen nicht mehr als Dorf-Anzeige".to_string(),
        Event::ShowJudged { theme, score, medal, reward_centi, .. } => match medal {
            Some(m) => format!("Sortenschau „{}“: {score} Punkte, {} (+{})", theme.label(), ["Bronze", "Silber", "Gold"][*m as usize], money(*reward_centi)),
            None => format!("Sortenschau „{}“: {score} Punkte, diesmal keine Schleife", theme.label()),
        },
    }
}

struct Game {
    backend: Box<dyn GameBackend>,
    catalog: Arc<Catalog>,
    scenery: Scenery,
    people: people::People,
    /// Gesprächskarte: offene Figur, Eingabezustand, Rechteck (damit Klicks nicht durchs Spielfeld gehen)
    talk_ui: talk_ui::TalkUi,
    talk_open: Option<u32>,
    card_rect: Option<talk_ui::Rect>,
    /// Zeitpunkt, zu dem das Gespräch von selbst endet (nach „Tschüss“ oder einer angenommenen Bitte)
    talk_close_at: Option<f64>,
    talk_reset: bool,
    /// Tastenkürzel gelten nur außerhalb von Gespräch und Texteingabe.
    keys_enabled: bool,
    /// Entwickler-Schalter `FARM_TALK` schon ausgeführt?
    talk_demo_done: bool,
    particles: particles::Particles,
    /// Stand des Zugs im letzten Bild (ein neuer Halt bringt einen Frachtauftrag).
    train_at_station: bool,
    /// Für welches Layout die Ansicht zuletzt eingepasst wurde (None = neu einpassen).
    fitted_layout: Option<usize>,
    /// Zielwinkel der Platte; der aktuelle Winkel (`iso.angle`) bewegt sich weich darauf zu.
    target_angle: f32,
    /// Kamera-Gefühl: weiches Nachziehen, Zoom auf den Mauszeiger, Rütteln bei großen Momenten.
    cam: camera::Camera,
    last_mouse_x: f32,
    /// Läuft gerade ein Verschieben mit der rechten Maustaste?
    pan_drag: Option<pan::PanDrag>,
    reduced_motion: bool,
    iso: Iso,
    shops: Vec<Vec<ShopItem>>,
    tab: usize,
    /// Reiterzellen der Seitenleiste, wie zuletzt gezeichnet (für den Klick)
    tab_cells: Vec<(f32, f32)>,
    shop_scroll: f32,
    selected: Option<String>,
    /// Aktives Werkzeug aus der Fußzeile: der nächste Klick aufs Feld wendet es an.
    tool: Option<Tool>,
    time_offset: u64,
    modal: Option<modal::Modal>,
    breed_pick: usize,
    /// Zustand des Mühlen-Fensters (Wahl, Menge, Blätterstand)
    mill: mill_ui::MillWindow,
    /// Zustand des Saatstuben-Fensters (Reiter, Auswahl, Umbenennen)
    seedlab: seedlab_ui::SeedlabWindow,
    helper: helper_run::HelperRun,
    tips: tips::Tips,
    message: Option<(String, f64)>,
    banner: Option<(String, f64)>,
    /// Platz rechts in der Fußzeile, den das Farmaradio belegt (0 ohne Radio).
    radio_w: f32,
    /// Dorfplatz (nur online): Hintergrund-Abgleich, Fenster, Lage des Fensters, Umschalten im nächsten Bild
    social: Option<social::Social>,
    village: village_ui::VillageUi,
    village_rect: Option<modal::Rect>,
    village_toggle: bool,
    /// (ungelesen, im Dorf) für den Knopf in der Gartenleiste
    village_badge: (usize, usize),
    /// Entwickler-Schalter `FARM_CHAT_SAY` schon ausgeführt?
    village_demo_said: bool,
}

impl Game {
    /// Maßgebliche Zeit: lokale Uhr, online auf die Serveruhr korrigiert, plus Zeitraffer (nur offline).
    fn now(&self) -> u64 {
        let base = i64::try_from(unix_secs()).unwrap_or(0) + self.backend.clock_skew_secs();
        u64::try_from(base).unwrap_or(0) + self.time_offset
    }

    fn say(&mut self, text: String) {
        self.message = Some((text, get_time()));
    }

    fn submit(&mut self, command: Command) -> Result<(), ActionError> {
        self.submit_for(command, None)
    }

    /// `who`: Name der Figur, die statt des Spielers handelt (steht dann in der Meldung), oder `None`.
    fn submit_for(&mut self, command: Command, who: Option<&str>) -> Result<(), ActionError> {
        let burst = match &command {
            Command::Harvest { x, y } => Some((particles::Burst::Sparkle, *x, *y)),
            Command::Plant { x, y, .. } | Command::Clean { x, y } => Some((particles::Burst::Dust, *x, *y)),
            Command::Water { x, y } => Some((particles::Burst::Droplets, *x, *y)),
            Command::Fertilize { x, y } => Some((particles::Burst::Leaves, *x, *y)),
            _ => None,
        };
        let events = self.backend.submit(self.now(), command)?;
        if let Some((kind, x, y)) = burst {
            self.particles.burst(kind, f32::from(x) + 0.5, f32::from(y) + 0.5);
        }
        for event in &events {
            match event {
                Event::LevelUp { level } => {
                    self.banner = Some((format!("LEVEL {level}!"), get_time()));
                    self.cam.shake(); // großer Moment: es rüttelt kurz
                }
                Event::BreedFinished { .. } => {
                    self.banner = Some(("NEUE RASSE!".into(), get_time()));
                    self.cam.shake();
                }
                Event::FreightDelivered { .. } => self.cam.shake(),
                Event::Unlocked { level: farm_core::SEEDLAB_LEVEL, .. } => {
                    self.banner = Some(("SAATSTUBE FREI! (K)".into(), get_time()));
                    self.cam.shake();
                }
                Event::Unlocked { level: 100, .. } => {
                    self.banner = Some(("SAATMEISTER!".into(), get_time()));
                    self.cam.shake();
                }
                Event::CrossFinished { variety: Some(_), .. } => {
                    self.banner = Some(("NEUE SORTE!".into(), get_time()));
                    self.cam.shake();
                }
                Event::ShowJudged { medal: Some(m), .. } => {
                    self.banner = Some((["BRONZE!", "SILBER!", "GOLD!"][usize::from(*m).min(2)].into(), get_time()));
                    self.cam.shake();
                }
                _ => {}
            }
        }
        let headline = events.iter().any(|e| {
            matches!(e, Event::LevelUp { .. } | Event::BreedFinished { .. } | Event::CrossFinished { variety: Some(_), .. } | Event::ShowJudged { medal: Some(_), .. })
        });
        if !headline && mill_ui::stack_done(&events, self.backend.state().mill.queue.is_empty()) {
            self.banner = Some(("STAPEL FERTIG".into(), get_time()));
        }
        self.people.on_events(&events);
        let text = events.iter().map(describe).collect::<Vec<_>>().join(" | ");
        self.say(match who {
            Some(name) => format!("{name} {text}"),
            None => text,
        });
        if let Some(e) = self.backend.take_persist_error() {
            self.say(format!("SPEICHERN FEHLGESCHLAGEN: {e}"));
        }
        Ok(())
    }

    /// Die Liste des aktuellen Reiters; im Garten nicht erlaubte Einträge fehlen.
    fn list(&self) -> Vec<ShopItem> {
        if matches!(TABS[self.tab], Tab::Mill | Tab::Market) {
            return self.shops[self.tab].clone();
        }
        shop::visible_in(&self.shops[self.tab], self.backend.state().garden.layout)
    }

    fn panel_x(&self) -> f32 {
        screen_width() - PANEL_W
    }

}

/// Mausposition; für Screenshots per `FARM_HOVER` überschreibbar.
fn pointer() -> (f32, f32) {
    demo::hover_override().unwrap_or_else(mouse_position)
}

/// Nur das Tier ohne Gehege (Zucht, Lager), Mitte bei (cx, cy).
fn draw_animal_symbol(id: &str, cx: f32, cy: f32, scale: f32) {
    let zoom = 0.62 * scale;
    let iso = Iso::new(TILE_W, TILE_H, (cx, cy - TILE_H / 2.0 * zoom), zoom);
    scene::draw_animal_icon(id, &iso, get_time() as f32);
}

/// Kleines Modell-Symbol (reif dargestellt), Mitte bei (cx, cy), mit Größenfaktor.
fn draw_model_icon_sized(catalog: &Catalog, id: &str, cx: f32, cy: f32, scale: f32) {
    let (kind, (w, h)) = catalog.item(id).map_or((ItemKind::Animal, (1, 1)), |i| (i.kind.clone(), i.footprint()));
    let zoom = 0.36 * scale / (w.max(h) as f32).powf(0.6);
    let (gw, gh) = (w as f32, h as f32);
    let iso = Iso::new(TILE_W, TILE_H, (cx, cy - (gw + gh) / 2.0 * TILE_H / 2.0 * zoom), zoom);
    let model = scene::Model { id, kind: &kind, x: gw / 2.0, y: gh / 2.0, w: w as u8, h: h as u8, status: PlotStatus::Ready, genome: None };
    scene::draw_model(&model, &iso, 0.0);
}

/// Füllt eine Kachel (vier Ecken auf dem Bildschirm, bei Drehung eine gedrehte Raute).
fn fill_cell(q: &[(f32, f32); 4], color: Color) {
    let p = |i: usize| vec2(q[i].0, q[i].1);
    draw_triangle(p(0), p(1), p(2), color);
    draw_triangle(p(0), p(2), p(3), color);
}

fn text(s: &str, x: f32, y: f32, size: f32, color: Color, font: Option<&Font>) {
    draw_text_ex(s, x, y, TextParams { font, font_size: size as u16, color, ..Default::default() });
}

/// Offline: lokaler Spielstand in einer Datei. Ein beschädigter Spielstand wird nie überschrieben.
fn open_local_at(catalog: &Arc<Catalog>, path: &std::path::Path, demo_mode: bool) -> Result<Box<dyn GameBackend>, String> {
    let backend = LocalBackend::open(catalog.clone(), path, || {
        let mut state = GameState::new_game();
        if demo_mode {
            state.coins = 50_000_00;
            state.xp_centi = 100_000_00;
            state.garden.zones = demo::zones_override().unwrap_or(u8::MAX);
            state.garden.layout = demo::layout_override().unwrap_or(state.garden.layout);
            state.xp_centi = demo::xp_override().map_or(state.xp_centi, |xp| xp * 100);
            demo::stock_mill(&mut state);
            demo::stock_seedlab(&mut state);
            demo::stock_feed(&mut state, catalog);
        }
        state
    });
    match backend {
        Ok(b) => Ok(Box::new(b)),
        Err(e) => Err(format!("Spielstand nicht lesbar: {e} (die Datei wurde nicht verändert)")),
    }
}

/// Online: mit gemerktem Token verbinden, sonst unter `name` neu anmelden. Liefert auch den Dorfplatz-Abgleich.
fn try_connect_online(url: &str, name: &str, invite: &str) -> Result<(Box<dyn GameBackend>, Option<social::Social>), String> {
    let login_path = save_path().with_file_name("online.json");
    let known = online::load(&login_path).filter(|s| s.server == url);
    let result = match known {
        Some(saved) => RemoteBackend::connect(url, &saved.token).map(|b| (b, saved.token)),
        None => {
            let name = if name.is_empty() { "Farmer" } else { name };
            RemoteBackend::register(url, name, online::invite_arg(invite)).map(|(token, backend)| {
                if let Err(e) = online::save(&login_path, &online::Saved { server: url.to_string(), token: token.clone() }) {
                    eprintln!("Token konnte nicht gemerkt werden: {e}");
                }
                (backend, token)
            })
        }
    };
    match result {
        Ok((b, token)) => {
            let app_dir = login_path.parent().map_or_else(|| PathBuf::from("."), PathBuf::from);
            let social = (std::env::var("FARM_CHAT").map_or(true, |v| v != "0")).then(|| social::Social::start(url, &token, &app_dir));
            Ok((Box::new(b), social))
        }
        Err(e) => Err(format!("Verbindung zu {url}: {e}")),
    }
}

fn exit_on_error<T>(result: Result<T, String>) -> T {
    result.unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    })
}

/// Baut das Spiel um ein Backend herum (Shop-Listen, Auswahl).
fn build_game(backend: Box<dyn GameBackend>, social: Option<social::Social>, catalog: &Arc<Catalog>, ai: &ai_config::AiChoice, folk_file: PathBuf) -> Result<Game, String> {
    let shops = shop::build(catalog);
    let tips = tips::Tips::new(folk_file.with_file_name("tipps.json"));
    let (people, warning) = people::People::with_ai(ai.clone(), folk_file);
    // Vorauswahl: die erste Saat (nicht der Acker, sonst legt der erste Klick nur einen leeren Acker an)
    let first_seed = demo::select_override().or_else(|| shops[0].iter().find(|i| i.id != farm_core::FIELD_ID).map(|i| i.id.clone()));
    let tab = demo::tab_override().unwrap_or(0).min(TABS.len() - 1);
    Ok(Game {
        backend,
        catalog: catalog.clone(),
        scenery: Scenery::default(),
        people,
        talk_ui: talk_ui::TalkUi::new(),
        talk_open: None,
        card_rect: None,
        talk_close_at: None,
        talk_reset: false,
        keys_enabled: true,
        talk_demo_done: false,
        particles: particles::Particles::new(),
        train_at_station: false,
        fitted_layout: None,
        target_angle: demo::angle_override().unwrap_or(0.0),
        cam: camera::Camera::new((560.0, 201.0), 1.0),
        last_mouse_x: 0.0,
        pan_drag: None,
        reduced_motion: std::env::var_os("FARM_REDUCED_MOTION").is_some(),
        iso: Iso { angle: demo::angle_override().unwrap_or(0.0), ..Iso::new(TILE_W, TILE_H, (560.0, 201.0), 1.0) },
        shops,
        tab,
        tab_cells: Vec::new(),
        shop_scroll: 0.0,
        selected: first_seed,
        tool: None,
        time_offset: 0,
        modal: None,
        breed_pick: 0,
        mill: mill_ui::MillWindow::default(),
        seedlab: seedlab_ui::SeedlabWindow::default(),
        helper: helper_run::HelperRun::new(),
        tips,
        message: warning.map(|w| (w, get_time())),
        banner: None,
        radio_w: 0.0,
        social: social.or_else(demo::village),
        village: village_ui::VillageUi::opened(demo::village().is_some(), if demo::village_members() { village_ui::Tab::Members } else { village_ui::Tab::Chat }),
        village_rect: None,
        village_toggle: false,
        village_badge: (0, 0),
        village_demo_said: false,
    })
}

/// Entwickler-Starts (Spielstand, Server, Demo, Screenshot vorgegeben) überspringen das Menü.
fn starts_directly() -> bool {
    ["FARM_SAVE", "FARM_SERVER", "FARM_DEMO", "FARM_AUTOSHOT"].iter().any(|v| std::env::var_os(v).is_some()) && std::env::var_os("FARM_MENU").is_none()
}

enum Mode {
    Menu,
    Playing(Box<Game>),
}

/// Systemschrift der Plattform; fehlt sie, nutzt macroquad seine Standardschrift.
async fn load_system_font(kind: platform::FontKind) -> Option<Font> {
    let path = platform::first_existing(platform::font_candidates(platform::current_os(), kind))?;
    load_ttf_font(path.to_str()?).await.ok()
}

/// Radio bedienen: Knöpfe, `P` an/aus, `N` weiter, Mausrad über dem Radio = Lautstärke.
fn radio_input(radio: &mut radio::Radio, layout: &radio::Layout, keys: bool) {
    let hit = radio::hit(layout, pointer());
    if is_mouse_button_pressed(MouseButton::Left) {
        match hit {
            Some(radio::Hit::Play | radio::Hit::Body) => radio.toggle(),
            Some(radio::Hit::Prev) => radio.prev(),
            Some(radio::Hit::Next) => radio.next(),
            None => {}
        }
    }
    let wheel = mouse_wheel().1;
    if hit.is_some() && wheel != 0.0 {
        radio.nudge_volume(wheel > 0.0);
    }
    if keys && is_key_pressed(KeyCode::P) {
        radio.toggle();
    }
    if keys && is_key_pressed(KeyCode::N) {
        radio.next();
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    // Alle HTTPS-Verbindungen (Server, Radio, Figuren-KI) mit Post-Quanten-Hybrid zuerst
    farm_session::tls::install();
    let app_dir = save_path().parent().map_or_else(|| PathBuf::from("."), PathBuf::from);
    // Ein importierter Katalog aus dem Datenordner hat Vorrang; sonst der eingebaute Start-Katalog
    let pack_dir = std::env::var_os("FARM_CATALOG_DIR").map_or_else(|| app_dir.join("catalog"), PathBuf::from);
    let loaded = Catalog::load(Some(&pack_dir));
    if let Some(warning) = &loaded.warning {
        eprintln!("{warning}");
    }
    if let farm_core::PackSource::User(dir) = &loaded.source {
        let names = names::load_extra(&dir.join("names_de.tsv"));
        eprintln!("Katalog aus {} geladen ({} Items, {names} zusätzliche Namen)", dir.display(), loaded.catalog.items().len());
    }
    let catalog = Arc::new(loaded.catalog);
    let demo_mode = demo::enabled();
    let font = load_system_font(platform::FontKind::Body).await;
    let mut ui = ui::Ui::new(ui::Fonts {
        display: load_system_font(platform::FontKind::Display).await,
        body: load_system_font(platform::FontKind::Body).await,
        bold: load_system_font(platform::FontKind::Bold).await,
    });
    let mut radio = radio::Radio::new(app_dir.join("radio.json"));
    let known_server = online::load(&app_dir.join("online.json")).map(|s| s.server);
    let ai = ai_config::choice_from_environment(&app_dir.join("ai.json"));
    let mut menu = menu::Menu::new(app_dir.clone(), &catalog, std::env::var("FARM_SERVER").ok().or(known_server));
    // Online-Teil ist optional und standardmäßig aus (`FARM_ONLINE=1` schaltet ihn ein)
    menu.online = online::enabled();
    if !starts_directly() {
        menu.updates.on_start();
    }
    if let Some(screen) = demo::menu_screen() {
        menu.show(screen);
    }

    let mut mode = if starts_directly() {
        let (backend, social) = match std::env::var("FARM_SERVER") {
            Ok(url) => exit_on_error(try_connect_online(&url, &std::env::var("FARM_NAME").unwrap_or_default(), &std::env::var("FARM_INVITE").unwrap_or_default())),
            Err(_) => (exit_on_error(open_local_at(&catalog, &save_path(), demo_mode)), None),
        };
        let folk_file = if std::env::var_os("FARM_SERVER").is_some() { app_dir.join("online.folk.json") } else { folk_store::path_for(&save_path()) };
        let mut game = exit_on_error(build_game(backend, social, &catalog, &ai, folk_file));
        if demo_mode {
            demo::populate(game.backend.as_mut(), &game.catalog, unix_secs());
            demo::queue_mill_stack(game.backend.as_mut(), unix_secs());
        }
        if std::env::var_os("FARM_FREIGHT").is_some() {
            let _ = game.submit(Command::FreightRequest);
        }
        game.modal = demo::modal_override();
        demo::seedlab_window(&mut game.seedlab, game.backend.state());
        if std::env::var_os("FARM_HELPER").is_some() {
            game.toggle_helper();
        }
        Mode::Playing(Box::new(game))
    } else {
        Mode::Menu
    };

    let mut frames = 0u32;
    let mut fx = exit_on_error(fx::PostFx::new());
    let mut paused = std::env::var_os("FARM_PAUSE").is_some();
    // Tageslauf mit Nacht oder fester Tag (F3); `FARM_DAYCYCLE=0` startet mit festem Tag
    let mut day_cycle = std::env::var("FARM_DAYCYCLE").map_or(true, |v| v != "0");
    // `FARM_BENCH=<bilder>` misst die Rechenzeit je Bild und beendet sich (Entwickler)
    let bench: Option<usize> = std::env::var("FARM_BENCH").ok().and_then(|v| v.parse().ok());
    let mut bench_ms: Vec<f64> = Vec::new();
    loop {
        let frame_start = std::time::Instant::now();
        if is_key_pressed(KeyCode::F3) {
            day_cycle = !day_cycle;
        }
        scene::light::set(if day_cycle || demo::hour_override().is_some() { scene::light::Lighting::at(scene::light::game_hour(get_time(), demo::hour_override())) } else { scene::light::Lighting::fixed_day() });
        let mut next_mode: Option<Mode> = None;
        match &mut mode {
            Mode::Playing(game) => {
                clear_background(Color::new(0.10, 0.18, 0.12, 1.0));
                // Beim Tippen oder mit offenem Gespräch gelten keine Tastenkürzel (sonst verkauft „s“ das Lager)
                let typing_before = game.talk_ui.typing(&ui) || game.seedlab.renaming.is_some() || game.village.typing(&ui);
                game.keys_enabled = input_gate::gate(game.talk_open.is_some(), typing_before).keys_allowed();
                let radio_box = radio::layout(screen_width(), screen_height());
                game.radio_w = if radio.enabled() && !demo::clean_shot() { radio::WIDGET_W + 2.0 * ui::S8 } else { 0.0 };
                // Klick oder Mausrad auf dem Radio gehören nur dem Radio (sonst zoomt bzw. klickt es ins Spielfeld)
                let over_radio = game.radio_w > 0.0 && radio::hit(&radio_box, pointer()).is_some() && (is_mouse_button_pressed(MouseButton::Left) || mouse_wheel().1 != 0.0);
                if !paused && game.radio_w > 0.0 {
                    radio_input(&mut radio, &radio_box, game.keys_enabled);
                }
                if !paused && !over_radio {
                    game.handle_input();
                    if is_mouse_button_pressed(MouseButton::Left) {
                        let (mx, my) = pointer();
                        game.click_footer(mx, my, hud::Fonts { body: font.as_ref(), bold: ui.fonts.bold.as_ref() });
                    }
                    game.tick_helper(get_frame_time());
                    game.tick_folk_work();
                }
                if is_key_pressed(KeyCode::F2) {
                    fx.toggle();
                }
                fx.begin();
                clear_background(Color::new(0.10, 0.18, 0.12, 1.0));
                game.draw_garden(font.as_ref());
                let params = fx::FxParams::standard(screen_dpi_scale(), game.reduced_motion);
                let light = scene::light::current();
                let glows = scene::light::take_glows();
                let mut graded = params.with_light(light.tint, light.exposure, light.night);
                if scene::theme_for(game.backend.state().garden.layout) == scene::Theme::Winter {
                    graded = graded.for_snow(light.night);
                }
                fx.end(&graded, get_time() as f32, &glows);
                if !fx.enabled {
                    glows.iter().for_each(|g| fx::draw_glow(g, 0.55)); // ohne Nachbearbeitung: Lichter direkt aufs Bild
                }
                let clean = demo::clean_shot();
                if !clean {
                    game.draw_shop(font.as_ref(), ui.fonts.bold.as_ref());
                    game.draw_garden_bar(hud::Fonts { body: font.as_ref(), bold: ui.fonts.bold.as_ref() });
                    game.draw_freight(font.as_ref(), ui.fonts.bold.as_ref());
                    game.draw_tooltip(font.as_ref());
                    game.draw_hud(font.as_ref(), ui.fonts.bold.as_ref());
                    game.draw_tip(hud::Fonts { body: font.as_ref(), bold: ui.fonts.bold.as_ref() });
                    if game.radio_w > 0.0 {
                        radio::draw(&radio, &radio_box, hud::Fonts { body: font.as_ref(), bold: ui.fonts.bold.as_ref() }, pointer(), get_time() as f32);
                    }
                    game.draw_modal(font.as_ref(), ui.fonts.bold.as_ref());
                }
                if !paused && !clean {
                    ui.begin(pointer());
                    game.talk_frame(&mut ui);
                    game.village_frame(&mut ui);
                    ui.end();
                }
                if paused {
                    ui.begin(pointer());
                    let action = pause::frame(&mut ui, "Esc: weiterspielen");
                    ui.end();
                    match action {
                        pause::PauseAction::None => {}
                        pause::PauseAction::Resume => paused = false,
                        pause::PauseAction::MainMenu => {
                            paused = false;
                            game.close_talk();
                            game.people.flush();
                            menu.refresh(&catalog);
                            next_mode = Some(Mode::Menu);
                        }
                        pause::PauseAction::Quit => {
                            game.people.flush();
                            std::process::exit(0)
                        }
                    }
                }
                // Esc: beim Tippen hat das Textfeld es schon verbraucht; sonst zuerst das Gespräch schließen, dann Pause
                if is_key_pressed(KeyCode::Escape) && !typing_before {
                    if paused {
                        paused = false;
                    } else if game.modal.is_some() {
                        game.modal = None;
                    } else if game.village.open {
                        game.village_toggle = true;
                    } else if game.tool.take().is_some() {
                    } else {
                        match input_gate::esc_action(game.talk_open.is_some()) {
                            input_gate::EscAction::CloseCard => game.close_talk(),
                            input_gate::EscAction::TogglePause => paused = true,
                        }
                    }
                }
            }
            Mode::Menu => {
                ui.begin(pointer());
                let action = menu.frame(&mut ui, &catalog, get_time() as f32);
                ui.end();
                match action {
                    menu::Action::None => {}
                    menu::Action::Quit => std::process::exit(0),
                    menu::Action::Support => {
                        if let Err(e) = platform::open_url(SUPPORT_URL) {
                            menu.error = Some(e);
                        }
                    }
                    menu::Action::Restart(program) => match farm_update::install::start(&program) {
                        Ok(()) => std::process::exit(0),
                        Err(e) => menu.error = Some(e),
                    },
                    menu::Action::Play(path) => match open_local_at(&catalog, &path, false).and_then(|b| build_game(b, None, &catalog, &ai, folk_store::path_for(&path))) {
                        Ok(game) => next_mode = Some(Mode::Playing(Box::new(game))),
                        Err(e) => {
                            menu.error = Some(e);
                            menu.show(if menu.online { menu::Screen::Online } else { menu::Screen::Main });
                        }
                    },
                    menu::Action::Online { url, name, invite } => match try_connect_online(&url, &name, &invite).and_then(|(b, social)| build_game(b, social, &catalog, &ai, app_dir.join("online.folk.json"))) {
                        Ok(game) => next_mode = Some(Mode::Playing(Box::new(game))),
                        Err(e) => menu.error = Some(e),
                    },
                }
            }
        }
        if let Some(m) = next_mode {
            mode = m;
        }
        frames += 1;
        if let Some(dir) = demo::record_dir() {
            let warm = demo::autoshot_frames();
            if frames > warm {
                let n = frames - warm - 1;
                if n == 0 {
                    let _ = std::fs::create_dir_all(&dir);
                }
                get_screen_data().export_png(&dir.join(format!("frame_{n:04}.png")).to_string_lossy());
                if n + 1 >= demo::record_frames() {
                    std::process::exit(0);
                }
            }
            demo::set_record_frame(frames + 1);
        } else if frames == demo::autoshot_frames() {
            if let Some(path) = demo::autoshot_path() {
                get_screen_data().export_png(&path);
                std::process::exit(0);
            }
        }
        if let Some(n) = bench {
            let cpu = frame_start.elapsed().as_secs_f64() * 1000.0;
            bench_ms.push(cpu);
            if bench_ms.len() >= n {
                bench_ms.sort_by(f64::total_cmp);
                let at = |q: f64| bench_ms[((bench_ms.len() - 1) as f64 * q) as usize];
                println!("Bildzeit (CPU) Median {:.2} ms, 95 % {:.2} ms, längstes {:.2} ms, {} Bilder", at(0.5), at(0.95), at(1.0), bench_ms.len());
                std::process::exit(0);
            }
        }
        next_frame().await;
    }
}
