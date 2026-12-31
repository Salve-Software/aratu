package dev.aratu.tests;

import android.os.Build;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Drives the `form` example in an activity of another app, which has a button of its own. */
public final class HostTest extends AppTest {
    private static final String NAME = "Ana";
    private static final boolean BRINGS_KEYBOARD_BACK =
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.S;

    public HostTest() {
        super("dev.aratu.hosted");
    }

    @Override
    protected void runTests() {
        openApp();
        waitFor("the form", this::field);
        String threads = shell("ps -T -o CMD -p " + shell("pidof " + app).trim());
        check("the app has no thread of its own", !threads.contains("aratu-app"));
        tap(boundsOf(waitFor("the button of the activity", () -> findText("Host 0"))));
        waitFor("a tap on it", () -> findText("Host 1"));
        check("it gets the touches on it", true);
        tap(boundsOf(field()));
        waitFor("the focus", () -> field().isFocused() ? field() : null);
        check("and the app gets the others", true);
        write(field(), NAME);

        findText("Dialog").performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("a dialog drawn by the GPU", () -> findText("Drawn by the GPU"));
        check("dialogs are drawn by the GPU", true);
        press(KeyEvent.KEYCODE_BACK);

        waitFor("the button", () -> findText("Host 1"))
                .performAction(AccessibilityNodeInfo.ACTION_LONG_CLICK);
        waitFor("another activity", () -> findText("Host 0"));
        expect("its app starts with nothing written", "Your name");
        press(KeyEvent.KEYCODE_BACK);
        waitFor("the first activity", () -> findText("Host 1"));
        expect("where the app has what it had", NAME);
        if (BRINGS_KEYBOARD_BACK) {
            readAllWindows();
            waitFor("its keyboard", () -> keyboard() == null ? null : field());
            press(KeyEvent.KEYCODE_BACK);
            waitFor("the keyboard to go", () -> keyboard() == null ? field() : null);
            check("and its keyboard, which goes back first", findText("Host 1") != null);
        }

        SystemClock.sleep(SETTLING_MILLIS);
        press(KeyEvent.KEYCODE_BACK);
        waitFor("the way out", () -> {
            AccessibilityNodeInfo root = ui.getRootInActiveWindow();
            return root == null || app.contentEquals(root.getPackageName()) ? null : root;
        });
        comeBackToApp();
        waitFor("a new activity", () -> findText("Host 0"));
        write(waitFor("the form again", this::field), NAME);
        expect("with an app that works as the first", NAME);
    }

    private AccessibilityNodeInfo field() {
        return findFirst(AccessibilityNodeInfo::isEditable);
    }

    private void expect(String what, String text) {
        waitFor(what, () -> field() != null && textOf(field()).equals(text) ? field() : null);
        check(what, true);
    }
}
