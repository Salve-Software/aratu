package dev.aratu.tests;

import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;

/** Keeps a file of the `services` example in the screen that the system has for it, and picks it there. */
public final class FilesTest extends ServicesTest {
    private static final String SAVE = "android:id/button1";
    private static final long LEAVING_MILLIS = 1_500;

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
        String process = shell("pidof " + app);
        SystemClock.sleep(LEAVING_MILLIS);
        shell("am kill " + app);
        check("the system ends the process meanwhile", shell("pidof " + app).isEmpty());
        save();
        reveal("Pick files");
        check("it opens in another process", !shell("pidof " + app).equals(process));
        pick(late);
        check("and the file is whole", true);

        open("Pick files");
        waitFor("the files again", () -> inSight(node -> textOf(node).equals(name)));
        press(KeyEvent.KEYCODE_BACK);
        waitFor("the app", this::rowToPick);
        check("who picks nothing is back in the app", true);
    }

    private AccessibilityNodeInfo rowToPick() {
        return findFirst(node -> textOf(node).startsWith("Pick files"));
    }

    private void openToKeep(String name) {
        open("Keep a shopping list");
        AccessibilityNodeInfo field = waitFor("the field for a name", () ->
                inSight(AccessibilityNodeInfo::isEditable));
        checkEquals("the name of the file is proposed", "Shopping list.txt", textOf(field));
        write(field, name);
    }

    private void save() {
        waitFor("a button to save", () ->
                inSight(node -> SAVE.equals(node.getViewIdResourceName())))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
    }

    private void pick(String name) {
        open("Pick files");
        choose(waitFor("the file", () -> inSight(node -> textOf(node).equals(name))));
        waitFor("what the app got", () -> findText(name + " of 21 bytes"));
    }

    // The row around the name takes the click.
    private void choose(AccessibilityNodeInfo name) {
        AccessibilityNodeInfo row = name;
        while (row != null && !row.performAction(AccessibilityNodeInfo.ACTION_CLICK)) {
            row = row.getParent();
        }
        check("a row takes the click", row != null);
    }

    private AccessibilityNodeInfo inSight(Predicate<AccessibilityNodeInfo> predicate) {
        AccessibilityNodeInfo root = ui.getRootInActiveWindow();
        if (root == null || app.contentEquals(root.getPackageName())) {
            return null;
        }
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        collect(root, predicate, found);
        return found.isEmpty() ? null : found.get(0);
    }
}
