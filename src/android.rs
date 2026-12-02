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
    if let Err(error) = dirs.ensure() {
        log::warn!("unable to create the application directories: {error}");
    }
    let waker = backend::Waker::default();
    let settings = settings::Settings::load(&dirs.settings_file());
    let options = app::AppOptions {
        restore_sign_in: true,
        media_controls: false,
        tray: false,
        autostart: false,
    };
    let mut app = app::App::new(&waker, dirs, settings, options);
    app.load_custom_themes(&waker);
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
            Ok(Box::new(Phone { app }))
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

/// The eframe adapter: the App's background work, then its frame.
struct Phone {
    app: app::App,
}

impl eframe::App for Phone {
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.app.background_frame(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.frame_ui(ui);
    }
}
