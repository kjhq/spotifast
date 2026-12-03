//! Android's media controls: the lock screen, the notification shade,
//! headset and Bluetooth buttons, and the volume keys while another device
//! plays.
//!
//! `PlaybackService` (Java) owns a `MediaSession`; this side tells it what is
//! playing and takes its commands back. It offers the same calls as
//! `fastframe_now_playing::NowPlaying`, which has no Android backend, so the
//! app drives both the same way.
//!
//! Audio focus is the service's job too: it asks for focus only while this
//! phone plays, and turns a call, another app's music or unplugged headphones
//! into [`Command::Pause`].
//!
//! Built on the desktop too, for its tests only.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fastframe_now_playing::{App, Command, Playback, State};
#[cfg(target_os = "android")]
use jni::{JavaVM, jni_sig, jni_str, objects::JValue};

type Wake = Arc<dyn Fn() + Send + Sync>;

/// What the session's callbacks send, waiting for the next frame. Filled from
/// Java's main thread, read on the UI thread.
static INBOX: Mutex<Inbox> = Mutex::new(Inbox {
    commands: Vec::new(),
    track_id: String::new(),
    wake: None,
});

struct Inbox {
    commands: Vec<Command>,
    /// The track last published, which a seek bar drag refers to.
    track_id: String,
    wake: Option<Wake>,
}

fn inbox() -> std::sync::MutexGuard<'static, Inbox> {
    INBOX
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A published position more than this far from where playback should be
/// by now counts as a seek and is sent again; Android moves the seek bar
/// along by itself in between.
const DRIFT: Duration = Duration::from_millis(1500);

/// How long a failed send waits before the next try, so a broken bridge
/// logs once every few seconds rather than every frame.
const RETRY: Duration = Duration::from_secs(5);

// Command codes shared with PlaybackService.java.
const PLAY: i32 = 1;
const PAUSE: i32 = 2;
const STOP: i32 = 3;
const NEXT: i32 = 4;
const PREVIOUS: i32 = 5;
const SEEK_TO: i32 = 6;
const SET_VOLUME: i32 = 7;

/// The controls, for as long as the app keeps this.
pub(crate) struct NowPlaying {
    /// Whether this phone is the device playing. The session asks for audio
    /// focus only then; for another device it hands the volume keys over.
    local: bool,
    /// Whether the device playing elsewhere takes volume changes.
    remote_volume: bool,
    sent: Option<Sent>,
    /// When sending last failed; the next try waits [`RETRY`].
    failed_at: Option<Instant>,
}

/// What was last sent, and when.
#[derive(Clone, Debug, PartialEq)]
struct Sent {
    message: Message,
    at: Instant,
}

/// The session's state as `PlaybackService.publish` takes it.
#[derive(Clone, Debug, PartialEq)]
struct Message {
    id: String,
    title: String,
    artist: String,
    album: String,
    duration_ms: i64,
    position_ms: i64,
    playback: i32,
    art_file: String,
    local: bool,
    /// From 0 to 100, or -1 when the volume keys should stay with the phone.
    volume: i32,
}

impl Message {
    fn from_state(state: &State, local: bool, remote_volume: bool) -> Self {
        let track = state.track.as_ref();
        let millis = |duration: Duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX);
        Self {
            id: track.map(|track| track.id.clone()).unwrap_or_default(),
            title: track.map(|track| track.title.clone()).unwrap_or_default(),
            artist: track
                .map(|track| track.artists.join(", "))
                .unwrap_or_default(),
            album: track.map(|track| track.album.clone()).unwrap_or_default(),
            duration_ms: track.and_then(|track| track.duration).map_or(-1, millis),
            position_ms: millis(state.position),
            playback: match (track.is_some(), state.playback) {
                (false, _) | (_, Playback::Stopped) => 0,
                (true, Playback::Playing) => 1,
                (true, Playback::Paused) => 2,
            },
            art_file: track
                .and_then(|track| track.art_file.as_ref())
                .map(|file| file.to_string_lossy().into_owned())
                .unwrap_or_default(),
            local,
            volume: match state.volume {
                Some(volume) if !local && remote_volume => (volume * 100.0).round() as i32,
                _ => -1,
            },
        }
    }

    /// Whether this differs from `sent` in more than the position playing
    /// moves along anyway.
    fn differs(&self, sent: &Sent, now: Instant) -> bool {
        let same_but_position = Self {
            position_ms: sent.message.position_ms,
            ..self.clone()
        } == sent.message;
        if !same_but_position {
            return true;
        }
        let expected = if sent.message.playback == 1 {
            let elapsed =
                i64::try_from(now.duration_since(sent.at).as_millis()).unwrap_or(i64::MAX);
            sent.message.position_ms.saturating_add(elapsed)
        } else {
            sent.message.position_ms
        };
        Duration::from_millis(self.position_ms.abs_diff(expected)) > DRIFT
    }
}

impl NowPlaying {
    /// Starts taking the session's commands. `wake` is called, from Java's
    /// main thread, when one arrives.
    pub(crate) fn start(_app: App, wake: impl Fn() + Send + Sync + 'static) -> Self {
        inbox().wake = Some(Arc::new(wake));
        Self {
            local: false,
            remote_volume: false,
            sent: None,
            failed_at: None,
        }
    }

    /// The commands that arrived since the last call, oldest first.
    pub(crate) fn commands(&self) -> Vec<Command> {
        std::mem::take(&mut inbox().commands)
    }

    /// Where the music plays: this phone, or another device (whose volume
    /// Spotify may let us set).
    pub(crate) fn set_route(&mut self, local: bool, remote_volume: bool) {
        self.local = local;
        self.remote_volume = remote_volume;
    }

    /// Shows `state`. Cheap to call every frame: only a change, or a jump in
    /// the position, reaches Java.
    pub(crate) fn update(&mut self, state: State) {
        let now = Instant::now();
        let message = Message::from_state(&state, self.local, self.remote_volume);
        if self
            .sent
            .as_ref()
            .is_some_and(|sent| !message.differs(sent, now))
        {
            return;
        }
        if self
            .failed_at
            .is_some_and(|at| now.duration_since(at) < RETRY)
        {
            return;
        }
        inbox().track_id.clone_from(&message.id);
        match publish(&message) {
            Ok(()) => {
                self.sent = Some(Sent { message, at: now });
                self.failed_at = None;
            }
            Err(error) => {
                log::warn!("media controls: {error}");
                self.failed_at = Some(now);
            }
        }
    }

    /// Playback jumped to `position`. The next update sends it.
    pub(crate) fn seeked(&self, _position: Duration) {}
}

/// Desktop test builds have no Java to call.
#[cfg(not(target_os = "android"))]
fn publish(_message: &Message) -> Result<(), String> {
    Ok(())
}

/// Calls `PlaybackService.publish` with `message`.
#[cfg(target_os = "android")]
fn publish(message: &Message) -> jni::errors::Result<()> {
    JavaVM::singleton()?.attach_current_thread(|env| {
        // The UI thread is android_main, whose context class loader
        // android-activity set to the app's, so app classes load here.
        // Class.forName takes the binary name, with dots.
        let service = env.load_class(jni_str!("dev.kjhq.spotifast.PlaybackService"))?;
        let id = env.new_string(&message.id)?;
        let title = env.new_string(&message.title)?;
        let artist = env.new_string(&message.artist)?;
        let album = env.new_string(&message.album)?;
        let art_file = env.new_string(&message.art_file)?;
        env.call_static_method(
            &service,
            jni_str!("publish"),
            jni_sig!(
                (
                    java.lang.String,
                    java.lang.String,
                    java.lang.String,
                    java.lang.String,
                    long,
                    long,
                    int,
                    java.lang.String,
                    boolean,
                    int,
                ) -> void
            ),
            &[
                (&id).into(),
                (&title).into(),
                (&artist).into(),
                (&album).into(),
                JValue::Long(message.duration_ms),
                JValue::Long(message.position_ms),
                JValue::Int(message.playback),
                (&art_file).into(),
                JValue::Bool(message.local),
                JValue::Int(message.volume),
            ],
        )?;
        Ok(())
    })
}

/// The command a session callback's `code` and `arg` stand for.
fn command(code: i32, arg: i64, track_id: &str) -> Option<Command> {
    Some(match code {
        PLAY => Command::Play,
        PAUSE => Command::Pause,
        STOP => Command::Stop,
        NEXT => Command::Next,
        PREVIOUS => Command::Previous,
        SEEK_TO => Command::SetPosition {
            track_id: track_id.to_owned(),
            position: Duration::from_millis(u64::try_from(arg).ok()?),
        },
        SET_VOLUME => Command::SetVolume((arg.clamp(0, 100) as f64) / 100.0),
        _ => return None,
    })
}

/// `PlaybackService.nativeCommand(int, long)`: the lock screen, notification,
/// a headset, a call or unplugged headphones asked for something.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_kjhq_spotifast_PlaybackService_nativeCommand(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
    code: jni::sys::jint,
    arg: jni::sys::jlong,
) {
    let wake = {
        let mut inbox = inbox();
        let Some(command) = command(code, arg, &inbox.track_id) else {
            return;
        };
        inbox.commands.push(command);
        inbox.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
    // A hidden app draws no frames to read the inbox in: wake its loop.
    crate::android::wake_hidden();
}

#[cfg(test)]
mod tests {
    use super::*;
    use fastframe_now_playing::Track;

    fn playing(position_ms: u64) -> State {
        State {
            playback: Playback::Playing,
            track: Some(Track {
                id: "spotify:track:1".into(),
                title: "Escaping Gravity".into(),
                artists: vec!["A".into(), "B".into()],
                duration: Some(Duration::from_secs(200)),
                ..Track::default()
            }),
            position: Duration::from_millis(position_ms),
            volume: Some(0.4),
            ..State::default()
        }
    }

    #[test]
    fn artists_are_joined_and_volume_stays_with_the_phone_when_local() {
        let message = Message::from_state(&playing(0), true, true);
        assert_eq!(message.artist, "A, B");
        assert_eq!(message.playback, 1);
        assert_eq!(message.volume, -1);
    }

    #[test]
    fn a_remote_device_gets_the_volume_keys_only_when_it_takes_volume() {
        assert_eq!(Message::from_state(&playing(0), false, true).volume, 40);
        assert_eq!(Message::from_state(&playing(0), false, false).volume, -1);
    }

    #[test]
    fn no_track_reads_as_stopped() {
        let state = State {
            playback: Playback::Playing,
            ..State::default()
        };
        assert_eq!(Message::from_state(&state, true, false).playback, 0);
    }

    #[test]
    fn playing_along_is_not_resent_but_a_seek_is() {
        let at = Instant::now();
        let sent = Sent {
            message: Message::from_state(&playing(10_000), true, false),
            at,
        };
        let later = at + Duration::from_secs(5);
        let along = Message::from_state(&playing(15_000), true, false);
        assert!(!along.differs(&sent, later));
        let jumped = Message::from_state(&playing(60_000), true, false);
        assert!(jumped.differs(&sent, later));
    }

    #[test]
    fn a_pause_is_resent() {
        let sent = Sent {
            message: Message::from_state(&playing(10_000), true, false),
            at: Instant::now(),
        };
        let mut paused = playing(10_000);
        paused.playback = Playback::Paused;
        assert!(Message::from_state(&paused, true, false).differs(&sent, sent.at));
    }

    #[test]
    fn codes_map_to_commands() {
        assert_eq!(command(PLAY, 0, ""), Some(Command::Play));
        assert_eq!(
            command(SEEK_TO, 42_000, "spotify:track:1"),
            Some(Command::SetPosition {
                track_id: "spotify:track:1".into(),
                position: Duration::from_secs(42),
            })
        );
        assert_eq!(command(SEEK_TO, -1, "x"), None);
        assert_eq!(command(SET_VOLUME, 150, ""), Some(Command::SetVolume(1.0)));
        assert_eq!(command(99, 0, ""), None);
    }
}
