package dev.aratu.tests;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Writes into the field of the system in the `views` example, which has the keyboard as in any other app. */
public final class FieldTest extends AppTest {
    private static final String NAME = "Kitchen";
    private static final int HIGH = 240;
    private static final int HEADING_GAP = 24;

    public FieldTest() {
        super("dev.aratu.views");
    }

    @Override
    protected void runTests() {
        readAllWindows();
        PlainKeyboard.during(this, () -> {
            openApp();
            raise("A longer page");
            int before = boundsOf(waitFor("the field in its place", this::fieldInPlace)).bottom;
            tapField();
            waitFor("the keyboard over the place of the field", () ->
                    keyboard().top < before ? field() : null);
            check("a touch shows the keyboard, over the place of the field", true);
            waitFor("the field to be over it", () ->
                    boundsOf(field()).bottom < keyboard().top ? field() : null);
            check("the field comes up with it", true);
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
        tap(boundsOf(waitFor("the field in its place", this::fieldInPlace)));
        waitFor("the keyboard", () -> keyboard() == null ? null : field());
    }

    private AccessibilityNodeInfo written() {
        AccessibilityNodeInfo field = field();
        return field != null && textOf(field).equals(NAME) ? field : null;
    }

    // The system hears a moment later where a view is than where the app has drawn it.
    private AccessibilityNodeInfo fieldInPlace() {
        AccessibilityNodeInfo field = field();
        AccessibilityNodeInfo heading = findText("Name");
        boolean isInPlace = field != null && heading != null
                && Math.abs(boundsOf(field).top - boundsOf(heading).bottom) < toPixels(HEADING_GAP);
        return isInPlace ? field : null;
    }

    private AccessibilityNodeInfo field() {
        return findFirst(AccessibilityNodeInfo::isEditable);
    }
}
