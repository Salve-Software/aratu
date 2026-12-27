package dev.aratu.tests;

import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Chooses a note of the `notes` example for the activity of another app, which asks for one. */
public final class AnswerTest extends NotesTest {
    public AnswerTest() {
        super("dev.aratu.hosted");
    }

    @Override
    protected void runTests() {
        String title = "Tides " + SystemClock.uptimeMillis();
        openApp();
        writeNote(title);
        choose(title);
        waitFor("the answer", () -> findText("Host " + title));
        check("the activity gets the note that was chosen", true);
        check("and the app stays until the activity closes it", findText("New note") != null);

        openToPick();
        choose(title);
        waitFor("the answer to the intent", () -> findText("Picked " + title));
        check("the activity of the app closes with what was chosen", true);
        openToPick();
        press(KeyEvent.KEYCODE_BACK);
        waitFor("no answer", () -> findText("Picked null"));
        check("and with nothing if the user goes back", true);
    }

    private void openToPick() {
        findText("Pick").performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("the app without the buttons", () ->
                findText("Pick") == null ? findText("New note") : null);
    }
}
