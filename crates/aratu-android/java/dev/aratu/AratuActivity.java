package dev.aratu;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager.NameNotFoundException;
import android.os.Build;
import android.os.Bundle;

/**
 * The activity of an app that needs no other. An app around it opens it with {@link #intent}, and it
 * closes at the first answer. See {@link AratuDelegate} for an activity of your own.
 */
public final class AratuActivity extends Activity {
    private static final String VALUE = "aratu.value";
    private static final String ANSWER = "aratu.answer";

    private final AratuDelegate delegate = new AratuDelegate(this);

    /**
     * Returns whether the phone can show the app. An app that other phones have too asks before it
     * opens it: the native library is for Android 11 and later, on processors of 64 bits.
     */
    public static boolean isSupported(Context context) {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && AppManifest.hasLibrary(context);
    }

    /** Returns what opens the app with a value, as {@link AratuDelegate#setValue} takes it. */
    public static Intent intent(Context context, Object value) {
        return new Intent(context, AratuActivity.class)
                .putExtra(VALUE, value == null ? null : Around.write(value));
    }

    /**
     * Returns the answer of the app, from what {@code onActivityResult} gets. It is null if the user
     * went back without one.
     */
    public static Object answerOf(Intent result) {
        String answer = result == null ? null : result.getStringExtra(ANSWER);
        return answer == null ? null : Around.read(answer);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (getIntent().hasExtra(VALUE) && !isOpenToOtherApps()) {
            String value = getIntent().getStringExtra(VALUE);
            delegate.setValue(value == null ? null : Around.read(value));
            delegate.setOnAnswer(this::finishWith);
        }
        delegate.setOnAppearanceChanged(isDark -> setTheme(isDark
                ? android.R.style.Theme_DeviceDefault_NoActionBar
                : android.R.style.Theme_DeviceDefault_Light_NoActionBar));
        delegate.onCreate(state);
    }

    private boolean isOpenToOtherApps() {
        try {
            return getPackageManager().getActivityInfo(getComponentName(), 0).exported;
        } catch (NameNotFoundException missing) {
            throw new IllegalStateException(missing);
        }
    }

    private void finishWith(Object answer) {
        String written = answer == null ? null : Around.write(answer);
        setResult(RESULT_OK, new Intent().putExtra(ANSWER, written));
        finish();
    }

    @Override
    public Object getSystemService(String name) {
        return delegate.getSystemService(name, super.getSystemService(name));
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        delegate.onNewIntent(intent);
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        delegate.onActivityResult(code, result, data);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] answers) {
        super.onRequestPermissionsResult(code, names, answers);
        delegate.onRequestPermissionsResult(code, names, answers);
    }
}
