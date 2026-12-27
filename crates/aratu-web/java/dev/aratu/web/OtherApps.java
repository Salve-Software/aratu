package dev.aratu.web;

import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.webkit.URLUtil;

import java.net.URISyntaxException;
import java.util.function.Consumer;

/** What a page has another app do: open a link that is not for a page, and choose files. */
final class OtherApps {
    private static final String PAGE_WITHOUT_THE_APP = "browser_fallback_url";

    private OtherApps() {}

    // A page may only open what an app offers to all pages, and never a part of this one.
    static void open(Context context, String link, Consumer<String> showInstead) {
        Intent intent;
        try {
            intent = Intent.parseUri(link, Intent.URI_INTENT_SCHEME);
        } catch (URISyntaxException invalid) {
            return;
        }
        intent.addCategory(Intent.CATEGORY_BROWSABLE);
        intent.setComponent(null);
        intent.setSelector(null);
        try {
            context.startActivity(intent);
        } catch (ActivityNotFoundException | SecurityException noSuchApp) {
            String page = intent.getStringExtra(PAGE_WITHOUT_THE_APP);
            if (URLUtil.isNetworkUrl(page)) {
                showInstead.accept(page);
            }
        }
    }

    // `FileChooserParams.parseResult` reads one file, and several are in the clip.
    static Uri[] filesIn(Intent chosen) {
        ClipData clip = chosen == null ? null : chosen.getClipData();
        if (clip == null) {
            Uri file = chosen == null ? null : chosen.getData();
            return file == null ? null : new Uri[] {file};
        }
        Uri[] files = new Uri[clip.getItemCount()];
        for (int index = 0; index < files.length; index++) {
            files[index] = clip.getItemAt(index).getUri();
        }
        return files;
    }
}
