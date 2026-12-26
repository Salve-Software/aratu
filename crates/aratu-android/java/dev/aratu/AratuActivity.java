package dev.aratu;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;

/** The activity of an app that needs no other. See {@link AratuDelegate}. */
public final class AratuActivity extends Activity {
    private final AratuDelegate delegate = new AratuDelegate(this);

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        delegate.onCreate(state);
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
