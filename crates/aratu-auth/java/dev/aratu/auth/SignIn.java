package dev.aratu.auth;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;

import dev.aratu.AratuDelegate;
import dev.aratu.KeptAsk;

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

    private final AratuDelegate app;
    private final Consumer<String> onDone;
    private final Consumer<String> onLink = this::finish;
    private boolean isDone;

    private SignIn(AratuDelegate app, Consumer<String> onDone) {
        this.app = app;
        this.onDone = onDone;
    }

    static void start(Activity activity, String url, String scheme, KeptAsk ask,
            Consumer<String> onDone) {
        AratuDelegate app = AratuDelegate.of(activity);
        SignIn signIn = new SignIn(app, onDone);
        app.interceptLinks(scheme, ask, signIn.onLink);
        if (signIn.isDone) {
            return;
        }
        Bundle extras = new Bundle();
        extras.putBinder(CUSTOM_TAB, null);
        extras.putBoolean(AUTH_TAB, true);
        extras.putString(REDIRECT_SCHEME, scheme);
        Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(url)).putExtras(extras);
        app.startForResult(intent, ask, null, null, (result, note) -> signIn.returned(result));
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
            app.stopInterceptingLinks(onLink);
            onDone.accept(link);
        }
    }
}
