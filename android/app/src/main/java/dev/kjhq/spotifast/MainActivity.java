package dev.kjhq.spotifast;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.view.View;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.core.view.WindowInsetsControllerCompat;
import com.google.androidgamesdk.GameActivity;

/** Hosts the Rust app: GameActivity loads libspotifast.so (see the manifest). */
public class MainActivity extends GameActivity {
    static {
        System.loadLibrary("spotifast");
    }

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    /** The activity on screen, touched on the main thread only. */
    private static MainActivity current;
    /**
     * The activity whose native app runs in this process. GameActivity ends a
     * native app by waiting for android_main to return, which winit's event
     * loop never does, and winit cannot start a second event loop in the same
     * process. So the native app lives exactly as long as the process: a
     * second activity starts a fresh process, and the last one ends it.
     */
    private static MainActivity nativeOwner;

    /**
     * Back at the first page: leave the screen like a music player does,
     * without finishing the activity, so the music and the app's state stay.
     */
    public static void toBackground() {
        MAIN.post(() -> {
            if (current != null) {
                current.moveTaskToBack(true);
            }
        });
    }

    /**
     * Colours the status bar as the top of the app's screen, as Spotify's
     * player does with its cover's colour, with icons that stay readable.
     */
    public static void setStatusBarColour(int argb) {
        MAIN.post(() -> {
            if (current == null) {
                return;
            }
            current.getWindow().setStatusBarColor(argb);
            int red = (argb >> 16) & 0xff;
            int green = (argb >> 8) & 0xff;
            int blue = argb & 0xff;
            boolean light = red * 299 + green * 587 + blue * 114 > 160_000;
            new WindowInsetsControllerCompat(current.getWindow(), current.getWindow().getDecorView())
                    .setAppearanceLightStatusBars(light);
        });
    }

    /**
     * Colours the navigation bar as the foot of the app's page, so a light
     * theme does not end in a dark strip, with buttons that stay readable.
     */
    public static void setNavigationBarColour(int argb) {
        MAIN.post(() -> {
            if (current == null) {
                return;
            }
            current.getWindow().setNavigationBarColor(argb);
            int red = (argb >> 16) & 0xff;
            int green = (argb >> 8) & 0xff;
            int blue = argb & 0xff;
            boolean light = red * 299 + green * 587 + blue * 114 > 160_000;
            new WindowInsetsControllerCompat(current.getWindow(), current.getWindow().getDecorView())
                    .setAppearanceLightNavigationBars(light);
        });
    }

    /**
     * Puts text on Android's clipboard. egui keeps a clipboard of its own on
     * Android that no other app can read, so a copied link went nowhere.
     */
    public static void copyText(String text) {
        MAIN.post(() -> {
            if (current == null) {
                return;
            }
            ClipboardManager clipboard =
                    (ClipboardManager) current.getSystemService(Context.CLIPBOARD_SERVICE);
            if (clipboard != null) {
                clipboard.setPrimaryClip(ClipData.newPlainText("Spotifast", text));
            }
        });
    }

    /** The font size the system settings ask for, 1 when unknown. */
    public static float fontScale() {
        MainActivity activity = current;
        if (activity == null) {
            return 1f;
        }
        return activity.getResources().getConfiguration().fontScale;
    }

    /** Whether the on-screen keyboard is showing, as last laid out. */
    private static volatile boolean imeVisible;

    /** Whether the on-screen keyboard is showing. */
    public static boolean keyboardShown() {
        return imeVisible;
    }

    /** The clipboard's text, or null when it holds none. */
    public static String pasteText() {
        MainActivity activity = current;
        if (activity == null) {
            return null;
        }
        ClipboardManager clipboard =
                (ClipboardManager) activity.getSystemService(Context.CLIPBOARD_SERVICE);
        if (clipboard == null || !clipboard.hasPrimaryClip()) {
            return null;
        }
        ClipData clip = clipboard.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return null;
        }
        CharSequence text = clip.getItemAt(0).coerceToText(activity);
        return text == null ? null : text.toString();
    }

    /** Offers text to other apps through Android's share sheet. */
    public static void share(String text) {
        MAIN.post(() -> {
            if (current == null) {
                return;
            }
            Intent send = new Intent(Intent.ACTION_SEND)
                    .setType("text/plain")
                    .putExtra(Intent.EXTRA_TEXT, text);
            current.startActivity(Intent.createChooser(send, null));
        });
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        if (nativeOwner != null) {
            // Android made a second activity while the first's native app
            // still runs (a relaunch after an update, a recreation):
            // GameActivity would hang here waiting for that app to end.
            restartProcess();
        }
        // Started while the activity is in front, as Android requires, so the
        // process keeps running once the activity leaves the screen.
        startForegroundService(new Intent(this, PlaybackService.class));
        super.onCreate(savedInstanceState);
        nativeOwner = this;
        current = this;
        // Android 15+ draws apps under the status and navigation bars, and
        // egui has no safe-area margins there, so the surface is padded
        // clear of the bars and the on-screen keyboard instead.
        View content = findViewById(android.R.id.content);
        ViewCompat.setOnApplyWindowInsetsListener(content, (view, insets) -> {
            Insets bars = insets.getInsets(
                    WindowInsetsCompat.Type.systemBars()
                            | WindowInsetsCompat.Type.displayCutout()
                            | WindowInsetsCompat.Type.ime());
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            imeVisible = insets.isVisible(WindowInsetsCompat.Type.ime());
            return insets;
        });
    }

    @Override
    protected void onDestroy() {
        if (current == this) {
            current = null;
        }
        if (nativeOwner == this) {
            // Ended before GameActivity waits on the native app (see
            // nativeOwner): started over when Android recreates the activity,
            // otherwise closed, as when it is swiped away from recent apps.
            if (isChangingConfigurations()) {
                restartProcess();
            }
            endProcess();
        }
        super.onDestroy();
    }

    /** Opens Spotifast again in a fresh process; does not return. */
    private void restartProcess() {
        startActivity(new Intent(this, RestartActivity.class)
                .putExtra(RestartActivity.EXTRA_PID, Process.myPid())
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        endProcess();
    }

    /** Stops playback and the process at once; does not return. */
    private void endProcess() {
        // Stopped first, so Android does not count it as a crash to restart.
        stopService(new Intent(this, PlaybackService.class));
        Process.killProcess(Process.myPid());
        Runtime.getRuntime().exit(0);
    }
}
