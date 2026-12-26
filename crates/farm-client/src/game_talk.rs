//! Gespräche im Spiel: Karte öffnen und schließen, Eingaben an `Talk` weitergeben, Anzeige-Daten zusammenstellen.

use farm_folk::brain::TrainInfo;
use farm_folk::talk::{Say, TalkError, Who};
use farm_folk::train::TrainState;

use super::*;
use crate::talk_ui::{self, TalkAction};

/// So lange bleibt die Karte nach „Tschüss“ oder einer angenommenen Bitte noch stehen, damit man die Antwort liest.
const CLOSE_AFTER_SECS: f64 = 1.3;

impl Game {
    fn train_now(&self) -> TrainInfo {
        let layout = self.backend.state().garden.layout;
        self.scenery.train_info(layout).unwrap_or(TrainInfo { state: TrainState::Running })
    }

    /// Öffnet das Gespräch mit einer Figur (ein offenes anderes wird zuerst beendet).
    pub(crate) fn open_talk(&mut self, id: u32) {
        if self.talk_open == Some(id) {
            return;
        }
        self.close_talk();
        let train = self.train_now();
        let (folk, talk) = self.people.parts_mut();
        if talk.open(folk, id, &train) {
            self.talk_open = Some(id);
            self.talk_close_at = None;
        }
    }

    pub(crate) fn close_talk(&mut self) {
        if let Some(id) = self.talk_open.take() {
            let (folk, talk) = self.people.parts_mut();
            talk.close(folk, id);
        }
        self.card_rect = None;
        self.talk_close_at = None;
        self.talk_reset = true;
    }

    /// Zeichnet die Karte (falls ein Gespräch offen ist) und führt ihre Aktionen aus.
    pub(crate) fn talk_frame(&mut self, ui: &mut ui::Ui) {
        if std::mem::take(&mut self.talk_reset) {
            self.talk_ui.reset(ui);
        }
        if !self.talk_demo_done && self.talk_open.is_none() {
            if let Some((role, say)) = demo::talk_request() {
                if let Some(id) = self.people.folk().agents().iter().find(|a| a.role == role && a.is_visible()).map(|a| a.id) {
                    self.talk_demo_done = true;
                    self.open_talk(id);
                    if let Some(text) = say {
                        self.people.set_ai_running(true);
                        self.talk_say(id, Say::Free(text));
                    }
                }
            }
        }
        let Some(id) = self.talk_open else { return };
        let still_there = self.people.talk().is_open(id) && self.people.folk().agent(id).is_some_and(|a| a.is_visible());
        if !still_there || self.talk_close_at.is_some_and(|t| get_time() >= t) {
            self.close_talk();
            return;
        }
        let agent = match self.people.folk().agent(id) {
            Some(a) => a.clone(),
            None => return,
        };
        let top = HUD_H + BAR_H;
        let area = (0.0, top, self.panel_x(), screen_height() - FOOTER_H - top);
        let (actions, rect) = {
            let talk = self.people.talk();
            let ai_note = talk.ai_status().map(|s| format!("KI: {}", s.label()));
            let ai = match talk.ai_status() {
                _ if !self.people.ai_available() => talk_ui::AiMode::Hidden,
                None => talk_ui::AiMode::Offer,
                Some(s) => talk_ui::AiMode::On { ready: s == farm_folk::ollama::AiStatus::Ready },
            };
            let view = talk_ui::View {
                agent: &agent,
                trust: talk.trust(self.people.folk(), id),
                lines: talk.transcript(id),
                thinking: talk.thinking(id),
                pills: talk_ui::pills_for(talk.request_options(self.people.folk(), id)),
                ai,
                ended: talk.ended(id),
                ai_note,
            };
            self.talk_ui.frame(ui, &view, area, get_time() as f32)
        };
        self.card_rect = Some(rect);
        for action in actions {
            match action {
                TalkAction::Close => {
                    self.close_talk();
                    return;
                }
                TalkAction::Say(say) => self.talk_say(id, say),
                TalkAction::Ai(on) => self.people.set_ai_running(on),
            }
        }
        // Antwort auf eine angenommene Bitte: die Figur geht gleich los, die Karte schließt sich von selbst
        let accepted = self.people.talk().transcript(id).last().is_some_and(|l| l.who == Who::Agent && l.action.is_some());
        if accepted && self.talk_close_at.is_none() {
            self.talk_close_at = Some(get_time() + CLOSE_AFTER_SECS);
        }
    }

    fn talk_say(&mut self, id: u32, say: Say) {
        let farewell = say == Say::Farewell;
        let train = self.train_now();
        let (folk, talk) = self.people.parts_mut();
        match talk.say(folk, id, say, &train) {
            Ok(()) => {
                if farewell {
                    self.talk_close_at = Some(get_time() + CLOSE_AFTER_SECS);
                }
            }
            Err(TalkError::Busy) => {}
            Err(TalkError::Ended) => self.talk_close_at = Some(get_time() + CLOSE_AFTER_SECS),
            Err(TalkError::NotOpen) => self.close_talk(),
        }
    }
}
