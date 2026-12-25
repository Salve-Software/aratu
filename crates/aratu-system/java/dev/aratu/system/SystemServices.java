package dev.aratu.system;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.util.Log;

import java.io.File;

/** Links, sharing and the clipboard, for native code. What shows anything is on the main thread. */
final class SystemServices {
    private SystemServices() {}

    static void openUrl(Activity activity, String url) {
        start(activity, new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
    }

    // Every phone has a browser, and the system does not tell of it unless the manifest asks.
    static boolean canOpenUrl(Context context, String url) {
        Uri address = Uri.parse(url).normalizeScheme();
        Intent intent = new Intent(Intent.ACTION_VIEW, address);
        String scheme = String.valueOf(address.getScheme());
        return scheme.equals("https") || scheme.equals("http")
                || intent.resolveActivity(context.getPackageManager()) != null;
    }

    static void shareText(Activity activity, String text) {
        Intent intent = new Intent(Intent.ACTION_SEND);
        intent.setType("text/plain");
        intent.putExtra(Intent.EXTRA_TEXT, text);
        start(activity, Intent.createChooser(intent, null));
    }

    static void shareFile(Activity activity, String path) {
        Uri uri = SharedFiles.uriOf(activity, new File(path));
        Intent intent = new Intent(Intent.ACTION_SEND);
        intent.setType(SharedFiles.typeOf(path));
        intent.putExtra(Intent.EXTRA_STREAM, uri);
        intent.setClipData(ClipData.newRawUri(null, uri));
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        start(activity, Intent.createChooser(intent, null));
    }

    private static void start(Activity activity, Intent intent) {
        try {
            activity.startActivity(intent);
        } catch (ActivityNotFoundException missing) {
            Log.w("Aratu", "no app for " + intent, missing);
        }
    }

    static void copy(Activity activity, String text) {
        clipboardOf(activity).setPrimaryClip(ClipData.newPlainText(null, text));
    }

    static String paste(Activity activity) {
        ClipData clip = clipboardOf(activity).getPrimaryClip();
        boolean isEmpty = clip == null || clip.getItemCount() == 0;
        return isEmpty ? null : clip.getItemAt(0).coerceToText(activity).toString();
    }

    private static ClipboardManager clipboardOf(Activity activity) {
        return activity.getSystemService(ClipboardManager.class);
    }
}
