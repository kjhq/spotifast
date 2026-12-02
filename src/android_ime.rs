//! Typing with Android's on-screen keyboard.
//!
//! GameActivity keeps what the keyboard typed as a text buffer and winit
//! passes none of it on, so egui text fields never hear about it. The phone
//! reads the buffer each frame while a field has focus, and [`events`] turns
//! the change since the last read into the key and text events egui takes
//! from a hardware keyboard.
//!
//! Built on the desktop too, for its tests only.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use egui::{Event, Key, Modifiers};
use std::time::{Duration, Instant};

/// The keyboard's text from before a reset to an empty buffer, which Android
/// applies later on its own thread: reads still showing it, or the keyboard
/// typing on from it, come from the field before.
pub(crate) struct Stale {
    text: String,
    since: Instant,
}

/// The longest a reset is waited for: should a read showing it be missed,
/// typing in the new field that starts like the old text is not held back.
const RESET_WAIT: Duration = Duration::from_millis(500);

impl Stale {
    pub(crate) fn new(text: String, now: Instant) -> Option<Self> {
        (!text.is_empty()).then_some(Self { text, since: now })
    }

    /// Whether `text`, read at `now`, still comes from before the reset.
    /// Text the keyboard went on typing from the old text is followed, so
    /// what comes next is measured from it.
    pub(crate) fn holds(&mut self, text: &str, now: Instant) -> bool {
        if text.is_empty() || now.duration_since(self.since) >= RESET_WAIT {
            return false;
        }
        if text.starts_with(&self.text) {
            self.text = text.to_string();
            return true;
        }
        false
    }
}

/// The events that turn `before` into `after`: Backspace for each character
/// after the part they share, then the new text, with each newline sent as
/// Enter (the keyboard's return key).
pub(crate) fn events(before: &str, after: &str) -> Vec<Event> {
    let shared = before
        .chars()
        .zip(after.chars())
        .take_while(|(old, new)| old == new)
        .count();
    let removed = before.chars().count() - shared;
    let mut events = Vec::new();
    for _ in 0..removed {
        press(&mut events, Key::Backspace);
    }
    let added: String = after.chars().skip(shared).collect();
    for (index, line) in added.split('\n').enumerate() {
        if index > 0 {
            press(&mut events, Key::Enter);
        }
        if !line.is_empty() {
            events.push(Event::Text(line.to_owned()));
        }
    }
    events
}

fn press(events: &mut Vec<Event>, key: Key) {
    for pressed in [true, false] {
        events.push(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_old_fields_text_is_held_back_until_the_reset_lands() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut stale = Stale::new("abc".into(), start).unwrap();
        // Not reset yet, and the keyboard typed on into the old text.
        assert!(stale.holds("abc", at(10)));
        assert!(stale.holds("abcd", at(20)));
        assert!(stale.holds("abcd", at(30)));
        // The reset landed: empty, or the new field's own typing.
        assert!(!stale.holds("", at(40)));
        let mut stale = Stale::new("abc".into(), start).unwrap();
        assert!(!stale.holds("x", at(40)));
        // A reset never seen stops holding typing back after a while.
        let mut stale = Stale::new("abc".into(), start).unwrap();
        assert!(!stale.holds("abcx", at(600)));
        assert!(Stale::new(String::new(), start).is_none());
    }

    use super::*;

    fn keys(events: &[Event]) -> Vec<String> {
        events
            .iter()
            .filter_map(|event| match event {
                Event::Key {
                    key, pressed: true, ..
                } => Some(format!("{key:?}")),
                Event::Text(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn typing_on_sends_the_new_letters() {
        assert_eq!(keys(&events("", "Esc")), ["Esc"]);
        assert_eq!(keys(&events("Esc", "Escap")), ["ap"]);
    }

    #[test]
    fn a_correction_deletes_back_to_the_shared_part_and_retypes() {
        assert_eq!(
            keys(&events("teh", "the ")),
            ["Backspace", "Backspace", "he "]
        );
    }

    #[test]
    fn deleting_sends_backspace() {
        assert_eq!(keys(&events("abc", "ab")), ["Backspace"]);
    }

    #[test]
    fn return_is_enter() {
        assert_eq!(keys(&events("abc", "abc\n")), ["Enter"]);
        assert_eq!(keys(&events("", "a\nb")), ["a", "Enter", "b"]);
    }

    #[test]
    fn letters_beyond_ascii_count_as_one_each() {
        assert_eq!(keys(&events("café", "caf")), ["Backspace"]);
        assert_eq!(keys(&events("", "Beyoncé 🎵")), ["Beyoncé 🎵"]);
    }

    #[test]
    fn no_change_sends_nothing() {
        assert!(events("same", "same").is_empty());
    }
}
