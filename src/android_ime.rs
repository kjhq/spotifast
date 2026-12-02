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
