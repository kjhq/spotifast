//! The Android app: GameActivity loads `libspotifast.so` and calls
//! [`android_main`], which runs the same [`App`] the desktop window does.
//!
//! The desktop-only parts stay off: no tray, no single-instance channel, no
//! start at login, no self-update relaunch. Folders live in the app's private
//! storage, which only this app can read.

use crate::{app, backend, paths, settings};
use winit::platform::android::activity::AndroidApp;

/// Called by GameActivity on its own thread once the activity is created.
#[unsafe(no_mangle)]
fn android_main(android: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("spotifast"),
    );
    log_panics();
    use_system_certificates();
    if let Err(error) = run(android) {
        log::error!("Spotifast stopped: {error}");
    }
}

/// librespot finds TLS roots through rustls-native-certs, which looks in the
/// Linux certificate paths. Android keeps its trusted CAs elsewhere: the
/// updatable Conscrypt module (Android 14+), else the system image.
fn use_system_certificates() {
    if std::env::var_os("SSL_CERT_DIR").is_some() {
        return;
    }
    let dir = [
        "/apex/com.android.conscrypt/cacerts",
        "/system/etc/security/cacerts",
    ]
    .into_iter()
    .find(|dir| std::path::Path::new(dir).is_dir());
    if let Some(dir) = dir {
        // SAFETY: runs first in android_main, before this library starts any
        // thread that could read the environment.
        unsafe { std::env::set_var("SSL_CERT_DIR", dir) };
    }
}

fn run(android: AndroidApp) -> eframe::Result<()> {
    let dirs = dirs(&android);
    // A test build (the `demo` feature) opens on the sample data when a
    // `demo` file sits in the app's private storage, so an emulator can walk
    // every screen without an account:
    // `adb shell run-as dev.kjhq.spotifast touch files/demo`.
    #[cfg(feature = "demo")]
    let demo = android
        .internal_data_path()
        .is_some_and(|base| base.join("demo").exists());
    #[cfg(not(feature = "demo"))]
    let demo = false;
    if let Err(error) = dirs.ensure() {
        log::warn!("unable to create the application directories: {error}");
    }
    let waker = backend::Waker::default();
    let settings = settings::Settings::load(&dirs.settings_file());
    let options = app::AppOptions {
        restore_sign_in: !demo,
        media_controls: false,
        tray: false,
        autostart: false,
    };
    let mut app = app::App::new(&waker, dirs, settings, options);
    app.load_custom_themes(&waker);
    #[cfg(feature = "demo")]
    if demo {
        crate::demo::populate(&mut app);
        crate::demo::fill_pages(&mut app);
        // Search opens on its tiles, as on a fresh install, not on the
        // search the desktop screenshots start from.
        app.search.query.clear();
        app.search.committed.clear();
        app.search.results = crate::model::Loadable::NotLoaded;
    }
    let keyboard = android.clone();
    let native = eframe::NativeOptions {
        android_app: Some(android),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Spotifast",
        native,
        Box::new(move |cc| {
            app.attach(&cc.egui_ctx);
            Ok(Box::new(Phone {
                app,
                android: keyboard,
                typed: None,
                keyboard_for: None,
                password: false,
                reset: None,
                touch_primed: false,
                keyboard_seen: false,
                keyboard_settle: 0,
                font_read: None,
                bar_colour: None,
                navigation_colour: None,
            }))
        }),
    )
}

/// Config, state and cache in the app's private storage.
fn dirs(android: &AndroidApp) -> paths::AppDirs {
    let base = android
        .internal_data_path()
        .unwrap_or_else(|| std::path::PathBuf::from("/data/local/tmp/spotifast"));
    paths::AppDirs {
        config: base.join("config"),
        state: base.join("state"),
        cache: base.join("cache"),
    }
}

/// A panic's message in logcat, where `adb logcat` finds it.
fn log_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        previous(info);
    }));
}

/// Puts the app behind the home screen, as back does at the first page of a
/// music player: the activity and the music keep running.
fn leave_to_background() {
    use jni::{JavaVM, jni_sig, jni_str};
    let result = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| {
            let activity = env.load_class(jni_str!("dev.kjhq.spotifast.MainActivity"))?;
            env.call_static_method(
                &activity,
                jni_str!("toBackground"),
                jni_sig!(() -> void),
                &[],
            )?;
            Ok(())
        })
    });
    if let Err(error) = result {
        log::warn!("unable to leave the screen: {error}");
    }
}

/// Colours the status bar as the top of the screen below it.
fn set_status_bar_colour(colour: egui::Color32) {
    set_bar_colour(jni::jni_str!("setStatusBarColour"), colour);
}

/// Colours the navigation bar as the foot of the page above it.
fn set_navigation_bar_colour(colour: egui::Color32) {
    set_bar_colour(jni::jni_str!("setNavigationBarColour"), colour);
}

fn set_bar_colour(method: &jni::strings::JNIStr, colour: egui::Color32) {
    use jni::{JavaVM, jni_sig, jni_str};
    let [red, green, blue, _] = colour.to_array();
    let argb = i32::from_be_bytes([0xff, red, green, blue]);
    let result = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| {
            let activity = env.load_class(jni_str!("dev.kjhq.spotifast.MainActivity"))?;
            env.call_static_method(
                &activity,
                method,
                jni_sig!((int) -> void),
                &[jni::objects::JValue::Int(argb)],
            )?;
            Ok(())
        })
    });
    if let Err(error) = result {
        log::warn!("unable to colour a system bar: {error}");
    }
}

/// Puts text on Android's clipboard, where other apps can paste it.
fn copy_text(text: &str) {
    use jni::{JavaVM, jni_sig, jni_str};
    let result = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| {
            let activity = env.load_class(jni_str!("dev.kjhq.spotifast.MainActivity"))?;
            let text = env.new_string(text)?;
            env.call_static_method(
                &activity,
                jni_str!("copyText"),
                jni_sig!((java.lang.String) -> void),
                &[(&text).into()],
            )?;
            Ok(())
        })
    });
    if let Err(error) = result {
        log::warn!("unable to copy to the clipboard: {error}");
    }
}

/// The text on Android's clipboard, if any.
fn paste_text() -> Option<String> {
    use jni::{JavaVM, jni_sig, jni_str, objects::JString};
    let result = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| -> jni::errors::Result<Option<String>> {
            let activity = env.load_class(jni_str!("dev.kjhq.spotifast.MainActivity"))?;
            let text = env
                .call_static_method(
                    &activity,
                    jni_str!("pasteText"),
                    jni_sig!(() -> java.lang.String),
                    &[],
                )?
                .l()?;
            if text.is_null() {
                return Ok(None);
            }
            let text = env.cast_local::<JString>(text)?;
            Ok(Some(text.try_to_string(env)?))
        })
    });
    result.unwrap_or_else(|error| {
        log::warn!("unable to read the clipboard: {error}");
        None
    })
}

/// The font size Android's settings ask for, 1 when it cannot be read.
fn font_scale() -> f32 {
    use jni::{JavaVM, jni_sig, jni_str};
    let result = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| -> jni::errors::Result<f32> {
            let activity = env.load_class(jni_str!("dev.kjhq.spotifast.MainActivity"))?;
            env.call_static_method(&activity, jni_str!("fontScale"), jni_sig!(() -> f32), &[])?
                .f()
        })
    });
    result.unwrap_or_else(|error| {
        log::warn!("unable to read the font size: {error}");
        1.0
    })
}

/// Whether Android's on-screen keyboard is showing.
fn keyboard_shown() -> bool {
    use jni::{JavaVM, jni_sig, jni_str};
    let result = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| -> jni::errors::Result<bool> {
            let activity = env.load_class(jni_str!("dev.kjhq.spotifast.MainActivity"))?;
            env.call_static_method(
                &activity,
                jni_str!("keyboardShown"),
                jni_sig!(() -> bool),
                &[],
            )?
            .z()
        })
    });
    result.unwrap_or_else(|error| {
        log::warn!("unable to ask whether the keyboard shows: {error}");
        false
    })
}

/// How far Android's on-screen keyboard covers the app, in pixels.
fn keyboard_height() -> f32 {
    use jni::{JavaVM, jni_sig, jni_str};
    let result = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| -> jni::errors::Result<i32> {
            let activity = env.load_class(jni_str!("dev.kjhq.spotifast.MainActivity"))?;
            env.call_static_method(
                &activity,
                jni_str!("keyboardHeight"),
                jni_sig!(() -> i32),
                &[],
            )?
            .i()
        })
    });
    result.map_or(0.0, |height| height.max(0) as f32)
}

/// Offers text to other apps through Android's share sheet.
pub(crate) fn share(text: &str) {
    use jni::{JavaVM, jni_sig, jni_str};
    let result = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| {
            let activity = env.load_class(jni_str!("dev.kjhq.spotifast.MainActivity"))?;
            let text = env.new_string(text)?;
            env.call_static_method(
                &activity,
                jni_str!("share"),
                jni_sig!((java.lang.String) -> void),
                &[(&text).into()],
            )?;
            Ok(())
        })
    });
    if let Err(error) = result {
        log::warn!("unable to share: {error}");
    }
}

/// The eframe adapter: the App's background work, then its frame.
struct Phone {
    app: app::App,
    android: AndroidApp,
    /// The keyboard's text as last read, while a text field has focus.
    typed: Option<String>,
    /// The field the keyboard was set up for, and whether it is a password.
    keyboard_for: Option<(egui::Id, bool)>,
    /// Whether the focused field, as last drawn, hides what is typed.
    password: bool,
    /// The last reset of the keyboard's buffer, until a read shows it has
    /// landed, so the field before's text never reaches the next.
    reset: Option<crate::android_ime::PendingReset>,
    /// Whether egui has been told this screen is a touch screen.
    touch_primed: bool,
    /// Whether the keyboard has shown for the field being typed in, so its
    /// hiding (Back, or its own close key) can end the typing.
    keyboard_seen: bool,
    /// Frames still to draw after the keyboard went, while the window
    /// grows back into its place.
    keyboard_settle: u8,
    /// When the system font size was last read; it changes in Settings
    /// while the app keeps running.
    font_read: Option<std::time::Instant>,
    /// The status bar's colour as last set.
    bar_colour: Option<egui::Color32>,
    /// The navigation bar's colour, last set.
    navigation_colour: Option<egui::Color32>,
}

impl Phone {
    /// Sets text as large as Android's font size setting asks, read every
    /// couple of seconds, as Spotify's text follows it.
    fn follow_font_size(&mut self, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        if self
            .font_read
            .is_some_and(|at| now.duration_since(at) < std::time::Duration::from_secs(2))
        {
            return;
        }
        self.font_read = Some(now);
        if crate::theme::set_text_scale(font_scale()) {
            crate::theme::apply(ctx, &self.app.palette);
            ctx.request_repaint();
        }
    }

    /// Ends typing once the keyboard that showed for a field is put away,
    /// as Spotify does, so the tab bar and mini player come back.
    fn follow_keyboard(&mut self, ctx: &egui::Context) {
        let id = egui::Id::new(crate::ui::KEYBOARD_SHOWN_ID);
        if !ctx.text_edit_focused() {
            self.keyboard_seen = false;
            ctx.data_mut(|data| data.insert_temp(id, false));
            // The keyboard goes after the field lets go, and the window
            // grows back as it does; nothing else draws a frame then, which
            // left the keyboard's place black. Draw until it has gone.
            if keyboard_shown() {
                self.keyboard_settle = 4;
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            } else if self.keyboard_settle > 0 {
                self.keyboard_settle -= 1;
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            return;
        }
        let shown = keyboard_shown();
        ctx.data_mut(|data| data.insert_temp(id, shown));
        if shown {
            self.keyboard_seen = true;
        } else if self.keyboard_seen {
            self.keyboard_seen = false;
            ctx.memory_mut(|memory| memory.stop_text_input());
        }
    }

    /// Turns what the on-screen keyboard typed since the last frame into
    /// key and text events (see `android_ime`).
    fn read_keyboard(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        use winit::platform::android::activity::input::{
            ImeOptions, InputType, TextInputAction, TextInputState,
        };
        if !ctx.text_edit_focused() {
            self.typed = None;
            self.keyboard_for = None;
            return;
        }
        let field = ctx
            .memory(|memory| memory.focused())
            .map(|id| (id, self.password));
        if self.typed.is_none() || self.keyboard_for != field {
            // A field just took focus, or focus moved to another: start the
            // keyboard on an empty buffer. The return key types a newline,
            // which becomes Enter. A password gets no suggestions and is
            // not learned.
            let (kind, options) = if self.password {
                (
                    InputType::TYPE_CLASS_TEXT | InputType::TYPE_TEXT_VARIATION_PASSWORD,
                    ImeOptions::IME_FLAG_NO_FULLSCREEN
                        | ImeOptions::IME_FLAG_NO_PERSONALIZED_LEARNING,
                )
            } else {
                (
                    InputType::TYPE_CLASS_TEXT | InputType::TYPE_TEXT_FLAG_AUTO_CORRECT,
                    ImeOptions::IME_FLAG_NO_FULLSCREEN,
                )
            };
            self.android.set_ime_editor_info(
                kind | InputType::TYPE_TEXT_FLAG_MULTI_LINE,
                TextInputAction::None,
                options,
            );
            self.android.set_text_input_state(TextInputState::default());
            self.reset = Some(crate::android_ime::PendingReset::new(
                std::time::Instant::now(),
            ));
            self.typed = Some(String::new());
            self.keyboard_for = field;
            ctx.request_repaint();
            return;
        }
        let Some(typed) = &mut self.typed else {
            return;
        };
        let text = self.android.text_input_state().text;
        if let Some(reset) = &mut self.reset {
            if !reset.landed(&text) {
                if reset.resend(std::time::Instant::now()) {
                    self.android.set_text_input_state(TextInputState::default());
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
                return;
            }
            self.reset = None;
        }
        if text != *typed {
            raw_input
                .events
                .extend(crate::android_ime::events(typed, &text));
            *typed = text;
        }
        // The keyboard's changes wake nothing, so look again shortly.
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

impl eframe::App for Phone {
    fn persist_egui_memory(&self) -> bool {
        false
    }

    /// Opaque, unlike eframe's see-through default: Android blends a
    /// surface's alpha with what lies under the app, which lifted every
    /// colour about 12% toward white.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // The page's own colour, as the keyboard slides away over it.
        let mut colour = self.app.palette.window.to_normalized_gamma_f32();
        colour[3] = 1.0;
        colour
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // The page stops above the keyboard; the surface under it stays
        // the whole screen (see MainActivity's insets).
        let keyboard = keyboard_height() / ctx.pixels_per_point().max(0.1);
        if keyboard > 0.0
            && let Some(screen) = raw_input.screen_rect.as_mut()
        {
            screen.max.y = (screen.max.y - keyboard).max(screen.min.y + 100.0);
        }
        crate::ui::touch::prime(raw_input, &mut self.touch_primed);
        self.follow_font_size(ctx);
        self.follow_keyboard(ctx);
        self.read_keyboard(ctx, raw_input);
        let paste = ctx
            .data_mut(|data| data.remove_temp::<bool>(crate::ui::PASTE_REQUEST_ID.into()))
            .unwrap_or(false);
        if paste && let Some(text) = paste_text() {
            raw_input.events.push(egui::Event::Paste(text));
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Android's back button or gesture arrives as the browser's Back key.
        let back =
            ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::BrowserBack));
        if back && !self.app.back_pressed(ctx) {
            leave_to_background();
        }
        self.app.background_frame(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.frame_ui(ui);
        // egui keeps copies in a clipboard of its own on Android; the
        // phone's is where other apps look.
        let copied: Vec<String> = ui.ctx().output(|output| {
            output
                .commands
                .iter()
                .filter_map(|command| match command {
                    egui::OutputCommand::CopyText(text) => Some(text.clone()),
                    _ => None,
                })
                .collect()
        });
        for text in copied {
            copy_text(&text);
        }
        if let Some(colour) = crate::ui::phone::status_bar_colour(ui.ctx())
            && self.bar_colour != Some(colour)
        {
            self.bar_colour = Some(colour);
            set_status_bar_colour(colour);
        }
        let foot = self.app.palette.window;
        if self.navigation_colour != Some(foot) {
            self.navigation_colour = Some(foot);
            set_navigation_bar_colour(foot);
        }
        // Read after the fields are drawn: the next frame sets the keyboard
        // up for the field that has focus.
        self.password = ui.ctx().output(|output| {
            output
                .ime
                .is_some_and(|ime| ime.purpose == egui::IMEPurpose::Password)
        });
    }
}
