package dev.aratu.tests;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Writes into the field of the system in the `views` example, which has the keyboard as in any other app. */
public final class FieldTest extends AppTest {
    private static final String[] HEADINGS = {"A longer page", "Output", "Name"};
    private static final String NAME = "Kitchen";
    private static final int HIGH = 160;

    public FieldTest() {
        super("dev.aratu.views");
    }

    @Override
    protected void runTests() {
        readAllWindows();
        PlainKeyboard.during(this, () -> {
            openApp();
            for (String heading : HEADINGS) {
                raise(heading);
            }
            tapField();
            check("a touch shows the keyboard", true);
            PlainKeyboard.write(NAME);
            waitFor("what is typed", this::written);
            PlainKeyboard.pressEnter();
            waitFor("no keyboard", () -> keyboard() == null ? field() : null);
            check("the key that ends it hides the keyboard", true);
            tapField();
            check("another touch shows it again", true);
            press(KeyEvent.KEYCODE_BACK);
            waitFor("no keyboard", () -> keyboard() == null ? field() : null);
            check("and the way back hides it, and leaves the text", written() != null);
        });
    }

    private void raise(String heading) {
        Rect place = boundsOf(waitFor(heading, () -> findText(heading)));
        drag(place.centerX(), place.centerY(), 0, toPixels(HIGH) - place.centerY(), true);
        SystemClock.sleep(SETTLING_MILLIS);
    }

    private void tapField() {
        tap(boundsOf(waitFor("the field", this::field)));
        waitFor("the keyboard", () -> keyboard() == null ? null : field());
    }

    private AccessibilityNodeInfo written() {
        AccessibilityNodeInfo field = field();
        return field != null && textOf(field).equals(NAME) ? field : null;
    }

    private AccessibilityNodeInfo field() {
        return findFirst(AccessibilityNodeInfo::isEditable);
    }
}
