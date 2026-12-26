package dev.aratu.hosted;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.os.Bundle;
import android.view.Gravity;
import android.view.Window;
import android.widget.Button;
import android.widget.FrameLayout;

import dev.aratu.AratuDelegate;

/**
 * An activity that is not of Aratu, with a button of its own over the app. A long press on it opens
 * another one. It is dark whatever the system is.
 */
public final class HostActivity extends Activity {
    private static final int BUTTON_WIDTH_DP = 96;
    private static final int BUTTON_HEIGHT_DP = 40;

    private final AratuDelegate delegate = new AratuDelegate(this);
    private int taps;

    // As an app does that lets its user choose a theme.
    @Override
    protected void attachBaseContext(Context base) {
        super.attachBaseContext(base);
        Configuration dark = new Configuration();
        dark.uiMode = Configuration.UI_MODE_NIGHT_YES;
        applyOverrideConfiguration(dark);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(null);
        requestWindowFeature(Window.FEATURE_NO_TITLE);
        delegate.onCreate(state);
        addButton();
    }

    private void addButton() {
        Button button = new Button(this);
        button.setText("Host 0");
        button.setOnClickListener(view -> button.setText("Host " + ++taps));
        button.setOnLongClickListener(view -> {
            startActivity(new Intent(this, HostActivity.class));
            return true;
        });
        float density = getResources().getDisplayMetrics().density;
        addContentView(button, new FrameLayout.LayoutParams(
                Math.round(BUTTON_WIDTH_DP * density), Math.round(BUTTON_HEIGHT_DP * density),
                Gravity.BOTTOM | Gravity.END));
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
