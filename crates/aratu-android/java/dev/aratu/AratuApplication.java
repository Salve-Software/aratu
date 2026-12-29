package dev.aratu;

import android.app.ActivityManager;
import android.app.ActivityManager.RunningAppProcessInfo;
import android.app.Application;
import android.content.Context;
import android.graphics.Rect;
import android.view.WindowManager;

/**
 * Loads the native library ahead of the activity, so that the GPU is ready for the first frame.
 * An app with an {@link Application} of its own calls {@link #prewarm} from there.
 */
public final class AratuApplication extends Application {
    @Override
    protected void attachBaseContext(Context base) {
        super.attachBaseContext(base);
        prewarm(base);
    }

    /** Loads the native library on another thread, unless the process starts in the background. */
    public static void prewarm(Context context) {
        new Thread(() -> loadUnlessInBackground(context), "aratu-prewarm").start();
    }

    /** Loads the native library for work without an activity, as that of a job. */
    public static void load(Context context) {
        AppManifest.loadLibrary(context);
    }

    private static void loadUnlessInBackground(Context context) {
        RunningAppProcessInfo process = new RunningAppProcessInfo();
        ActivityManager.getMyMemoryState(process);
        if (process.importance > RunningAppProcessInfo.IMPORTANCE_VISIBLE) {
            return;
        }
        try {
            AppManifest.loadLibrary(context);
            WindowManager windows = context.getSystemService(WindowManager.class);
            Rect display = windows.getMaximumWindowMetrics().getBounds();
            launched(display.width(), display.height());
        } catch (IllegalStateException | UnsatisfiedLinkError reportedByActivity) {}
    }

    private static native void launched(int displayWidth, int displayHeight);
}
