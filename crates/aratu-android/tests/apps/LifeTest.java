package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.app.UiAutomation;
import android.content.Intent;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;

/** Turns the `form` example, leaves it, ends its process and starts it anew. */
public final class LifeTest extends AppTest {
    private static final String NAME = "Ana";
    private static final long LEAVING_MILLIS = 1_500;

    public LifeTest() {
        super("dev.aratu.form");
    }

    @Override
    protected void runTests() {
        openApp();
        write(NAME);
        expect("what is written is there", NAME);
        try {
            turn(UiAutomation.ROTATION_FREEZE_90, true);
            turn(UiAutomation.ROTATION_FREEZE_0, false);
        } finally {
            ui.setRotation(UiAutomation.ROTATION_UNFREEZE);
        }

        leave();
        comeBack();
        expect("and after the app was away", NAME);

        String process = shell("pidof " + app);
        leave();
        shell("am kill " + app);
        check("the system ends the process", shell("pidof " + app).isEmpty());
        comeBack();
        expect("and after the system ended the process", NAME);
        check("in another process", !shell("pidof " + app).equals(process));

        process = shell("pidof " + app);
        openApp();
        expect("another activity starts with nothing written", "Your name");
        check("in the same process", shell("pidof " + app).equals(process));
        write(NAME);
        expect("and is written in as the first one", NAME);
    }

    private void turn(int rotation, boolean isOnItsSide) {
        ui.setRotation(rotation);
        waitFor(isOnItsSide ? "a wide screen" : "a tall screen", () -> {
            AccessibilityNodeInfo field = field();
            AccessibilityNodeInfo root = ui.getRootInActiveWindow();
            if (field == null || root == null) {
                return null;
            }
            Rect screen = boundsOf(root);
            boolean isWide = screen.width() > screen.height();
            boolean fills = boundsOf(field).width() > screen.width() / 2;
            return isWide == isOnItsSide && fills ? field : null;
        });
        expect(isOnItsSide ? "and with the screen on its side" : "and with it upright", NAME);
    }

    private void leave() {
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        SystemClock.sleep(LEAVING_MILLIS);
    }

    private void comeBack() {
        getContext().startActivity(new Intent(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_LAUNCHER)
                .setClassName(app, "dev.aratu.AratuActivity")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    private AccessibilityNodeInfo field() {
        return findFirst(AccessibilityNodeInfo::isEditable);
    }

    private void write(String text) {
        Bundle written = new Bundle();
        written.putCharSequence(
                AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text);
        waitFor("the field", this::field)
                .performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, written);
    }

    private void expect(String what, String text) {
        waitFor(what, () -> {
            AccessibilityNodeInfo field = field();
            return field != null && textOf(field).equals(text) ? field : null;
        });
        check(what, true);
    }
}
