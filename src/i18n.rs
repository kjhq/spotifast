//! Interface text. Spotifast is English only: every message shows its
//! English source, so there are no catalogs to bundle or a language to pick.

pub use fastframe_i18n::{gettext, ngettext, pgettext};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Locale {
    #[default]
    #[value(name = "en", alias = "en-US")]
    English,
}

impl fastframe_i18n::Locale for Locale {
    fn catalog(self) -> Option<&'static dyn fastframe_i18n::Translator> {
        None
    }
}

impl Locale {
    /// The tag this locale is named by on the command line and in
    /// `settings.json`. [`Self::from_tag`] reads each one back.
    pub fn tag(self) -> &'static str {
        "en"
    }

    /// The locale a stored or typed tag names exactly, as [`Self::tag`]
    /// writes it or by one of its command-line aliases.
    pub fn from_tag(tag: &str) -> Option<Self> {
        <Self as clap::ValueEnum>::from_str(tag, true).ok()
    }

    /// The language's name in that language.
    pub fn native_name(self) -> &'static str {
        "English"
    }

    /// The interface language, whatever the operating system reads.
    pub fn from_system() -> Self {
        Self::English
    }

    pub fn liked_song_count(self, count: u32) -> String {
        ngettext(
            self,
            // Translators: Keep {count} exactly as written. It becomes the number of liked songs.
            "Playlist • {count} song",
            "Playlist • {count} songs",
            count,
        )
        .replace("{count}", &count.to_string())
    }

    pub fn song_count(self, count: u32) -> String {
        ngettext(
            self,
            // Translators: Keep {count} exactly as written. It becomes a number of songs.
            "{count} song",
            "{count} songs",
            count,
        )
        .replace("{count}", &count.to_string())
    }

    pub fn playlist_count(self, count: u32) -> String {
        ngettext(
            self,
            // Translators: Keep {count} exactly as written. It becomes a number of playlists.
            "{count} playlist",
            "{count} playlists",
            count,
        )
        .replace("{count}", &count.to_string())
    }

    pub fn folder_playlist_count(self, count: u32) -> String {
        ngettext(
            self,
            // Translators: Keep {count} exactly as written. It becomes the number of playlists a folder holds.
            "Folder • {count} playlist",
            "Folder • {count} playlists",
            count,
        )
        .replace("{count}", &count.to_string())
    }

    pub fn folder_state_label(self, name: &str, collapsed: bool) -> String {
        // Translators: Keep {name} exactly as written. It becomes the folder name.
        let label = if collapsed {
            gettext(self, "{name}, folder, collapsed")
        } else {
            gettext(self, "{name}, folder, expanded")
        };
        label.replace("{name}", name)
    }
}

/// Every bundled language: English alone.
pub const LOCALES: &[Locale] = &[Locale::English];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_shows_its_english_source() {
        assert_eq!(Locale::default(), Locale::English);
        assert_eq!(Locale::from_system(), Locale::English);
        assert_eq!(gettext(Locale::English, "Home"), "Home");
        assert_eq!(pgettext(Locale::English, "lyrics", "Follow"), "Follow");
    }

    #[test]
    fn english_round_trips_through_its_tag() {
        assert_eq!(Locale::from_tag("en"), Some(Locale::English));
        assert_eq!(Locale::from_tag("en-US"), Some(Locale::English));
        assert_eq!(Locale::from_tag("de-DE"), None);
        assert_eq!(
            Locale::from_tag(Locale::English.tag()),
            Some(Locale::English)
        );
    }

    #[test]
    fn counts_and_folder_labels_read_in_english() {
        for (count, expected) in [
            (0, "Playlist • 0 songs"),
            (1, "Playlist • 1 song"),
            (2, "Playlist • 2 songs"),
        ] {
            assert_eq!(Locale::English.liked_song_count(count), expected);
        }
        assert_eq!(Locale::English.song_count(1), "1 song");
        assert_eq!(Locale::English.playlist_count(2), "2 playlists");
        assert_eq!(
            Locale::English.folder_playlist_count(1),
            "Folder • 1 playlist"
        );
        assert_eq!(
            Locale::English.folder_state_label("Road trips", true),
            "Road trips, folder, collapsed"
        );
        assert_eq!(
            Locale::English.folder_state_label("Road trips", false),
            "Road trips, folder, expanded"
        );
    }
}
