package dev.aratu;

import android.content.Context;
import android.content.pm.PackageManager;
import android.content.pm.PackageManager.NameNotFoundException;
import android.os.Bundle;

/** The native library of the app, which its manifest names. */
final class NativeLibrary {
    private static final String NAME = "dev.aratu.library";
    private static boolean isLoaded;

    private NativeLibrary() {}

    static synchronized void load(Context context) {
        if (!isLoaded) {
            System.loadLibrary(nameIn(context));
            isLoaded = true;
        }
    }

    private static String nameIn(Context context) {
        try {
            Bundle metadata = context.getPackageManager().getApplicationInfo(
                    context.getPackageName(), PackageManager.GET_META_DATA).metaData;
            String name = metadata == null ? null : metadata.getString(NAME);
            if (name == null) {
                throw new IllegalStateException(
                        "the <application> of the manifest has no <meta-data> named " + NAME);
            }
            return name;
        } catch (NameNotFoundException missing) {
            throw new IllegalStateException(missing);
        }
    }
}
