# Spotifast for Android

The same app as the desktop build, in a GameActivity. `src/android.rs` is the
entry point; this folder is the Gradle project that wraps `libspotifast.so`.

## Build and install

Needs the Android SDK (`~/Android/Sdk` or `$ANDROID_HOME`) with NDK
30.0.16248370, `rustup target add aarch64-linux-android`, and JDK 17+.

```sh
android/build.sh            # builds the APK
android/build.sh install    # and installs it with adb (set ANDROID_SERIAL with more than one device)
```

NDK 30 is needed for 16 KB page-aligned libraries (Android 15+ warns without).
The build leaves out the default features: MilkDrop's projectM links desktop
OpenGL and OpenMP, and Soloist is the desktop's own Connect speaker.

## How it fits Android

- `PlaybackService` is a `mediaPlayback` foreground service, started with the
  activity. Without it Android freezes the process seconds after it leaves the
  screen, which stops music and the loopback listeners the two sign-ins wait on
  (Web API on 127.0.0.1:8989, playback on 127.0.0.1:8898).
- The same service owns a `MediaSession` (`src/android_media.rs` feeds it over
  JNI): what plays shows on the lock screen and in the notification shade,
  with cover art, and presses there, on headsets and on Bluetooth come back as
  the desktop's media commands. While this phone plays, the service holds
  audio focus: a call pauses and resumes after, another app's music pauses,
  unplugged headphones pause. While another device plays (the PC, say), the
  volume keys set that device's volume.
- Back closes what is open (a dialog, the device list, full-screen lyrics),
  else goes back a page; at the first page it moves the app behind the home
  screen, still playing, instead of closing it.
- Typing: winit passes none of the on-screen keyboard's text on, so the
  phone reads GameActivity's text buffer each frame while a field has focus
  and turns the change into egui key and text events (`src/android_ime.rs`).
  The return key types a newline, which becomes Enter.
- `MainActivity` pads its content clear of the status bar, navigation bar,
  cutout and keyboard. Android 15+ draws apps edge to edge and Android 16+
  ignores the opt-out, and egui has no safe-area margins there.
- TLS roots: librespot uses rustls-native-certs, so `android_main` points
  `SSL_CERT_DIR` at Android's CA store (`/apex/com.android.conscrypt/cacerts`).
- Playback signs in through Spotify's desktop client, so librespot comes from
  `kjhq/librespot`, which presents Android builds as Linux to Spotify.
- Credentials are kept in app-private storage (`AppSandbox` in
  `src/credentials.rs`); only this app can read them.

## Not done yet

- A phone layout; the desktop layout runs at a reduced zoom for now.
- File pickers (playlist cover, local files folder) return nothing.
- MilkDrop.
- Moving the cursor inside a field while typing: the keyboard's buffer
  assumes the cursor stays at the end of what it typed.
