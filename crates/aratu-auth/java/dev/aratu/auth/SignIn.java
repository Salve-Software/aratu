package dev.aratu.auth;

import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;

import dev.aratu.AratuActivity;

import java.util.function.Consumer;

/**
 * Opens the page to sign in as a tab of the browser over the app. Chrome 137 and later return the
 * last link as a result; the others open it, and then the app has to list its scheme.
 */
final class SignIn {
    private static final String CUSTOM_TAB = "android.support.customtabs.extra.SESSION";
    private static final String AUTH_TAB = "androidx.browser.auth.extra.LAUNCH_AUTH_TAB";
    private static final String REDIRECT_SCHEME = "androidx.browser.auth.extra.REDIRECT_SCHEME";
    private static final long WAIT_FOR_LINK_MILLIS = 500;

    private final AratuActivity activity;
    private final Consumer<String> onDone;
    private boolean isDone;

    private SignIn(AratuActivity activity, Consumer<String> onDone) {
        this.activity = activity;
        this.onDone = onDone;
    }

    static void start(AratuActivity activity, String url, String scheme, Consumer<String> onDone) {
        SignIn signIn = new SignIn(activity, onDone);
        activity.interceptLinks(scheme, signIn::finish);
        Bundle extras = new Bundle();
        extras.putBinder(CUSTOM_TAB, null);
        extras.putBoolean(AUTH_TAB, true);
        extras.putString(REDIRECT_SCHEME, scheme);
        Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(url)).putExtras(extras);
        activity.startForResult(intent, signIn::returned);
    }

    private void returned(Intent result) {
        if (result != null) {
            finish(result.getDataString());
        } else {
            new Handler(Looper.getMainLooper())
                    .postDelayed(() -> finish(null), WAIT_FOR_LINK_MILLIS);
        }
    }

    private void finish(String link) {
        if (!isDone) {
            isDone = true;
            activity.interceptLinks(null, null);
            onDone.accept(link);
        }
    }
}
