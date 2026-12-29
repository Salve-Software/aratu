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

    public PushTest() {
        super("dev.aratu.push");
    }

    @Override
    protected void runTests() {
        shell("pm grant " + app + " android.permission.POST_NOTIFICATIONS");
        shell("cmd statusbar collapse");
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

        leave();
        shell("run-as " + app + " kill -9 " + shell("pidof " + app).trim());
        waitFor("its end", () -> shell("pidof " + app).isEmpty() ? ui.getRootInActiveWindow() : null);
        becomesIdle(SETTLING_MILLIS);
        send("Dione");
        tapInTheShade("Dione");
        waitFor("the boat after the end", () -> findText("Dione"));
        check("one that comes after the app has ended starts it at its link", true);
    }

    private void leave() {
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        waitFor("the app to go away", () -> {
            AccessibilityNodeInfo root = ui.getRootInActiveWindow();
            return root == null || app.contentEquals(root.getPackageName()) ? null : root;
        });
        becomesIdle(SETTLING_MILLIS);
    }

    private void send(String boat) {
        shell("run-as " + app + " am broadcast --user 0 -a com.google.android.c2dm.intent.RECEIVE -n "
                + app + "/" + RECEIVER + " --es google.message_id " + boat + " --es gcm.n.e 1"
                + " --es gcm.n.title " + boat + " --es gcm.n.body in"
                + " --es link aratu-push://boats/" + boat);
    }

    private AccessibilityNodeInfo findStart(String text) {
        return findFirst(node -> node.getText() != null && textOf(node).startsWith(text));
    }

    private void tapInTheShade(String title) {
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_NOTIFICATIONS);
        AccessibilityNodeInfo shown = waitFor("the notification: " + title, () -> inTheShade(title));
        becomesIdle(SETTLING_MILLIS);
        tap(boundsOf(shown));
    }

    private AccessibilityNodeInfo inTheShade(String title) {
        AccessibilityNodeInfo root = ui.getRootInActiveWindow();
        if (root == null || app.contentEquals(root.getPackageName())) {
            return null;
        }
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        collect(root, node -> title.contentEquals(textOf(node)), found);
        return found.isEmpty() ? null : found.get(0);
    }
}
