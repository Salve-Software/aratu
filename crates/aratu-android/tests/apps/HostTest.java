package dev.aratu.tests;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Drives the `form` example in an activity of another app, which has a button of its own. */
public final class HostTest extends AppTest {
    private static final String NAME = "Ana";

    public HostTest() {
        super("dev.aratu.hosted");
    }

    @Override
    protected void runTests() {
        openApp();
        waitFor("the form", this::field);
        String threads = shell("ps -T -o CMD -p " + shell("pidof " + app).trim());
        check("the app has no thread of its own", !threads.contains("aratu-app"));
        tap(waitFor("the button of the activity", () -> findText("Host 0")));
        waitFor("a tap on it", () -> findText("Host 1"));
        check("it gets the touches on it", true);
        tap(field());
        waitFor("the focus", () -> field().isFocused() ? field() : null);
        check("and the app gets the others", true);
        write(field(), NAME);

        waitFor("the button", () -> findText("Host 1"))
                .performAction(AccessibilityNodeInfo.ACTION_LONG_CLICK);
        waitFor("another activity", () -> findText("Host 0"));
        expect("its app starts with nothing written", "Your name");
        press(KeyEvent.KEYCODE_BACK);
        waitFor("the first activity", () -> findText("Host 1"));
        expect("where the app has what it had", NAME);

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

    private void tap(AccessibilityNodeInfo node) {
        Rect bounds = boundsOf(node);
        long start = SystemClock.uptimeMillis();
        send(MotionEvent.ACTION_DOWN, start, bounds.exactCenterX(), bounds.exactCenterY());
        SystemClock.sleep(50);
        send(MotionEvent.ACTION_UP, start, bounds.exactCenterX(), bounds.exactCenterY());
    }

    private void expect(String what, String text) {
        waitFor(what, () -> field() != null && textOf(field()).equals(text) ? field() : null);
        check(what, true);
    }
}
