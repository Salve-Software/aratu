package dev.aratu;

import android.app.ActivityManager;
import android.app.ActivityManager.RunningAppProcessInfo;
import android.app.Application;
import android.app.NativeActivity;
import android.content.ComponentName;
import android.content.Context;
import android.content.pm.PackageManager;
import android.content.pm.PackageManager.NameNotFoundException;
import android.os.Bundle;

/**
 * What the system makes before the activity of an app. It loads the native library, which gets the
 * GPU ready while the activity and its window are made. An app with an application of its own can
 * call {@link #getReady} from there, or do without it and draw its first frame later.
 */
public final class AratuApplication extends Application {
    @Override
    protected void attachBaseContext(Context base) {
        super.attachBaseContext(base);
        getReady(base);
    }

    /** Has the native code get ready to draw, unless the process is not for something to show. */
    public static void getReady(Context context) {
        RunningAppProcessInfo process = new RunningAppProcessInfo();
        ActivityManager.getMyMemoryState(process);
        if (process.importance > RunningAppProcessInfo.IMPORTANCE_VISIBLE) {
            return;
        }
        try {
            Bundle told = context.getPackageManager().getActivityInfo(
                    new ComponentName(context, AratuActivity.class),
                    PackageManager.GET_META_DATA).metaData;
            String library = told == null ? null : told.getString(NativeActivity.META_DATA_LIB_NAME);
            if (library != null) {
                System.loadLibrary(library);
                launched();
            }
        } catch (NameNotFoundException | UnsatisfiedLinkError notThere) {
            // The activity says what is wrong as it starts.
        }
    }

    private static native void launched();
}
