//! Welche Eingaben im Garten gerade gelten. Während der Spieler tippt oder ein Gespräch offen ist, dürfen Tastenkürzel
//! (S = alles verkaufen, H = alles ernten, …) nichts auslösen; Esc schließt zuerst das Gespräch.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// alles wie gewohnt
    Full,
    /// Gespräch offen, aber nicht getippt: nur Maus (Kürzel gesperrt)
    MouseOnly,
    /// Spieler tippt: keine Kürzel, kein Verschieben per Tastatur
    Typing,
}

pub fn gate(card_open: bool, typing: bool) -> Gate {
    if typing {
        Gate::Typing
    } else if card_open {
        Gate::MouseOnly
    } else {
        Gate::Full
    }
}

impl Gate {
    pub fn keys_allowed(self) -> bool {
        self == Gate::Full
    }
}

/// Was Esc gerade bewirkt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscAction {
    CloseCard,
    TogglePause,
}

pub fn esc_action(card_open: bool) -> EscAction {
    if card_open { EscAction::CloseCard } else { EscAction::TogglePause }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_blocks_every_shortcut_even_without_a_card_state() {
        assert_eq!(gate(true, true), Gate::Typing);
        assert_eq!(gate(false, true), Gate::Typing);
        assert!(!Gate::Typing.keys_allowed());
    }

    #[test]
    fn an_open_card_blocks_shortcuts_but_not_the_mouse() {
        assert_eq!(gate(true, false), Gate::MouseOnly);
        assert!(!Gate::MouseOnly.keys_allowed());
    }

    #[test]
    fn without_a_card_everything_works_as_before() {
        assert_eq!(gate(false, false), Gate::Full);
        assert!(Gate::Full.keys_allowed());
    }

    #[test]
    fn escape_closes_the_card_first_and_only_then_pauses() {
        assert_eq!(esc_action(true), EscAction::CloseCard);
        assert_eq!(esc_action(false), EscAction::TogglePause);
    }
}
