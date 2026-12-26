use std::sync::Arc;

use farm_core::{ActionError, Catalog, Command, Event, GameState};
use farm_session::{GameBackend, LocalBackend, SessionError};

const LAYOUT: usize = 1;

fn catalog() -> Arc<Catalog> {
    Arc::new(Catalog::embedded().unwrap())
}

fn first_free_tile(c: &Catalog) -> (u8, u8) {
    for (y, row) in c.garden_layouts()[LAYOUT].rows().iter().enumerate() {
        if let Some(x) = row.iter().position(|&cell| cell != 0) {
            return (x as u8, y as u8);
        }
    }
    unreachable!()
}

#[test]
fn submit_applies_commands_and_exposes_state() {
    let c = catalog();
    let (x, y) = first_free_tile(&c);
    let mut backend = LocalBackend::in_memory(c, GameState::new(LAYOUT, 100_00));
    let events = backend.submit(0, Command::Plant { item: "wheat".into(), x, y }).unwrap();
    assert!(matches!(events[0], Event::Planted { .. }));
    assert_eq!(backend.state().garden.plots.len(), 1);
}

#[test]
fn rejected_commands_leave_state_untouched() {
    let c = catalog();
    let mut backend = LocalBackend::in_memory(c, GameState::new(LAYOUT, 100_00));
    let before = backend.state().clone();
    let err = backend.submit(0, Command::Harvest { x: 0, y: 0 }).unwrap_err();
    assert_eq!(err, ActionError::NothingThere);
    assert_eq!(backend.state(), &before);
}

#[test]
fn state_is_saved_after_every_command_and_reloaded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("save.json");
    let c = catalog();
    let (x, y) = first_free_tile(&c);

    let mut first = LocalBackend::open(c.clone(), &path, || GameState::new(LAYOUT, 100_00)).unwrap();
    first.submit(5, Command::Plant { item: "wheat".into(), x, y }).unwrap();
    drop(first);

    let second = LocalBackend::open(c, &path, || GameState::new(LAYOUT, 999)).unwrap();
    assert_eq!(second.state().garden.plots.len(), 1);
    assert_eq!(second.state().coins, 100_00 - 3_00 - 5_00, "Weizen und der mit angelegte Acker");
}

#[test]
fn corrupt_save_is_an_error_not_a_silent_reset() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("save.json");
    std::fs::write(&path, "{kaputt").unwrap();
    let result = LocalBackend::open(catalog(), &path, || GameState::new(LAYOUT, 0));
    assert!(matches!(result, Err(SessionError::CorruptSave(_))));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{kaputt", "Datei darf nicht überschrieben werden");
}

#[test]
fn save_from_a_newer_version_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("save.json");
    std::fs::write(&path, r#"{"version":999,"state":null}"#).unwrap();
    let result = LocalBackend::open(catalog(), &path, || GameState::new(LAYOUT, 0));
    assert!(matches!(result, Err(SessionError::UnsupportedVersion(999))));
}

#[test]
fn backend_is_usable_through_the_trait_object() {
    let mut backend: Box<dyn GameBackend> = Box::new(LocalBackend::in_memory(catalog(), GameState::new(LAYOUT, 100_00)));
    assert_eq!(backend.state().coins, 100_00);
    assert!(backend.submit(0, Command::Sell { item: "wheat".into(), quantity: 1 }).is_err());
}

#[test]
fn a_waiting_mill_job_can_be_cancelled_offline() {
    let c = catalog();
    let mut state = GameState::new(LAYOUT, 100_00);
    state.xp_centi = 100_000_00;
    state.inventory.insert("wheat".into(), 4);
    let mut backend = LocalBackend::in_memory(c, state);
    backend.submit(0, Command::MillQueue { recipe: 1 }).unwrap();
    backend.submit(0, Command::MillQueue { recipe: 1 }).unwrap();
    assert_eq!(backend.submit(1, Command::MillCancel { index: 0 }).unwrap_err(), ActionError::MillJobRunning);
    let events = backend.submit(1, Command::MillCancel { index: 1 }).unwrap();
    assert_eq!(events, vec![Event::MillCancelled { recipe: 1 }]);
    assert_eq!(backend.state().mill.queue.len(), 1);
    assert_eq!(backend.state().inventory.get("wheat"), Some(&2), "Zutaten zurück");
}

#[test]
fn mill_cancel_travels_through_the_protocol() {
    use farm_session::protocol::{CommandRequest, ErrorBody, ApiError};
    let json = serde_json::to_string(&CommandRequest { command: Command::MillCancel { index: 2 } }).unwrap();
    let back: CommandRequest = serde_json::from_str(&json).unwrap();
    assert_eq!(back.command, Command::MillCancel { index: 2 });
    let err = serde_json::to_string(&ErrorBody { error: ApiError::Action(ActionError::MillJobRunning) }).unwrap();
    assert_eq!(serde_json::from_str::<ErrorBody>(&err).unwrap().error, ApiError::Action(ActionError::MillJobRunning));
    // ältere Clients schicken nur die bisherigen Varianten; die müssen weiter lesbar bleiben
    let old: CommandRequest = serde_json::from_str(r#"{"command":{"MillQueue":{"recipe":1}}}"#).unwrap();
    assert_eq!(old.command, Command::MillQueue { recipe: 1 });
}
