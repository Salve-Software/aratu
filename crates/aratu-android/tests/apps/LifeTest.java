package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.app.UiAutomation;
import android.graphics.Rect;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;

import java.util.Arrays;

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

        check("the thread that draws runs ahead of others", runsAhead("aratu-render"));
        check("and so does that of the app", isHosted() || runsAhead("aratu-app"));
        leave();
        check("but not while it is away", !runsAhead("aratu-app"));
        comeBackToApp();
        expect("and after the app was away", NAME);
        check("then it does again", isHosted() || runsAhead("aratu-app"));

        String process = shell("pidof " + app);
        leave();
        shell("am kill " + app);
        check("the system ends the process", shell("pidof " + app).isEmpty());
        comeBackToApp();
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

    private boolean runsAhead(String thread) {
        String threads = shell("ps -T -o NI,CMD -p " + shell("pidof " + app).trim());
        return Arrays.stream(threads.split("\n")).anyMatch(line -> line.trim().matches("-10 +" + thread));
    }

    private AccessibilityNodeInfo field() {
        return findFirst(AccessibilityNodeInfo::isEditable);
    }

    private void write(String text) {
        write(waitFor("the field", this::field), text);
    }

    private void expect(String what, String text) {
        waitFor(what, () -> {
            AccessibilityNodeInfo field = field();
            return field != null && textOf(field).equals(text) ? field : null;
        });
        check(what, true);
    }
}
