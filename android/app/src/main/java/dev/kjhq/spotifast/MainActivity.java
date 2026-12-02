package dev.kjhq.spotifast;

import android.content.Intent;
import android.os.Bundle;
import android.view.View;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowInsetsCompat;
import com.google.androidgamesdk.GameActivity;

/** Hosts the Rust app: GameActivity loads libspotifast.so (see the manifest). */
public class MainActivity extends GameActivity {
    static {
        System.loadLibrary("spotifast");
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        // Started while the activity is in front, as Android requires, so the
        // process keeps running once the activity leaves the screen.
        startForegroundService(new Intent(this, PlaybackService.class));
        super.onCreate(savedInstanceState);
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
            return insets;
        });
    }
}
