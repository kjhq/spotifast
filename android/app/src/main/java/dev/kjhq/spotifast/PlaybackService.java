package dev.kjhq.spotifast;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.VolumeProvider;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;

/**
 * Keeps Spotifast running off screen and gives it Android's media controls.
 *
 * <p>Android freezes a backgrounded app within seconds, which stops the music
 * and the sign-in listener the browser returns to; a foreground service with
 * a notification is how a music player keeps running. Its MediaSession puts
 * what is playing on the lock screen and in the notification shade, and takes
 * presses from there, from headsets and from Bluetooth back to the app.
 *
 * <p>The app (Rust, {@code src/android_media.rs}) calls {@link #publish} with
 * every change; the session's callbacks reach it through {@link
 * #nativeCommand}. While this phone plays, the service holds audio focus and
 * pauses for calls, other apps' music and unplugged headphones. While another
 * device plays, the volume keys set that device's volume.
 */
public class PlaybackService extends Service {
    private static final String TAG = "spotifast";
    private static final String CHANNEL = "playback";
    private static final int NOTIFICATION_ID = 1;
    /** The notification's buttons on Android 12, as intents to this service. */
    private static final String ACTION_COMMAND = "dev.kjhq.spotifast.COMMAND";
    private static final String EXTRA_CODE = "code";

    // Command codes shared with src/android_media.rs.
    private static final int PLAY = 1;
    private static final int PAUSE = 2;
    private static final int STOP = 3;
    private static final int NEXT = 4;
    private static final int PREVIOUS = 5;
    private static final int SEEK_TO = 6;
    private static final int SET_VOLUME = 7;

    private static final int STOPPED = 0;
    private static final int PLAYING = 1;
    private static final int PAUSED = 2;

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    /** The running service, touched on the main thread only. */
    private static PlaybackService instance;
    /** The last state the app published, kept for a service that starts later. */
    private static Published latest;

    private MediaSession session;
    private AudioManager audio;
    private AudioFocusRequest focusRequest;
    private boolean focused;
    /** Paused for a call or a short sound; plays again once focus is back. */
    private boolean resumeOnFocus;
    private boolean noisyRegistered;
    private RemoteVolume remoteVolume;
    private Published shown;
    private String artFile = "";
    private Bitmap art;

    private static native void nativeCommand(int code, long arg);

    /** Sends a command to the app; drops it if the library is not loaded yet. */
    private static void send(int code, long arg) {
        try {
            nativeCommand(code, arg);
        } catch (UnsatisfiedLinkError error) {
            Log.w(TAG, "media command before the app loaded", error);
        }
    }

    /** What the app last said is playing. */
    private static final class Published {
        final String id, title, artist, album, artFile;
        final long durationMs, positionMs, at;
        final int playback, volume;
        final boolean local;

        Published(String id, String title, String artist, String album, long durationMs,
                long positionMs, int playback, String artFile, boolean local, int volume) {
            this.id = id;
            this.title = title;
            this.artist = artist;
            this.album = album;
            this.durationMs = durationMs;
            this.positionMs = positionMs;
            this.playback = playback;
            this.artFile = artFile;
            this.local = local;
            this.volume = volume;
            this.at = SystemClock.elapsedRealtime();
        }
    }

    /**
     * Called by the app, on its own thread, whenever what is playing changes.
     * {@code playback} is 0 (nothing), 1 (playing) or 2 (paused); {@code
     * volume} is 0 to 100 for another device the volume keys should reach,
     * else -1.
     */
    public static void publish(String id, String title, String artist, String album,
            long durationMs, long positionMs, int playback, String artFile, boolean local,
            int volume) {
        Published state = new Published(id, title, artist, album, durationMs, positionMs,
                playback, artFile, local, volume);
        MAIN.post(() -> {
            latest = state;
            if (instance != null) {
                instance.show(state);
            }
        });
    }

    @Override
    public void onCreate() {
        super.onCreate();
        audio = getSystemService(AudioManager.class);
        focusRequest = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build())
                .setOnAudioFocusChangeListener(this::onFocusChange, MAIN)
                .setWillPauseWhenDucked(false)
                .build();
        session = new MediaSession(this, "Spotifast");
        session.setSessionActivity(openApp());
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { send(PLAY, 0); }
            // A pause asked for during a call stays: the call's end does
            // not start the music again.
            @Override public void onPause() { resumeOnFocus = false; send(PAUSE, 0); }
            @Override public void onStop() { resumeOnFocus = false; send(STOP, 0); }
            @Override public void onSkipToNext() { send(NEXT, 0); }
            @Override public void onSkipToPrevious() { send(PREVIOUS, 0); }
            @Override public void onSeekTo(long position) { send(SEEK_TO, position); }
        }, MAIN);
        NotificationManager manager = getSystemService(NotificationManager.class);
        manager.createNotificationChannel(
                new NotificationChannel(CHANNEL, "Playback", NotificationManager.IMPORTANCE_LOW));
        instance = this;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null && ACTION_COMMAND.equals(intent.getAction())) {
            int code = intent.getIntExtra(EXTRA_CODE, 0);
            if (code == PAUSE || code == STOP) {
                resumeOnFocus = false;
            }
            send(code, 0);
        }
        startForeground(NOTIFICATION_ID, notification(),
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        if (latest != null) {
            show(latest);
        }
        // Not restarted on its own: without the activity's native app there
        // is no player for it to control.
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        instance = null;
        abandonFocus();
        setNoisyReceiver(false);
        session.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private PendingIntent openApp() {
        return PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    /** Puts {@code state} on the session, the notification and audio focus. */
    private void show(Published state) {
        boolean track = state.playback != STOPPED;
        boolean newTrack = shown == null || !shown.id.equals(state.id)
                || !shown.title.equals(state.title) || !shown.artist.equals(state.artist)
                || !shown.album.equals(state.album) || shown.durationMs != state.durationMs
                || !artFile.equals(state.artFile);
        if (newTrack) {
            loadArt(state.artFile);
            MediaMetadata.Builder metadata = new MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_MEDIA_ID, state.id)
                    .putString(MediaMetadata.METADATA_KEY_TITLE, state.title)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, state.artist)
                    .putString(MediaMetadata.METADATA_KEY_ALBUM, state.album);
            if (state.durationMs >= 0) {
                metadata.putLong(MediaMetadata.METADATA_KEY_DURATION, state.durationMs);
            }
            if (art != null) {
                metadata.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, art);
            }
            session.setMetadata(metadata.build());
        }

        long actions = PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
                | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_STOP;
        if (track) {
            actions |= PlaybackState.ACTION_SKIP_TO_NEXT
                    | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO;
        }
        int sessionState = state.playback == PLAYING ? PlaybackState.STATE_PLAYING
                : state.playback == PAUSED ? PlaybackState.STATE_PAUSED
                : PlaybackState.STATE_NONE;
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(actions)
                .setState(sessionState, Math.max(0, state.positionMs),
                        state.playback == PLAYING ? 1f : 0f, state.at)
                .build());
        session.setActive(track);

        routeVolume(state);
        boolean playingHere = state.local && state.playback == PLAYING;
        if (playingHere && !resumeOnFocus) {
            requestFocus();
        } else if (!playingHere && !(state.local && resumeOnFocus)) {
            // A pause the app chose, or music moving to another device, gives
            // focus back. A pause for a call keeps waiting for it.
            abandonFocus();
        }
        // Kept while a call's pause waits too, so headphones unplugged during
        // the call keep the music from coming back on the speaker.
        setNoisyReceiver(playingHere || (state.local && resumeOnFocus));

        boolean wasShown = shown != null;
        boolean notificationChanged = !wasShown || newTrack || shown.playback != state.playback;
        shown = state;
        if (notificationChanged) {
            getSystemService(NotificationManager.class).notify(NOTIFICATION_ID, notification());
        }
    }

    /** The cover, scaled to at most 512 px, or none. */
    private void loadArt(String file) {
        if (file.equals(artFile)) {
            return;
        }
        artFile = file;
        art = null;
        if (file.isEmpty()) {
            return;
        }
        BitmapFactory.Options bounds = new BitmapFactory.Options();
        bounds.inJustDecodeBounds = true;
        BitmapFactory.decodeFile(file, bounds);
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inSampleSize = 1;
        while (Math.max(bounds.outWidth, bounds.outHeight) / (options.inSampleSize * 2) >= 512) {
            options.inSampleSize *= 2;
        }
        art = BitmapFactory.decodeFile(file, options);
    }

    private Notification notification() {
        Notification.Builder builder = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.mipmap.ic_launcher)
                .setContentIntent(openApp())
                .setOngoing(true)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()));
        if (shown != null && shown.playback != STOPPED) {
            builder.setContentTitle(shown.title).setContentText(shown.artist);
            if (art != null) {
                builder.setLargeIcon(art);
            }
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
                // Android 13 draws the buttons from the session's state;
                // Android 12 shows only the notification's own actions.
                boolean playing = shown.playback == PLAYING;
                builder.addAction(action(android.R.drawable.ic_media_previous, "Previous", PREVIOUS))
                        .addAction(playing
                                ? action(android.R.drawable.ic_media_pause, "Pause", PAUSE)
                                : action(android.R.drawable.ic_media_play, "Play", PLAY))
                        .addAction(action(android.R.drawable.ic_media_next, "Next", NEXT))
                        .setStyle(new Notification.MediaStyle()
                                .setMediaSession(session.getSessionToken())
                                .setShowActionsInCompactView(0, 1, 2));
            }
        } else {
            builder.setContentTitle("Spotifast").setContentText("Nothing playing");
        }
        return builder.build();
    }

    private Notification.Action action(int icon, String title, int code) {
        PendingIntent intent = PendingIntent.getService(this, code,
                new Intent(this, PlaybackService.class)
                        .setAction(ACTION_COMMAND)
                        .putExtra(EXTRA_CODE, code),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Action.Builder(
                Icon.createWithResource(this, icon), title, intent).build();
    }

    /** Hands the volume keys to another device while it plays, else to the phone. */
    private void routeVolume(Published state) {
        if (state.volume < 0) {
            cancelLateVolume();
            if (remoteVolume != null) {
                remoteVolume = null;
                session.setPlaybackToLocal(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build());
            }
            return;
        }
        if (remoteVolume == null) {
            cancelLateVolume();
            remoteVolume = new RemoteVolume(state.volume);
            session.setPlaybackToRemote(remoteVolume);
        } else if (remoteVolume.waiting()) {
            // The device's newest level, shown once the key presses settle,
            // unless another press comes first.
            cancelLateVolume();
            RemoteVolume provider = remoteVolume;
            long pressedAt = provider.changedAt;
            int volume = state.volume;
            lateVolume = () -> {
                lateVolume = null;
                if (remoteVolume == provider && provider.changedAt == pressedAt) {
                    provider.setCurrentVolume(volume);
                }
            };
            MAIN.postDelayed(lateVolume, provider.remainingWait());
        } else {
            cancelLateVolume();
            remoteVolume.setCurrentVolume(state.volume);
        }
    }

    /** A level the device published while a key press was being waited on. */
    private Runnable lateVolume;

    private void cancelLateVolume() {
        if (lateVolume != null) {
            MAIN.removeCallbacks(lateVolume);
            lateVolume = null;
        }
    }

    /** Another device's volume on the phone's volume keys, in steps of 5. */
    private static final class RemoteVolume extends VolumeProvider {
        private long changedAt;

        RemoteVolume(int volume) {
            super(VolumeProvider.VOLUME_CONTROL_ABSOLUTE, 100, volume);
        }

        /** A key was pressed moments ago and the device has not caught up yet. */
        boolean waiting() {
            return remainingWait() > 0;
        }

        long remainingWait() {
            return Math.max(0, changedAt + 2000 - SystemClock.elapsedRealtime());
        }

        @Override
        public void onSetVolumeTo(int volume) {
            change(volume);
        }

        @Override
        public void onAdjustVolume(int direction) {
            change(getCurrentVolume() + direction * 5);
        }

        private void change(int volume) {
            int clamped = Math.max(0, Math.min(100, volume));
            changedAt = SystemClock.elapsedRealtime();
            setCurrentVolume(clamped);
            send(SET_VOLUME, clamped);
        }
    }

    private void requestFocus() {
        resumeOnFocus = false;
        if (!focused) {
            focused = audio.requestAudioFocus(focusRequest) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
            if (!focused) {
                // Refused, as during a call: playing anyway would talk over it.
                send(PAUSE, 0);
            }
        }
    }

    private void abandonFocus() {
        resumeOnFocus = false;
        if (focused) {
            audio.abandonAudioFocusRequest(focusRequest);
            focused = false;
        }
    }

    private void onFocusChange(int change) {
        switch (change) {
            case AudioManager.AUDIOFOCUS_LOSS:
                // Another app took over for good: pause, and let it be.
                focused = false;
                resumeOnFocus = false;
                send(PAUSE, 0);
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT:
                // A call or a voice note: pause, and play again after it.
                if (shown != null && shown.playback == PLAYING) {
                    resumeOnFocus = true;
                    send(PAUSE, 0);
                }
                break;
            case AudioManager.AUDIOFOCUS_GAIN:
                focused = true;
                if (resumeOnFocus) {
                    resumeOnFocus = false;
                    send(PLAY, 0);
                }
                break;
            default:
                // Ducking: Android lowers the volume by itself.
                break;
        }
    }

    /** Headphones unplugged or Bluetooth gone: pause rather than play aloud. */
    private final BroadcastReceiver noisy = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            if (AudioManager.ACTION_AUDIO_BECOMING_NOISY.equals(intent.getAction())) {
                // Unplugged: stays paused, even after a call ends.
                resumeOnFocus = false;
                send(PAUSE, 0);
            }
        }
    };

    private void setNoisyReceiver(boolean on) {
        if (on == noisyRegistered) {
            return;
        }
        if (on) {
            registerReceiver(noisy, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
                    Context.RECEIVER_NOT_EXPORTED);
        } else {
            unregisterReceiver(noisy);
        }
        noisyRegistered = on;
    }
}
