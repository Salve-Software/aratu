package dev.aratu.tests;

import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Goes back in the `mail` example with the key, in an app that did not ask for the gesture. */
public final class BackKeyTest extends AppTest {
    public BackKeyTest() {
        super("dev.aratu.hosted");
    }

    @Override
    protected void runTests() {
        openApp();
        waitFor("the inbox", () -> findText("Inbox"));
        waitFor("a message", () -> findFirst(
                node -> node.isClickable() && node.getCollectionItemInfo() != null))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("the message open", () -> findText("Reply"));
        press(KeyEvent.KEYCODE_BACK);
        waitFor("the inbox again", () -> findText("Reply") == null ? findText("Inbox") : null);
        check("the key goes back in the app", true);
    }
}
