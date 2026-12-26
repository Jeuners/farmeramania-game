//! Dorfplatz im Spiel: Fenster öffnen und schließen, Stand des Hintergrund-Threads abholen, Aufträge weitergeben.

use super::*;

impl Game {
    /// Jedes Bild (auch bei geschlossenem Fenster): neuesten Stand holen, Abzeichen berechnen, Fenster zeichnen.
    pub(crate) fn village_frame(&mut self, ui: &mut ui::Ui) {
        let top = HUD_H + BAR_H;
        let area = (0.0, top, self.panel_x(), screen_height() - FOOTER_H - top);
        let Some(social) = self.social.as_mut() else {
            self.village_rect = None;
            return;
        };
        social.poll();
        if std::mem::take(&mut self.village_toggle) {
            self.village.toggle(ui);
        }
        let snap = social.snap.clone();
        if !self.village_demo_said && snap.phase == farm_chat::Phase::Ready {
            if let Some(text) = demo::chat_say() {
                social.request(social::Request::Accept);
                social.request(social::Request::Send(text));
                self.village_demo_said = true;
            }
        }
        self.village_badge = (self.village.unread(&snap), snap.online());
        if !self.village.open {
            self.village_rect = None;
            return;
        }
        let news_on = self.backend.state().settings.village_news;
        let (requests, rect) = self.village.frame(ui, &snap, area, news_on);
        let mut news = None;
        for request in requests {
            match request {
                social::Request::News(on) => news = Some(on),
                other => social.request(other),
            }
        }
        if let Some(on) = news {
            if let Err(e) = self.submit(Command::SetVillageNews { on }) {
                self.say(e.to_string());
            }
        }
        self.village_rect = self.village.open.then_some(rect);
    }

    /// Liegt der Punkt auf dem Dorfplatz-Fenster? (Dann gehören Klick und Mausrad ihm.)
    pub(crate) fn over_village(&self, mx: f32, my: f32) -> bool {
        self.village_rect.is_some_and(|r| modal::inside(r, (mx, my)))
    }
}
