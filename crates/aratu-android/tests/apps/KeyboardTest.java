package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.graphics.Rect;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;

/** Shows and hides the keyboard of the `chat` example, whose field goes up and down with it. */
public final class KeyboardTest extends AppTest {
    private static final int MOST_UNDER_FIELD = 160;
    private static final int LATEST_BACK_MILLIS = 320;
    private static final int STEP_MILLIS = 40;

    public KeyboardTest() {
        super("dev.aratu.chat");
    }

    @Override
    protected void runTests() {
        readAllWindows();
        startApp();
        click(waitFor("the field", this::field));
        waitForKeyboard("the keyboard comes up as the app opens, under the field", true);
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
        waitForKeyboard("it leaves as the user goes back, and the field goes down with it", false);

        click(field());
        waitForKeyboard("it comes back as the field is pressed", true);
        press("Emoji");
        waitForKeyboard("it leaves as the app hides it", false);
        check("the field has the focus", field().isFocused());
        press("👍");
        waitFor("the emoji", () -> textOf(field()).equals("👍") ? field() : null);
        waitForKeyboard("an emoji gets to it, with no keyboard", false);

        press("Keyboard");
        waitForKeyboard("the app shows it", true);
        press("Emoji");
        waitForKeyboard("and hides it again", false);
        testHurriedUser();
    }

    private void testHurriedUser() {
        String process = shell("pidof " + app);
        for (int millis = 0; millis <= LATEST_BACK_MILLIS; millis += STEP_MILLIS) {
            click(field());
            waitFor("the keyboard", () -> keyboard() == null ? null : field());
            SystemClock.sleep(millis);
            ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
            waitForKeyboard("it turns round, " + millis + " ms into its way up", false);
        }
        checkEquals("the app is the same", process, shell("pidof " + app));
    }

    private AccessibilityNodeInfo field() {
        return findFirst(AccessibilityNodeInfo::isEditable);
    }

    private void press(String button) {
        click(waitFor(button, () -> findText(button)));
    }

    private static void click(AccessibilityNodeInfo node) {
        node.performAction(AccessibilityNodeInfo.ACTION_CLICK);
    }

    private void waitForKeyboard(String what, boolean isShown) {
        waitFor(what, () -> {
            AccessibilityNodeInfo field = field();
            Rect keyboard = keyboard();
            Rect screen = boundsOf(ui.getRootInActiveWindow());
            int under = (isShown && keyboard != null ? keyboard.top : screen.bottom)
                    - boundsOf(field).bottom;
            boolean isInPlace = under >= 0 && under < MOST_UNDER_FIELD;
            return isInPlace && (keyboard != null) == isShown ? field : null;
        });
        check(what, true);
    }
}
