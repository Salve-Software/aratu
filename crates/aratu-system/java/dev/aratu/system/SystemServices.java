package dev.aratu.system;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.provider.CalendarContract;
import android.provider.CalendarContract.Events;
import android.util.Log;
import android.view.WindowManager;

import dev.aratu.AratuDelegate;
import dev.aratu.KeptAsk;

import java.io.File;
import java.util.function.Consumer;

/**
 * Links, sharing, the clipboard, the calendar and a screen that stays on, for native code. What shows
 * anything is on the main thread.
 */
final class SystemServices {
    private SystemServices() {}

    static boolean openUrl(Activity activity, String url) {
        Uri address = Uri.parse(url).normalizeScheme();
        return start(activity, new Intent(Intent.ACTION_VIEW, address));
    }

    static boolean openFile(Activity activity, String path) {
        File file = new File(path);
        return file.exists() && start(activity, new Intent(Intent.ACTION_VIEW)
                .setDataAndType(SharedFiles.uriOf(activity, file), SharedFiles.typeOf(path))
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
    }

    // Every phone has a browser, and the system does not tell of it unless the manifest asks.
    static boolean canOpenUrl(Context context, String url) {
        Uri address = Uri.parse(url).normalizeScheme();
        Intent intent = new Intent(Intent.ACTION_VIEW, address);
        String scheme = String.valueOf(address.getScheme());
        return scheme.equals("https") || scheme.equals("http")
                || intent.resolveActivity(context.getPackageManager()) != null;
    }

    static void keepAwake(Activity activity, boolean isOn) {
        int flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON;
        activity.getWindow().setFlags(isOn ? flag : 0, flag);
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

    private static boolean start(Activity activity, Intent intent) {
        try {
            activity.startActivity(intent);
            return true;
        } catch (ActivityNotFoundException | SecurityException refused) {
            Log.w("Aratu", "no app for " + intent, refused);
            return false;
        }
    }

    static void addToCalendar(Activity activity, String[] texts, long[] times, boolean isAllDay,
            KeptAsk ask, Consumer<Boolean> onDone) {
        Intent intent = new Intent(Intent.ACTION_INSERT, Events.CONTENT_URI)
                .putExtra(Events.TITLE, texts[0])
                .putExtra(Events.EVENT_LOCATION, texts[1])
                .putExtra(Events.DESCRIPTION, texts[2])
                .putExtra(CalendarContract.EXTRA_EVENT_BEGIN_TIME, times[0])
                .putExtra(CalendarContract.EXTRA_EVENT_END_TIME, times[1])
                .putExtra(CalendarContract.EXTRA_EVENT_ALL_DAY, isAllDay);
        boolean[] isShown = {ask != null && ask.isAgain};
        AratuDelegate.of(activity).startForResult(intent, ask, null, null,
                (back, note) -> onDone.accept(isShown[0]));
        isShown[0] = true;
    }

    static void openStorePage(Activity activity) {
        String page = "details?id=" + activity.getPackageName();
        if (!openUrl(activity, "market://" + page)) {
            openUrl(activity, "https://play.google.com/store/apps/" + page);
        }
    }

    static void copy(Activity activity, String text) {
        clipboardOf(activity).setPrimaryClip(ClipData.newPlainText(null, text));
    }

    static void copyFile(Activity activity, String path) {
        Uri uri = SharedFiles.uriOf(activity, new File(path));
        ClipData clip = ClipData.newUri(activity.getContentResolver(), null, uri);
        clipboardOf(activity).setPrimaryClip(clip);
    }

    // An image has the address of its file for a text.
    static String paste(Activity activity) {
        ClipData clip = clipboardOf(activity).getPrimaryClip();
        boolean hasText = clip != null && clip.getItemCount() > 0
                && clip.getDescription().hasMimeType("text/*");
        return hasText ? clip.getItemAt(0).coerceToText(activity).toString() : null;
    }

    private static ClipboardManager clipboardOf(Activity activity) {
        return activity.getSystemService(ClipboardManager.class);
    }
}
