//! Die Fußzeile ist bedienbar: Klick auf einen Eintrag wirkt wie die Taste. Werkzeuge (Upgrade, Ausmisten,
//! Düngen, Gießen, Entfernen) bleiben aktiv, bis man sie erneut wählt oder `Esc` drückt.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Upgrade,
    Clean,
    Fertilize,
    Water,
    Remove,
}

impl Tool {
    pub fn key(self) -> &'static str {
        match self {
            Tool::Upgrade => "U",
            Tool::Clean => "C",
            Tool::Fertilize => "F",
            Tool::Water => "G",
            Tool::Remove => "X",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "U" => Tool::Upgrade,
            "C" => Tool::Clean,
            "F" => Tool::Fertilize,
            "G" => Tool::Water,
            "X" => Tool::Remove,
            _ => return None,
        })
    }

    pub fn command(self, x: u8, y: u8) -> Command {
        match self {
            Tool::Upgrade => Command::Upgrade { x, y },
            Tool::Clean => Command::Clean { x, y },
            Tool::Fertilize => Command::Fertilize { x, y },
            Tool::Water => Command::Water { x, y },
            Tool::Remove => Command::Remove { x, y },
        }
    }

    fn label(self) -> &'static str {
        match self {
            Tool::Upgrade => "Upgrade",
            Tool::Clean => "Ausmisten",
            Tool::Fertilize => "Düngen",
            Tool::Water => "Gießen",
            Tool::Remove => "Entfernen",
        }
    }
}

impl Game {
    /// Klick in die Fußzeile; `true`, wenn er einen Eintrag getroffen hat.
    pub(crate) fn click_footer(&mut self, mx: f32, my: f32, fonts: hud::Fonts) -> bool {
        let Some(index) = hud::footer_hit(fonts, screen_width() - self.radio_w, (mx, my)) else { return false };
        let key = hud::KEYS[index].0;
        if let Some(tool) = Tool::from_key(key) {
            self.tool = if self.tool == Some(tool) { None } else { Some(tool) };
            if let Some(t) = self.tool {
                self.say(format!("{}: auf ein Feld klicken (Esc beendet)", t.label()));
            }
            return true;
        }
        match key {
            "H" => self.harvest_all(),
            "V" => self.sow_all_fields(),
            "S" => self.sell_everything(),
            "R" => {
                self.fitted_layout = None;
                self.target_angle = 0.0;
            }
            "T" => self.warp_time(false),
            "M" => self.open_modal(modal::Modal::Mill),
            _ => {}
        }
        true
    }

    /// Wendet das aktive Werkzeug auf die Kachel an.
    pub(crate) fn apply_tool(&mut self, tool: Tool, x: u8, y: u8) {
        if let Err(e) = self.submit(tool.command(x, y)) {
            self.say(e.to_string());
        }
    }
}
