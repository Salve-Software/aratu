package dev.aratu.hosted;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.FrameLayout;

import dev.aratu.AratuActivity;
import dev.aratu.AratuDelegate;

import java.util.Map;

/**
 * An activity that is not of Aratu, with buttons of its own over the app: one counts, shows what the
 * app answers, and opens another activity by a long press, one opens a dialog, and one the app in the
 * activity that comes with it. It is dark whatever the system is.
 */
public final class HostActivity extends Activity {
    private static final int BUTTON_WIDTH_DP = 96;
    private static final int BUTTON_HEIGHT_DP = 40;
    private static final int PICK = 1;
    private static final Map<String, Boolean> WISH = Map.of("picks", true);

    private final AratuDelegate delegate = new AratuDelegate(this);
    private Button counter;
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
        delegate.setValue(WISH);
        delegate.onCreate(state);
        addButton("Dialog", Gravity.START).setOnClickListener(view -> openDialog());
        addButton("Pick", Gravity.CENTER_HORIZONTAL).setOnClickListener(
                view -> startActivityForResult(AratuActivity.intent(this, WISH), PICK));
        counter = addButton("Host 0", Gravity.END);
        counter.setOnClickListener(view -> counter.setText("Host " + ++taps));
        counter.setOnLongClickListener(view -> {
            startActivity(new Intent(this, HostActivity.class));
            return true;
        });
        delegate.setOnAnswer(answer -> counter.setText("Host " + answer));
    }

    private Button addButton(String text, int side) {
        Button button = new Button(this);
        button.setText(text);
        float density = getResources().getDisplayMetrics().density;
        FrameLayout.LayoutParams place = new FrameLayout.LayoutParams(
                Math.round(BUTTON_WIDTH_DP * density), Math.round(BUTTON_HEIGHT_DP * density),
                Gravity.BOTTOM | side);
        addContentView(button, place);
        button.setOnApplyWindowInsetsListener((view, insets) -> {
            place.bottomMargin = insets.getInsets(WindowInsets.Type.tappableElement()).bottom;
            view.setLayoutParams(place);
            return insets;
        });
        return button;
    }

    private void openDialog() {
        AlertDialog dialog = new AlertDialog.Builder(this).setMessage("Not drawn").show();
        View window = dialog.getWindow().getDecorView();
        window.post(() -> dialog.setMessage(
                window.isHardwareAccelerated() ? "Drawn by the GPU" : "Drawn by the processor"));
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
        if (code == PICK) {
            counter.setText("Picked " + AratuActivity.answerOf(data));
            return;
        }
        delegate.onActivityResult(code, result, data);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] answers) {
        super.onRequestPermissionsResult(code, names, answers);
        delegate.onRequestPermissionsResult(code, names, answers);
    }
}
