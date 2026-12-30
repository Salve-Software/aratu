package dev.aratu.tests;

import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Keeps a file of the `services` example in the screen that the system has for it, and picks it there. */
public final class FilesTest extends ServicesTest {
    private static final String SAVE = "android:id/button1";

    @Override
    protected void runTests() {
        String name = "List " + SystemClock.uptimeMillis() + ".txt";
        openApp();
        openToKeep(name);
        save();
        waitFor("the app, which is told", () -> findText("Kept"));
        check("a file is kept where the user likes", true);
        pick(name);
        check("and picked again, under its name", true);

        String late = "Late " + name;
        openToKeep(late);
        String process = endProcess();
        save();
        reveal("Pick files");
        check("it opens in another process", !shell("pidof " + app).equals(process));
        pick(late);
        check("and the file is whole", true);

        open("Pick files");
        waitFor("the files once more", () -> fileNamed(late));
        endProcess();
        choose(fileNamed(late));
        waitFor("the app in another process", () -> findText(late + " of 21 bytes"));
        check("what was picked meanwhile is there", true);

        open("Pick files");
        waitFor("the files again", () -> fileNamed(name));
        press(KeyEvent.KEYCODE_BACK);
        waitFor("the app", this::rowToPick);
        check("who picks nothing is back in the app", true);

        open("Look at a letter");
        openWith("A letter opener");
        waitFor("the letter", () -> overTheApp(
                node -> textOf(node).equals("Dear Ana, the boat is ready.")));
        check("another app reads a letter that it is shown", true);
    }

    private AccessibilityNodeInfo fileNamed(String name) {
        return overTheApp(node -> textOf(node).equals(name));
    }

    private AccessibilityNodeInfo rowToPick() {
        return findFirst(node -> textOf(node).startsWith("Pick files"));
    }

    private void openToKeep(String name) {
        open("Keep a shopping list");
        AccessibilityNodeInfo field = waitFor("the field for a name", () ->
                overTheApp(AccessibilityNodeInfo::isEditable));
        checkEquals("the name of the file is proposed", "Shopping list.txt", textOf(field));
        write(field, name);
    }

    private void save() {
        waitFor("a button to save", () ->
                overTheApp(node -> SAVE.equals(node.getViewIdResourceName())))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
    }

    private void pick(String name) {
        open("Pick files");
        choose(waitFor("the file", () -> fileNamed(name)));
        waitFor("what the app got", () -> findText(name + " of 21 bytes"));
    }
}
