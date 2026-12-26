//! Die kleinen Leute von Farmeramania: Wegsuche, Zustände, Rollen und der Zug, ganz ohne Grafik.
//! Entscheidungen treffen austauschbare Gehirne (`brain`): regelbasiert oder ein lokales LLM (`llm`).

pub mod agent;
pub mod bond;
pub mod brain;
pub mod dialog;
pub mod folk;
pub mod lines;
pub mod llm;
pub mod names;
pub mod nav;
pub mod ollama;
pub mod rng;
pub mod scripted;
pub mod talk;
pub mod track;
pub mod train;
pub mod world;

pub type Pt = (f32, f32);
