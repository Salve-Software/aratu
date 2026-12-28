package dev.aratu;

import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Context;
import android.text.Spanned;
import android.util.Log;

/** The clipboard: a text, and the same as HTML for who shows its styles. */
final class Clipboard {
    private Clipboard() {}

    static void write(Context context, String text, String html) {
        ClipData clip = html == null
                ? ClipData.newPlainText(null, text)
                : ClipData.newHtmlText(null, text, html);
        try {
            of(context).setPrimaryClip(clip);
        } catch (RuntimeException tooLong) {
            Log.w("Aratu", "cannot copy as much as this", tooLong);
            if (html != null) {
                write(context, text, null);
            }
        }
    }

    static String read(Context context) {
        ClipData.Item item = hasText(context) ? firstItem(context) : null;
        return item == null ? null : item.coerceToText(context).toString();
    }

    static String readHtml(Context context) {
        ClipData.Item item = hasText(context) ? firstItem(context) : null;
        boolean hasStyles = item != null
                && (item.getHtmlText() != null || item.getText() instanceof Spanned);
        return hasStyles ? item.coerceToHtmlText(context) : null;
    }

    static boolean hasText(Context context) {
        ClipDescription clip = of(context).getPrimaryClipDescription();
        return clip != null && clip.hasMimeType("text/*");
    }

    private static ClipData.Item firstItem(Context context) {
        ClipData clip = of(context).getPrimaryClip();
        return clip == null || clip.getItemCount() == 0 ? null : clip.getItemAt(0);
    }

    private static ClipboardManager of(Context context) {
        return context.getSystemService(ClipboardManager.class);
    }
}
