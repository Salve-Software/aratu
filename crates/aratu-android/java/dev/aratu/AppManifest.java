package dev.aratu;

import android.content.Context;
import android.content.pm.PackageManager;
import android.content.pm.PackageManager.NameNotFoundException;
import android.os.Bundle;

import dalvik.system.BaseDexClassLoader;

/** What the {@code <application>} of the manifest tells about the app, in its {@code <meta-data>}. */
final class AppManifest {
    private static final String LIBRARY = "dev.aratu.library";
    private static final String MAIN_THREAD = "dev.aratu.main_thread";
    private static Bundle metadata;
    private static boolean isLibraryLoaded;

    private AppManifest() {}

    static synchronized void loadLibrary(Context context) {
        if (!isLibraryLoaded) {
            System.loadLibrary(libraryName(context));
            libraryLoaded();
            isLibraryLoaded = true;
        }
    }

    private static native void libraryLoaded();

    static synchronized boolean hasLibrary(Context context) {
        ClassLoader loader = context.getClassLoader();
        return loader instanceof BaseDexClassLoader
                && ((BaseDexClassLoader) loader).findLibrary(libraryName(context)) != null;
    }

    private static String libraryName(Context context) {
        String name = read(context).getString(LIBRARY);
        if (name == null) {
            throw new IllegalStateException(
                    "the <application> of the manifest has no <meta-data> named " + LIBRARY);
        }
        return name;
    }

    static synchronized boolean asksForMainThread(Context context) {
        return read(context).getBoolean(MAIN_THREAD);
    }

    private static Bundle read(Context context) {
        if (metadata == null) {
            try {
                Bundle found = context.getPackageManager().getApplicationInfo(
                        context.getPackageName(), PackageManager.GET_META_DATA).metaData;
                metadata = found == null ? Bundle.EMPTY : found;
            } catch (NameNotFoundException missing) {
                throw new IllegalStateException(missing);
            }
        }
        return metadata;
    }
}
