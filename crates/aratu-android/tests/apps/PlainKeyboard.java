package dev.aratu.tests;

import android.graphics.Color;
import android.inputmethodservice.InputMethodService;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.FrameLayout;

/** A keyboard without keys, which writes what a test tells it to. The one of each phone is another. */
public final class PlainKeyboard extends InputMethodService {
    private static final String NAME = "dev.aratu.tests/.PlainKeyboard";
    private static final int HEIGHT = 240;

    private static volatile PlainKeyboard shown;

    static void during(AppTest test, Runnable steps) {
        String before = test.shell("settings get secure default_input_method").trim();
        test.shell("ime enable " + NAME);
        test.shell("ime set " + NAME);
        try {
            steps.run();
        } finally {
            test.shell("ime set " + before);
            test.shell("ime disable " + NAME);
        }
    }

    static void write(String text) {
        shown.getMainExecutor().execute(
                () -> shown.getCurrentInputConnection().commitText(text, 1));
    }

    static void pressEnter() {
        shown.getMainExecutor().execute(() -> shown.sendDefaultEditorAction(true));
    }

    @Override
    public View onCreateInputView() {
        View keys = new FrameLayout(this);
        keys.setBackgroundColor(Color.DKGRAY);
        keys.setMinimumHeight((int) (HEIGHT * getResources().getDisplayMetrics().density));
        return keys;
    }

    @Override
    public void onStartInputView(EditorInfo field, boolean isAgain) {
        shown = this;
    }
}
