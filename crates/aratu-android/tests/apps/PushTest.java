package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.view.accessibility.AccessibilityNodeInfo;

import java.util.ArrayList;
import java.util.List;

/**
 * Sends the {@code push} example what Google Play services would, in its own name, which a phone lets the
 * shell do for an app in development: while it is open, away and ended.
 */
public final class PushTest extends AppTest {
    private static final String RECEIVER = "com.google.firebase.iid.FirebaseInstanceIdReceiver";
    private static final String AT_BERTH = "At berth 7, until the tide turns.";
    private static final int JOB_EVERY_SO_OFTEN = 0x41720100;

    // The SDK takes no second message with the same number.
    private int sent;

    public PushTest() {
        super("dev.aratu.push");
    }

    @Override
    protected void runTests() {
        shell("pm grant " + app + " android.permission.POST_NOTIFICATIONS");
        shell("cmd statusbar collapse");
        shell("am force-stop " + app);
        openApp();
        waitFor("no news", () -> findText("No news yet"));
        send("Aurora");
        waitFor("the message in the app", () -> findStart("Aurora"));
        tapInTheShade("Aurora");
        waitFor("the boat of the message", () -> findText(AT_BERTH));
        check("a message is shown while the app is open, and opens it at its link", true);

        send("Aurora");
        send("Boreas");
        tapInTheShade("Boreas");
        waitFor("the other boat", () -> findText("Boreas"));
        check("nobody is told of the boat that they look at", inTheShade("Aurora") == null);

        leave();
        send("Ceres");
        tapInTheShade("Ceres");
        waitFor("the boat after a while away", () -> findText("Ceres"));
        check("one that comes while the app is away opens it at its link", true);

        end();
        send("Dione");
        tapInTheShade("Dione");
        waitFor("the boat after the end", () -> findText("Dione"));
        check("one that comes after the app has ended starts it at its link", true);

        openApp();
        sendWith("--es tide high");
        waitFor("the tide in the app", () -> findStart("The tide is high"));
        leave();
        sendWith("--es tide low");
        openTheShadeFor("The tide is low");
        check("one for the app alone has it work while it is away", true);

        shell("cmd statusbar collapse");
        end();
        sendWith("--es tide high");
        openTheShadeFor("The tide is high");
        check("one for the app alone has it work without a screen", true);

        shell("cmd statusbar collapse");
        openApp();
        end();
        check("an app that opens takes its notifications away", isShadeWithout("The tide is "));
        shell("cmd jobscheduler run -f " + app + " " + JOB_EVERY_SO_OFTEN);
        openTheShadeFor("The tide is ");
        check("the time has it work without a screen", true);
        shell("cmd statusbar collapse");
    }

    private boolean isShadeWithout(String start) {
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_NOTIFICATIONS);
        becomesIdle(SETTLING_MILLIS);
        boolean isWithout = inTheShade(start) == null;
        shell("cmd statusbar collapse");
        becomesIdle(SETTLING_MILLIS);
        return isWithout;
    }

    private void leave() {
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        waitFor("the app to go away", () -> {
            AccessibilityNodeInfo root = ui.getRootInActiveWindow();
            return root == null || app.contentEquals(root.getPackageName()) ? null : root;
        });
        becomesIdle(SETTLING_MILLIS);
    }

    private void end() {
        leave();
        shell("run-as " + app + " kill -9 " + shell("pidof " + app).trim());
        waitFor("its end", () -> shell("pidof " + app).isEmpty() ? ui.getRootInActiveWindow() : null);
        becomesIdle(SETTLING_MILLIS);
    }

    private void send(String boat) {
        sendWith("--es gcm.n.e 1 --es gcm.n.title " + boat + " --es gcm.n.body in"
                + " --es link aratu-push://boats/" + boat);
    }

    private void sendWith(String extras) {
        shell("run-as " + app + " am broadcast --user 0 -a com.google.android.c2dm.intent.RECEIVE -n "
                + app + "/" + RECEIVER + " --es google.message_id " + ++sent + " " + extras);
    }

    private AccessibilityNodeInfo findStart(String text) {
        return findFirst(node -> node.getText() != null && textOf(node).startsWith(text));
    }

    // One that closes takes no order to open.
    private void openTheShadeFor(String title) {
        becomesIdle(SETTLING_MILLIS);
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_NOTIFICATIONS);
        waitFor("the notification: " + title, () -> inTheShade(title));
    }

    private void tapInTheShade(String title) {
        openTheShadeFor(title);
        becomesIdle(SETTLING_MILLIS);
        AccessibilityNodeInfo shown = inTheShade(title);
        while (shown != null && !shown.isClickable()) {
            shown = shown.getParent();
        }
        check("a tap: " + title,
                shown != null && shown.performAction(AccessibilityNodeInfo.ACTION_CLICK));
    }

    private AccessibilityNodeInfo inTheShade(String title) {
        AccessibilityNodeInfo root = ui.getRootInActiveWindow();
        if (root == null || app.contentEquals(root.getPackageName())) {
            return null;
        }
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        collect(root, node -> textOf(node).startsWith(title), found);
        return found.isEmpty() ? null : found.get(0);
    }
}
