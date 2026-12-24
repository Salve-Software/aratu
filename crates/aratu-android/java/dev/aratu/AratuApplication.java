package dev.aratu;

import android.app.ActivityManager;
import android.app.ActivityManager.RunningAppProcessInfo;
import android.app.Application;
import android.app.NativeActivity;
import android.content.ComponentName;
import android.content.Context;
import android.content.pm.PackageManager;
import android.content.pm.PackageManager.NameNotFoundException;
import android.graphics.Rect;
import android.os.Bundle;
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

    private static void loadUnlessInBackground(Context context) {
        RunningAppProcessInfo process = new RunningAppProcessInfo();
        ActivityManager.getMyMemoryState(process);
        if (process.importance > RunningAppProcessInfo.IMPORTANCE_VISIBLE) {
            return;
        }
        String library = nativeLibrary(context);
        if (library != null) {
            launch(library, context.getSystemService(WindowManager.class));
        }
    }

    private static String nativeLibrary(Context context) {
        try {
            Bundle metadata = context.getPackageManager().getActivityInfo(
                    new ComponentName(context, AratuActivity.class),
                    PackageManager.GET_META_DATA).metaData;
            return metadata == null ? null : metadata.getString(NativeActivity.META_DATA_LIB_NAME);
        } catch (NameNotFoundException missing) {
            return null;
        }
    }

    private static void launch(String library, WindowManager windows) {
        try {
            System.loadLibrary(library);
            Rect display = windows.getMaximumWindowMetrics().getBounds();
            launched(display.width(), display.height());
        } catch (UnsatisfiedLinkError reportedByActivity) {}
    }

    private static native void launched(int displayWidth, int displayHeight);
}
