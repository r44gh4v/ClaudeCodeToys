//! The window's light or dark, which its title bar is drawn in. The page says
//! what was chosen in the app, and "system" hands the window back to the system.

use std::sync::{Mutex, MutexGuard, PoisonError};

use cct_contracts::dto::WindowTheme;
use tauri::Theme;

/// The theme the window is to keep. `None` while it follows the system.
#[derive(Default)]
pub struct KeptTheme(Mutex<Option<Theme>>);

impl KeptTheme {
    /// Takes the page's choice and returns what to set on the window, if
    /// anything: one that already follows the system is left as it is.
    pub fn choose(&self, choice: WindowTheme) -> Option<Option<Theme>> {
        let wanted = match choice {
            WindowTheme::System => None,
            WindowTheme::Light => Some(Theme::Light),
            WindowTheme::Dark => Some(Theme::Dark),
        };
        let before = std::mem::replace(&mut *self.lock(), wanted);
        (before != wanted).then_some(wanted)
    }

    /// The theme to set again once the window has taken on `now`: where the
    /// system's own change reaches the window anyway, it must not undo a choice.
    pub fn restore(&self, now: Theme) -> Option<Theme> {
        self.lock().filter(|kept| *kept != now)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Theme>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_set_on_the_window_and_system_gives_it_back() {
        let kept = KeptTheme::default();
        assert_eq!(kept.choose(WindowTheme::Dark), Some(Some(Theme::Dark)));
        assert_eq!(kept.choose(WindowTheme::Dark), None);
        assert_eq!(kept.choose(WindowTheme::Light), Some(Some(Theme::Light)));
        assert_eq!(kept.choose(WindowTheme::System), Some(None));
    }

    #[test]
    fn a_window_that_follows_the_system_is_left_alone() {
        let kept = KeptTheme::default();
        assert_eq!(kept.choose(WindowTheme::System), None);
        assert_eq!(kept.restore(Theme::Dark), None);
    }

    #[test]
    fn a_change_of_the_system_does_not_undo_a_choice() {
        let kept = KeptTheme::default();
        kept.choose(WindowTheme::Dark);
        assert_eq!(kept.restore(Theme::Light), Some(Theme::Dark));
        assert_eq!(kept.restore(Theme::Dark), None);
        kept.choose(WindowTheme::System);
        assert_eq!(kept.restore(Theme::Light), None);
    }
}
